//! Vigila el vault y avisa cuando cambian archivos, se hagan desde NodeX, desde
//! DockUI, desde Claude o desde cualquier otro programa.
//!
//! Los eventos se agrupan (250 ms) para que guardar un archivo, que en disco son
//! varias operaciones, produzca un solo aviso. Si cambia el vault configurado,
//! se pasa a vigilar el nuevo.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::Arc;
use std::time::Duration;

use notify::{RecursiveMode, Watcher};

use crate::paths::META_DIR;
use crate::Nodex;

const DEBOUNCE: Duration = Duration::from_millis(250);
/// Cada cuánto se comprueba si el vault configurado cambió.
const RECHECK: Duration = Duration::from_secs(2);

/// Lanza la vigilancia en un hilo propio. `on_change` recibe las rutas
/// relativas que cambiaron (vacío = "puede haber cambiado todo", p. ej. al
/// cambiar de vault).
pub fn spawn(nodex: Arc<Nodex>, on_change: impl Fn(Vec<String>) + Send + 'static) {
    std::thread::Builder::new()
        .name("nodex-watch".into())
        .spawn(move || run(nodex, on_change))
        .expect("no se pudo crear el hilo de vigilancia");
}

fn run(nodex: Arc<Nodex>, on_change: impl Fn(Vec<String>)) {
    let mut watching: Option<PathBuf> = None;
    let (tx, rx) = channel::<notify::Result<notify::Event>>();
    let mut watcher = match notify::recommended_watcher(tx) {
        Ok(w) => w,
        Err(_) => return,
    };
    let mut pending: Vec<String> = Vec::new();

    loop {
        let root = nodex.root().ok();
        if root != watching {
            if let Some(old) = &watching {
                let _ = watcher.unwatch(old);
            }
            if let Some(new) = &root {
                let _ = watcher.watch(new, RecursiveMode::Recursive);
            }
            if watching.is_some() {
                on_change(Vec::new());
            }
            watching = root;
        }

        // Espera eventos; al pasar DEBOUNCE sin ninguno nuevo, avisa.
        let timeout = if pending.is_empty() { RECHECK } else { DEBOUNCE };
        match rx.recv_timeout(timeout) {
            Ok(Ok(event)) => {
                if let Some(root) = &watching {
                    for p in event.paths {
                        if let Some(rel) = relevant(root, &p) {
                            if !pending.contains(&rel) {
                                pending.push(rel);
                            }
                        }
                    }
                }
            }
            Ok(Err(_)) => {}
            Err(RecvTimeoutError::Timeout) => {
                if !pending.is_empty() {
                    on_change(std::mem::take(&mut pending));
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// Ruta relativa si el cambio interesa a la interfaz. Se ignoran los archivos
/// temporales del guardado atómico; de `.nodex/` solo importan los favoritos.
fn relevant(root: &Path, abs: &Path) -> Option<String> {
    let rel = abs.strip_prefix(root).ok()?;
    let rel = rel.to_string_lossy().replace('\\', "/");
    let name = rel.rsplit('/').next().unwrap_or("");
    if name.ends_with(".tmp") || name.starts_with(".rename-") || name.starts_with('~') {
        return None;
    }
    if rel == META_DIR || rel.starts_with(&format!("{META_DIR}/")) {
        return (name == "favorites.json").then(|| rel.clone());
    }
    Some(rel)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ConfigStore;
    use std::sync::mpsc;

    #[test]
    fn filters_noise() {
        let root = Path::new("C:/v");
        assert_eq!(relevant(root, Path::new("C:/v/a/b.md")).as_deref(), Some("a/b.md"));
        assert_eq!(relevant(root, Path::new("C:/v/.b.md.123.tmp")), None);
        assert_eq!(relevant(root, Path::new("C:/v/.nodex/index.db")), None);
        assert_eq!(relevant(root, Path::new("C:/v/.nodex/favorites.json")).as_deref(), Some(".nodex/favorites.json"));
    }

    #[test]
    fn reports_external_changes() {
        let tmp = tempfile::tempdir().unwrap();
        let nodex = Nodex::new(ConfigStore::new(&tmp.path().join("cfg")));
        let vault = tmp.path().join("v");
        nodex.open(&vault.display().to_string()).unwrap();

        let (tx, rx) = mpsc::channel();
        spawn(nodex.clone(), move |paths| {
            let _ = tx.send(paths);
        });
        std::thread::sleep(Duration::from_millis(300));
        // Un programa cualquiera escribe una nota.
        std::fs::write(vault.join("externa.md"), "hola").unwrap();
        let got = rx.recv_timeout(Duration::from_secs(5)).expect("sin aviso de cambio");
        assert!(got.iter().any(|p| p == "externa.md"), "{got:?}");
    }
}
