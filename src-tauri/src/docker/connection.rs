//! Conexión con Docker Engine.
//!
//! Orden de resolución del endpoint (ver docs/ARCHITECTURE.md §5.1):
//! `DOCKER_HOST` → named pipe por defecto de Docker Desktop.
//! (El ajuste de endpoint por usuario se añadirá en Ajustes sin cambiar este módulo.)

use std::time::Duration;

use bollard::Docker;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

#[cfg(windows)]
pub const DEFAULT_ENDPOINT: &str = "npipe:////./pipe/docker_engine";
#[cfg(not(windows))]
pub const DEFAULT_ENDPOINT: &str = "unix:///var/run/docker.sock";

/// Endpoint que se usará, para mostrarlo en la interfaz.
pub fn endpoint() -> String {
    std::env::var("DOCKER_HOST")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_ENDPOINT.to_string())
}

/// Conecta, negocia la versión de la API y verifica con `ping`.
pub async fn connect() -> Result<Docker, bollard::errors::Error> {
    // El timeout de bollard solo cubre la espera de cabeceras (no corta streams
    // como logs o eventos): 15 s detecta un Engine colgado sin esperar 120 s.
    let docker = Docker::connect_with_defaults()?.with_timeout(REQUEST_TIMEOUT);
    let docker = docker.negotiate_version().await?;
    docker.ping().await?;
    Ok(docker)
}
