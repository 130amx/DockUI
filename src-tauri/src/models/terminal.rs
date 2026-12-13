//! Logs, shell en contenedor y consola de comandos Docker.

use serde::Serialize;
use ts_rs::TS;

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LogLine {
    /// "out" | "err"
    pub stream: String,
    /// Marca de tiempo RFC 3339 de Docker (si la hay).
    pub time: Option<String>,
    pub text: String,
}

/// Lote de líneas de log (se agrupan para no saturar la interfaz).
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase", tag = "type")]
#[ts(export)]
pub enum LogEvent {
    Lines { lines: Vec<LogLine> },
    /// El contenedor se detuvo o el stream terminó.
    End,
    Error { message: String },
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase", tag = "type")]
#[ts(export)]
pub enum ShellEvent {
    /// Salida del terminal (UTF-8; las secuencias partidas se recomponen).
    Data { data: String },
    Exit { code: Option<i64> },
    Error { message: String },
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase", tag = "type")]
#[ts(export)]
pub enum CliEvent {
    Line { stream: String, text: String },
    Exit { code: Option<i32> },
    Error { message: String },
}
