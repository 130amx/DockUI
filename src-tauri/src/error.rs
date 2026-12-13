//! Error de la aplicación, serializado hacia el frontend como `{ kind, message }`.

use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// No hay conexión con Docker Engine.
    #[error("Docker Engine no está disponible")]
    EngineUnavailable,
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Conflict(String),
    #[error("{0}")]
    InvalidInput(String),
    /// Error devuelto por la Docker Engine API.
    #[error("{0}")]
    Docker(String),
    #[error("{0}")]
    Internal(String),
}

impl AppError {
    fn kind(&self) -> &'static str {
        match self {
            AppError::EngineUnavailable => "engineUnavailable",
            AppError::NotFound(_) => "notFound",
            AppError::Conflict(_) => "conflict",
            AppError::InvalidInput(_) => "invalidInput",
            AppError::Docker(_) => "docker",
            AppError::Internal(_) => "internal",
        }
    }
}

impl From<bollard::errors::Error> for AppError {
    fn from(err: bollard::errors::Error) -> Self {
        use bollard::errors::Error as E;
        match err {
            E::DockerResponseServerError { status_code, message } => match status_code {
                404 => AppError::NotFound(message),
                409 => AppError::Conflict(message),
                400 => AppError::InvalidInput(message),
                _ => AppError::Docker(message),
            },
            // Fallos de transporte (pipe cerrado, timeout…): el Engine no responde.
            E::IOError { .. } | E::HyperResponseError { .. } | E::RequestTimeoutError => {
                AppError::EngineUnavailable
            }
            other => AppError::Docker(other.to_string()),
        }
    }
}

impl Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut st = s.serialize_struct("AppError", 2)?;
        st.serialize_field("kind", self.kind())?;
        st.serialize_field("message", &self.to_string())?;
        st.end()
    }
}

pub type AppResult<T> = Result<T, AppError>;
