//! Dominio Docker. No depende de la capa de comandos: se puede probar contra un
//! Engine real sin interfaz.

pub mod ai;
pub mod cli;
pub mod connection;
pub mod containers;
pub mod desktop;
pub mod local_ai;
pub mod diagnostics;
pub mod events;
pub mod gpu;
pub mod images;
pub mod logs;
pub mod networks;
pub mod shell;
pub mod stats;
pub mod supervisor;
pub mod system;
pub mod tools;
pub mod volumes;
