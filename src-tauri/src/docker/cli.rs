//! Consola de comandos Docker: ejecuta la CLI `docker` instalada con Docker Desktop.
//!
//! Seguridad: no se usa ninguna shell. El texto se divide en argumentos (con
//! comillas) y se ejecuta directamente `docker <args>`, así que no hay forma de
//! encadenar otros programas (`;`, `&&`, `|` llegan a docker como texto).

use std::path::PathBuf;
use std::process::Stdio;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

use crate::docker::containers::split_command;
use crate::error::{AppError, AppResult};
use crate::models::CliEvent;

/// Subcomandos que borran o detienen cosas: la interfaz pide confirmación.
const DESTRUCTIVE: [&str; 9] = ["rm", "rmi", "prune", "kill", "stop", "down", "remove", "delete", "reset"];

/// Convierte lo escrito en argumentos para `docker` (acepta empezar por "docker").
pub fn parse(line: &str) -> AppResult<Vec<String>> {
    let mut args = split_command(line.trim())?;
    if args.first().map(|a| a.eq_ignore_ascii_case("docker")).unwrap_or(false) {
        args.remove(0);
    }
    if args.is_empty() {
        return Err(AppError::InvalidInput("Escribe un comando, por ejemplo: docker ps".into()));
    }
    let interactive = args.iter().take_while(|a| a.starts_with('-') || !a.contains('/')).any(|a| {
        a == "-it" || a == "-ti" || a == "--interactive" || a == "--tty" || (a.starts_with('-') && !a.starts_with("--") && a.contains('i') && a.contains('t'))
    });
    if interactive && matches!(args[0].as_str(), "run" | "exec" | "attach" | "start") {
        return Err(AppError::InvalidInput(
            "Los comandos interactivos (-it) no funcionan aquí. Para entrar en un contenedor usa la pestaña Shell.".into(),
        ));
    }
    Ok(args)
}

/// ¿Borra o detiene algo? (`docker rm`, `docker system prune`, `docker compose down`…)
pub fn is_destructive(args: &[String]) -> bool {
    args.iter()
        .filter(|a| !a.starts_with('-'))
        .take(3)
        .any(|a| DESTRUCTIVE.contains(&a.as_str()))
}

/// Ruta de `docker.exe`: la del PATH o, si no, la de Docker Desktop.
pub(crate) fn docker_exe() -> PathBuf {
    let desktop = std::env::var_os("ProgramFiles")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"))
        .join(r"Docker\Docker\resources\bin\docker.exe");
    if desktop.exists() {
        desktop
    } else {
        PathBuf::from("docker")
    }
}

pub async fn run(args: Vec<String>, emit: impl Fn(CliEvent) + Send + Sync + 'static) {
    let mut cmd = Command::new(docker_exe());
    cmd.args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("DOCKER_CLI_HINTS", "false")
        .kill_on_drop(true);
    #[cfg(windows)]
    {
        // Sin ventana de consola emergente.
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            emit(CliEvent::Error {
                message: format!("No se encontró la CLI de Docker ({e}). ¿Está instalado Docker Desktop?"),
            });
            return;
        }
    };
    let emit = std::sync::Arc::new(emit);
    let out = child.stdout.take().map(|s| {
        let emit = emit.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(s).lines();
            while let Ok(Some(l)) = lines.next_line().await {
                emit(CliEvent::Line { stream: "out".into(), text: crate::docker::logs::strip_ansi(&l) });
            }
        })
    });
    let err = child.stderr.take().map(|s| {
        let emit = emit.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(s).lines();
            while let Ok(Some(l)) = lines.next_line().await {
                emit(CliEvent::Line { stream: "err".into(), text: crate::docker::logs::strip_ansi(&l) });
            }
        })
    });
    let status = child.wait().await;
    if let Some(h) = out {
        let _ = h.await;
    }
    if let Some(h) = err {
        let _ = h.await;
    }
    emit(CliEvent::Exit { code: status.ok().and_then(|s| s.code()) });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_classifies_commands() {
        assert_eq!(parse("docker ps -a").unwrap(), vec!["ps", "-a"]);
        assert_eq!(parse("images").unwrap(), vec!["images"]);
        assert!(parse("docker").is_err());
        assert!(parse("docker run -it alpine sh").is_err());
        assert!(parse("docker exec -ti web bash").is_err());
        assert!(parse("docker run -d --name web nginx").is_ok());
        assert!(is_destructive(&parse("docker rm -f web").unwrap()));
        assert!(is_destructive(&parse("docker system prune -a").unwrap()));
        assert!(is_destructive(&parse("docker compose down").unwrap()));
        assert!(!is_destructive(&parse("docker ps").unwrap()));
        assert!(!is_destructive(&parse("docker logs web").unwrap()));
    }

    #[tokio::test]
    #[ignore = "requiere Docker Desktop"]
    async fn runs_real_cli() {
        let lines = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let l2 = lines.clone();
        run(parse("docker version --format {{.Server.Version}}").unwrap(), move |e| l2.lock().unwrap().push(format!("{e:?}"))).await;
        let all = lines.lock().unwrap().join("\n");
        println!("{all}");
        assert!(all.contains("Exit { code: Some(0) }"));
        // Sin shell: «;» llega a docker como argumento, no ejecuta nada más.
        let l3 = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let l4 = l3.clone();
        run(parse("docker version ; echo pwned").unwrap(), move |e| l4.lock().unwrap().push(format!("{e:?}"))).await;
        let all = l3.lock().unwrap().join("\n");
        assert!(!all.contains("Line { stream: \"out\", text: \"pwned\" }"));
    }
}
