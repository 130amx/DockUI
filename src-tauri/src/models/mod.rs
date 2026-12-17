//! DTOs que cruzan la frontera IPC. Cada uno genera su tipo TypeScript con ts-rs
//! (`cargo test export_bindings` → src/types/generated).

pub mod chat;
pub mod containers;
pub mod gpu;
pub mod huggingface;
pub mod images;
pub mod local_ai;
pub mod storage;
pub mod terminal;
pub mod system;

pub use chat::*;
pub use containers::*;
pub use gpu::*;
pub use huggingface::*;
pub use images::*;
pub use local_ai::*;
pub use storage::*;
pub use terminal::*;
pub use system::*;
