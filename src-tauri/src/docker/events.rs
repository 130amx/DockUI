//! Stream de eventos de Docker Engine.
//!
//! Sirve para dos cosas:
//! 1. Detectar la pérdida de conexión (el stream se corta y el `ping` falla).
//! 2. Avisar al frontend de cambios para que invalide sus cachés, en lugar de
//!    sondear constantemente.

use std::time::Duration;

use bollard::query_parameters::EventsOptions;
use bollard::Docker;
use futures_util::StreamExt;
use tauri::{AppHandle, Emitter};

use crate::models::DockerEvent;

pub const DOCKER_EVENT: &str = "docker://event";

const HEARTBEAT: Duration = Duration::from_secs(15);

/// Acciones que no cambian nada visible y que serían ruido (p. ej. los
/// healthchecks lanzan `exec_*` continuamente).
fn is_noise(action: &str) -> bool {
    action.starts_with("exec_")
        || matches!(action, "attach" | "resize" | "top" | "export" | "commit" | "copy" | "archive-path")
}

/// Reenvía los eventos al frontend hasta que el Engine deja de responder.
pub async fn run_until_disconnected(app: &AppHandle, docker: &Docker) {
    loop {
        let mut stream = docker.events(None::<EventsOptions>);
        let mut heartbeat = tokio::time::interval(HEARTBEAT);
        heartbeat.tick().await; // el primer tick es inmediato

        loop {
            tokio::select! {
                item = stream.next() => match item {
                    Some(Ok(msg)) => {
                        let kind = msg.typ.map(|t| t.to_string()).unwrap_or_default();
                        let action = msg.action.unwrap_or_default();
                        if is_noise(&action) || !matches!(kind.as_str(), "container" | "image" | "volume" | "network") {
                            continue;
                        }
                        let id = msg.actor.and_then(|a| a.id);
                        let _ = app.emit(DOCKER_EVENT, DockerEvent { kind, action, id });
                    }
                    // Error o fin del stream: salimos para comprobar si el Engine sigue vivo.
                    Some(Err(_)) | None => break,
                },
                _ = heartbeat.tick() => {
                    if docker.ping().await.is_err() {
                        return;
                    }
                }
            }
        }

        // El stream terminó (p. ej. por timeout del cliente). Si el Engine
        // responde, nos volvemos a suscribir; si no, la conexión se ha perdido.
        if docker.ping().await.is_err() {
            return;
        }
    }
}
