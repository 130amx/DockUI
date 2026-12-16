//! Shell interactiva dentro de un contenedor (`docker exec -it … sh`).
//!
//! Cada sesión tiene un exec con TTY; la salida va a la interfaz por un canal
//! y la entrada del usuario se escribe en el stdin del exec.

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use bollard::exec::{CreateExecOptions, StartExecOptions, StartExecResults};
use bollard::query_parameters::ResizeExecOptionsBuilder;
use bollard::Docker;
use futures_util::StreamExt;
use tauri::async_runtime::JoinHandle;
use tokio::io::{AsyncWrite, AsyncWriteExt};

use crate::error::{AppError, AppResult};
use crate::models::ShellEvent;

/// Usa bash si existe; si no, sh (imágenes mínimas como alpine).
const SHELL: &str = "if command -v bash >/dev/null 2>&1; then exec bash; else exec sh; fi";

struct Session {
    docker: Docker,
    exec_id: String,
    input: Arc<tokio::sync::Mutex<Pin<Box<dyn AsyncWrite + Send>>>>,
    reader: JoinHandle<()>,
}

#[derive(Default)]
pub struct Shells {
    sessions: Mutex<HashMap<u32, Session>>,
    next: Mutex<u32>,
}

/// Decodifica UTF-8 por trozos sin romper caracteres partidos entre trozos.
#[derive(Default)]
pub struct Utf8Carry(Vec<u8>);

impl Utf8Carry {
    pub fn push(&mut self, bytes: &[u8]) -> String {
        self.0.extend_from_slice(bytes);
        match std::str::from_utf8(&self.0) {
            Ok(s) => {
                let out = s.to_string();
                self.0.clear();
                out
            }
            Err(e) => {
                let valid = e.valid_up_to();
                // Secuencia incompleta al final: se guarda para el siguiente trozo.
                let incomplete = e.error_len().is_none();
                let cut = if incomplete { valid } else { self.0.len() };
                let out = String::from_utf8_lossy(&self.0[..cut]).into_owned();
                self.0.drain(..cut);
                out
            }
        }
    }
}

impl Shells {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub async fn open(
        self: &Arc<Self>,
        docker: Docker,
        container: &str,
        cols: u16,
        rows: u16,
        emit: impl Fn(ShellEvent) + Send + Sync + 'static,
    ) -> AppResult<u32> {
        let exec = docker
            .create_exec(
                container,
                CreateExecOptions {
                    cmd: Some(vec!["/bin/sh", "-c", SHELL]),
                    attach_stdin: Some(true),
                    attach_stdout: Some(true),
                    attach_stderr: Some(true),
                    tty: Some(true),
                    env: Some(vec!["TERM=xterm-256color", "LANG=C.UTF-8"]),
                    ..Default::default()
                },
            )
            .await
            .map_err(|e| match AppError::from(e) {
                AppError::Conflict(_) => AppError::Conflict("El contenedor no está en ejecución".into()),
                other => other,
            })?;

        let started = docker
            .start_exec(&exec.id, Some(StartExecOptions { detach: false, tty: true, output_capacity: None }))
            .await?;
        let StartExecResults::Attached { mut output, input } = started else {
            return Err(AppError::Internal("Docker no adjuntó la sesión".into()));
        };
        let _ = docker
            .resize_exec(&exec.id, ResizeExecOptionsBuilder::default().w(cols as i32).h(rows as i32).build())
            .await;

        let id = {
            let mut n = self.next.lock().unwrap();
            *n += 1;
            *n
        };
        let this = Arc::clone(self);
        let docker_r = docker.clone();
        let exec_id = exec.id.clone();
        let reader = tauri::async_runtime::spawn(async move {
            let mut utf8 = Utf8Carry::default();
            while let Some(item) = output.next().await {
                match item {
                    Ok(out) => {
                        let text = utf8.push(&out.into_bytes());
                        if !text.is_empty() {
                            emit(ShellEvent::Data { data: text });
                        }
                    }
                    Err(e) => {
                        emit(ShellEvent::Error { message: AppError::from(e).to_string() });
                        break;
                    }
                }
            }
            let code = docker_r.inspect_exec(&exec_id).await.ok().and_then(|i| i.exit_code);
            emit(ShellEvent::Exit { code });
            this.sessions.lock().unwrap().remove(&id);
        });

        self.sessions.lock().unwrap().insert(
            id,
            Session { docker, exec_id: exec.id, input: Arc::new(tokio::sync::Mutex::new(input)), reader },
        );
        Ok(id)
    }

    pub async fn write(&self, id: u32, data: &str) -> AppResult<()> {
        let input = self
            .sessions
            .lock()
            .unwrap()
            .get(&id)
            .map(|s| Arc::clone(&s.input))
            .ok_or_else(|| AppError::NotFound("La sesión ya terminó".into()))?;
        let mut w = input.lock().await;
        w.write_all(data.as_bytes())
            .await
            .map_err(|e| AppError::Internal(format!("No se pudo escribir en la sesión: {e}")))?;
        w.flush().await.ok();
        Ok(())
    }

    pub async fn resize(&self, id: u32, cols: u16, rows: u16) -> AppResult<()> {
        let target = self.sessions.lock().unwrap().get(&id).map(|s| (s.docker.clone(), s.exec_id.clone()));
        if let Some((docker, exec_id)) = target {
            docker
                .resize_exec(&exec_id, ResizeExecOptionsBuilder::default().w(cols as i32).h(rows as i32).build())
                .await?;
        }
        Ok(())
    }

    /// Cierra la sesión: al soltar el stdin, la shell recibe EOF y termina.
    pub fn close(&self, id: u32) {
        if let Some(s) = self.sessions.lock().unwrap().remove(&id) {
            s.reader.abort();
            drop(s.input);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_split_utf8_sequences() {
        let mut c = Utf8Carry::default();
        let bytes = "año ✓".as_bytes();
        // Corta en medio de la 'ñ' (2 bytes) y del '✓' (3 bytes).
        let a = c.push(&bytes[..2]);
        let b = c.push(&bytes[2..6]);
        let d = c.push(&bytes[6..]);
        assert_eq!(format!("{a}{b}{d}"), "año ✓");
        assert_eq!(a, "a");
    }

    /// Contra el Engine real: abre una shell en un alpine, ejecuta un comando y cierra.
    #[tokio::test]
    #[ignore = "requiere Docker Engine y la imagen alpine"]
    async fn interactive_shell_against_real_engine() {
        use crate::docker::{connection, containers};
        use crate::models::CreateContainerSpec;

        let docker = connection::connect().await.expect("Engine");
        let name = format!("dockly-sh-test-{}", std::process::id());
        let cid = containers::create(
            &docker,
            CreateContainerSpec {
                image: "alpine:latest".into(),
                name: Some(name.clone()),
                ports: vec![],
                env: vec![],
                volumes: vec![],
                restart_policy: "no".into(),
                command: Some("sleep 120".into()),
                start: true,
                gpu: None,
            },
            |_| {},
        )
        .await
        .expect("contenedor");

        let out = Arc::new(Mutex::new(String::new()));
        let exit = Arc::new(Mutex::new(None::<Option<i64>>));
        let (o2, e2) = (out.clone(), exit.clone());
        let shells = Shells::new();
        let id = shells
            .open(docker.clone(), &cid, 80, 24, move |ev| match ev {
                ShellEvent::Data { data } => o2.lock().unwrap().push_str(&data),
                ShellEvent::Exit { code } => *e2.lock().unwrap() = Some(code),
                ShellEvent::Error { message } => panic!("{message}"),
            })
            .await
            .expect("abrir");
        shells.resize(id, 100, 30).await.expect("redimensionar");
        shells.write(id, "echo DOCKLY_$((40+2)); stty size\n").await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(800)).await;
        shells.write(id, "exit 7\n").await.unwrap();
        for _ in 0..30 {
            if exit.lock().unwrap().is_some() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        let text = out.lock().unwrap().clone();
        println!("salida: {text:?} · fin: {:?}", exit.lock().unwrap());
        assert!(text.contains("DOCKLY_42"));
        assert!(text.contains("30 100"), "el tamaño del terminal debe aplicarse");
        assert_eq!(*exit.lock().unwrap(), Some(Some(7)));

        containers::remove(&docker, &cid, true, true).await.unwrap();
    }
}
