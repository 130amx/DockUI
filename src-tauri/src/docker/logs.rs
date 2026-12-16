//! Logs de contenedores en tiempo real.

use std::time::Duration;

use bollard::container::LogOutput;
use bollard::query_parameters::LogsOptionsBuilder;
use bollard::Docker;
use futures_util::StreamExt;

use crate::models::{LogEvent, LogLine};

/// Intervalo de agrupación: como mucho ~10 envíos por segundo a la interfaz.
const FLUSH: Duration = Duration::from_millis(100);
/// Tope por lote, para que un contenedor muy ruidoso no bloquee la interfaz.
const MAX_BATCH: usize = 2000;

/// Quita las secuencias de escape ANSI (colores, cursor) para mostrar texto limpio.
pub fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            match chars.peek() {
                Some('[') => {
                    chars.next();
                    // CSI: parámetros hasta una letra final (0x40–0x7E).
                    for n in chars.by_ref() {
                        if ('@'..='~').contains(&n) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    // OSC: hasta BEL o ESC \
                    chars.next();
                    while let Some(n) = chars.next() {
                        if n == '\u{7}' || (n == '\u{1b}' && chars.peek() == Some(&'\\')) {
                            if n == '\u{1b}' {
                                chars.next();
                            }
                            break;
                        }
                    }
                }
                _ => {
                    chars.next();
                }
            }
        } else if c != '\r' {
            out.push(c);
        }
    }
    out
}

/// Separa la marca de tiempo que añade Docker con `timestamps=true`.
fn split_time(line: &str) -> (Option<String>, &str) {
    match line.split_once(' ') {
        Some((t, rest)) if t.len() >= 20 && t.as_bytes().get(4) == Some(&b'-') && t.contains('T') => {
            (Some(t.to_string()), rest)
        }
        _ => (None, line),
    }
}

/// Sigue los logs de un contenedor hasta que termina o se cancela la tarea.
pub async fn follow(docker: &Docker, id: &str, tail: u32, emit: impl Fn(LogEvent)) {
    let opts = LogsOptionsBuilder::default()
        .follow(true)
        .stdout(true)
        .stderr(true)
        .timestamps(true)
        .tail(&tail.to_string())
        .build();
    let mut stream = docker.logs(id, Some(opts));
    // Restos de línea sin '\n' por cada salida.
    let (mut pend_out, mut pend_err) = (String::new(), String::new());
    let mut batch: Vec<LogLine> = Vec::new();
    let mut ticker = tokio::time::interval(FLUSH);

    let push = |pending: &mut String, chunk: &[u8], stream: &str, batch: &mut Vec<LogLine>| {
        pending.push_str(&String::from_utf8_lossy(chunk));
        while let Some(pos) = pending.find('\n') {
            let raw: String = pending.drain(..=pos).collect();
            let raw = raw.trim_end_matches(['\n', '\r']);
            let (time, text) = split_time(raw);
            batch.push(LogLine { stream: stream.into(), time, text: strip_ansi(text) });
        }
    };

    loop {
        tokio::select! {
            item = stream.next() => match item {
                Some(Ok(LogOutput::StdErr { message })) => push(&mut pend_err, &message, "err", &mut batch),
                Some(Ok(LogOutput::StdOut { message } | LogOutput::Console { message })) => {
                    push(&mut pend_out, &message, "out", &mut batch)
                }
                Some(Ok(LogOutput::StdIn { .. })) => {}
                Some(Err(e)) => {
                    if !batch.is_empty() {
                        emit(LogEvent::Lines { lines: std::mem::take(&mut batch) });
                    }
                    emit(LogEvent::Error { message: crate::error::AppError::from(e).to_string() });
                    return;
                }
                None => {
                    for (p, s) in [(&mut pend_out, "out"), (&mut pend_err, "err")] {
                        if !p.is_empty() {
                            let (time, text) = split_time(p);
                            batch.push(LogLine { stream: s.into(), time, text: strip_ansi(text) });
                        }
                    }
                    if !batch.is_empty() {
                        emit(LogEvent::Lines { lines: std::mem::take(&mut batch) });
                    }
                    emit(LogEvent::End);
                    return;
                }
            },
            _ = ticker.tick() => {
                if !batch.is_empty() {
                    if batch.len() > MAX_BATCH {
                        let drop = batch.len() - MAX_BATCH;
                        batch.drain(..drop);
                    }
                    emit(LogEvent::Lines { lines: std::mem::take(&mut batch) });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_ansi_sequences() {
        assert_eq!(strip_ansi("\u{1b}[32mOK\u{1b}[0m listo\r"), "OK listo");
        assert_eq!(strip_ansi("\u{1b}]0;titulo\u{7}texto"), "texto");
        assert_eq!(strip_ansi("sin escapes"), "sin escapes");
    }

    #[test]
    fn splits_docker_timestamps() {
        let (t, rest) = split_time("2026-12-11T13:01:02.123456789Z hola mundo");
        assert_eq!(t.as_deref(), Some("2026-12-11T13:01:02.123456789Z"));
        assert_eq!(rest, "hola mundo");
        assert_eq!(split_time("hola mundo").0, None);
    }

    /// Contra el Engine real: un contenedor escribe en stdout y stderr y termina.
    #[tokio::test]
    #[ignore = "requiere Docker Engine y la imagen alpine"]
    async fn follows_real_logs() {
        use crate::docker::{connection, containers};
        use crate::models::CreateContainerSpec;
        use std::sync::{Arc, Mutex};

        let docker = connection::connect().await.expect("Engine");
        let cid = containers::create(
            &docker,
            CreateContainerSpec {
                image: "alpine:latest".into(),
                name: Some(format!("dockly-logs-test-{}", std::process::id())),
                ports: vec![],
                env: vec![],
                volumes: vec![],
                restart_policy: "no".into(),
                command: Some(r#"sh -c "for i in 1 2 3; do echo linea $i; sleep 0.3; done; echo fallo >&2; printf 'ñandú ✓'""#.into()),
                start: true,
                gpu: None,
            },
            |_| {},
        )
        .await
        .expect("contenedor");

        let got = Arc::new(Mutex::new(Vec::<LogLine>::new()));
        let ended = Arc::new(Mutex::new(false));
        let (g, e) = (got.clone(), ended.clone());
        tokio::time::timeout(
            std::time::Duration::from_secs(20),
            follow(&docker, &cid, 100, move |ev| match ev {
                LogEvent::Lines { lines } => g.lock().unwrap().extend(lines),
                LogEvent::End => *e.lock().unwrap() = true,
                LogEvent::Error { message } => panic!("{message}"),
            }),
        )
        .await
        .expect("debe terminar al parar el contenedor");

        let lines = got.lock().unwrap().clone();
        for l in &lines {
            println!("{} {:?} {}", l.stream, l.time.as_deref().map(|t| &t[11..19]), l.text);
        }
        assert!(*ended.lock().unwrap());
        assert_eq!(lines.iter().filter(|l| l.text.starts_with("linea")).count(), 3);
        assert!(lines.iter().any(|l| l.stream == "err" && l.text == "fallo"));
        assert!(lines.iter().any(|l| l.text == "ñandú ✓"), "la última línea sin salto también se muestra");
        assert!(lines.iter().all(|l| l.time.is_some()));
        containers::remove(&docker, &cid, true, true).await.unwrap();
    }
}
