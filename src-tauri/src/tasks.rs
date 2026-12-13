//! Tareas largas en segundo plano (p. ej. descargas de imágenes) que la interfaz
//! puede cancelar por id. Al cancelar, la tarea se aborta y se libera.

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};

use tauri::async_runtime::JoinHandle;

#[derive(Default)]
pub struct Tasks {
    running: Mutex<HashMap<u32, JoinHandle<()>>>,
    next: Mutex<u32>,
}

impl Tasks {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn spawn<F>(self: &Arc<Self>, fut: F) -> u32
    where
        F: Future<Output = ()> + Send + 'static,
    {
        let id = {
            let mut n = self.next.lock().unwrap();
            *n += 1;
            *n
        };
        let this = Arc::clone(self);
        // Se registra antes de arrancar para que una tarea muy rápida no quede huérfana.
        let mut running = self.running.lock().unwrap();
        let handle = tauri::async_runtime::spawn(async move {
            fut.await;
            this.running.lock().unwrap().remove(&id);
        });
        running.insert(id, handle);
        id
    }

    pub fn cancel(&self, id: u32) {
        if let Some(h) = self.running.lock().unwrap().remove(&id) {
            h.abort();
        }
    }
}
