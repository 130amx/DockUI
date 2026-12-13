//! Diagnóstico cuando no hay conexión: ¿Docker no está instalado, no está en
//! ejecución o el usuario no tiene permisos?

use std::path::PathBuf;

use crate::models::EngineState;

/// Ruta de Docker Desktop si está instalado en la ubicación estándar.
pub fn docker_desktop_path() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let roots = [std::env::var_os("ProgramFiles"), std::env::var_os("ProgramW6432")];
        for root in roots.into_iter().flatten() {
            let p = PathBuf::from(root).join("Docker").join("Docker").join("Docker Desktop.exe");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// `docker` en el PATH o Docker Desktop instalado.
pub fn docker_installed() -> bool {
    if docker_desktop_path().is_some() {
        return true;
    }
    let exe = if cfg!(windows) { "docker.exe" } else { "docker" };
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|dir| dir.join(exe).is_file()))
        .unwrap_or(false)
}

/// Clasifica un error de conexión en un estado comprensible para el usuario.
pub fn classify(err: &bollard::errors::Error) -> (EngineState, String) {
    let message = err.to_string();
    let haystack = format!("{message} {err:?}").to_lowercase();

    let permission = haystack.contains("permissiondenied")
        || haystack.contains("access is denied")
        || haystack.contains("acceso denegado")
        || haystack.contains("os error 5");
    if permission {
        return (EngineState::PermissionDenied, message);
    }

    let unreachable = haystack.contains("notfound")
        || haystack.contains("os error 2")
        || haystack.contains("os error 231") // pipe ocupado
        || haystack.contains("connection refused")
        || haystack.contains("cannot find the file")
        || haystack.contains("no such file")
        || haystack.contains("timeout")
        || haystack.contains("timed out");

    if unreachable || matches!(err, bollard::errors::Error::IOError { .. }) {
        if docker_installed() {
            (EngineState::NotRunning, message)
        } else {
            (EngineState::NotInstalled, message)
        }
    } else if !docker_installed() {
        (EngineState::NotInstalled, message)
    } else {
        (EngineState::Error, message)
    }
}
