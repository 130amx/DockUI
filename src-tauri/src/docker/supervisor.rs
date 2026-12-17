//! Supervisor de conexión: mantiene el cliente Docker y el estado del Engine,
//! reconecta con backoff, arranca Docker Desktop si el usuario lo tiene
//! activado y notifica cada cambio al frontend.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bollard::Docker;
use tauri::{AppHandle, Emitter};
use tokio::sync::{watch, Notify, RwLock};

use crate::docker::{connection, diagnostics, events, system};
use crate::error::{AppError, AppResult};
use crate::models::{EngineState, EngineStatus};
use crate::settings::SettingsStore;

pub const STATUS_EVENT: &str = "engine://status";

const BACKOFF: [Duration; 4] = [
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(5),
    Duration::from_secs(10),
];
/// Mientras Docker Desktop arranca se reintenta a menudo, hasta este límite.
const LAUNCH_POLL: Duration = Duration::from_secs(2);
const LAUNCH_TIMEOUT: Duration = Duration::from_secs(120);

pub struct Engine {
    client: RwLock<Option<Docker>>,
    status: watch::Sender<EngineStatus>,
    wake: Notify,
    /// Momento en que DockUI abrió Docker Desktop (si lo hizo y aún espera).
    launched_at: std::sync::Mutex<Option<Instant>>,
    /// El arranque automático solo se intenta una vez por sesión: si el usuario
    /// cierra Docker después, DockUI no lo vuelve a abrir por su cuenta.
    auto_start_attempted: AtomicBool,
}

impl Engine {
    pub fn new() -> Arc<Self> {
        let (status, _) = watch::channel(EngineStatus {
            state: EngineState::Connecting,
            endpoint: connection::endpoint(),
            message: None,
            info: None,
            docker_desktop_available: diagnostics::docker_desktop_path().is_some(),
            launching: false,
        });
        Arc::new(Self {
            client: RwLock::new(None),
            status,
            wake: Notify::new(),
            launched_at: std::sync::Mutex::new(None),
            auto_start_attempted: AtomicBool::new(false),
        })
    }

    /// Cliente conectado o `EngineUnavailable`.
    pub async fn client(&self) -> AppResult<Docker> {
        self.client.read().await.clone().ok_or(AppError::EngineUnavailable)
    }

    pub fn status(&self) -> EngineStatus {
        self.status.borrow().clone()
    }

    /// Fuerza un reintento inmediato y espera (máx. 5 s) al siguiente estado.
    pub async fn retry(&self) -> EngineStatus {
        let mut rx = self.status.subscribe();
        rx.mark_unchanged();
        self.wake.notify_one();
        let _ = tokio::time::timeout(Duration::from_secs(5), rx.changed()).await;
        self.status()
    }

    /// Abre Docker Desktop y pasa a modo "iniciando" (reintentos frecuentes).
    pub fn launch_docker_desktop(&self) -> AppResult<()> {
        let path = diagnostics::docker_desktop_path()
            .ok_or_else(|| AppError::NotFound("No se encontró Docker Desktop".into()))?;
        // En segundo plano: `docker desktop start` arranca el motor sin abrir el
        // panel de Docker Desktop (queda solo en la bandeja del sistema). Si la
        // CLI no está o es antigua, se abre Docker Desktop como antes.
        let mut cli = std::process::Command::new(crate::docker::cli::docker_exe());
        cli.args(["desktop", "start", "--detach"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cli.creation_flags(0x0800_0000); // sin ventana de consola
        }
        let background = cli.status().map(|s| s.success()).unwrap_or(false);
        if !background {
            std::process::Command::new(path)
                .spawn()
                .map_err(|e| AppError::Internal(format!("No se pudo abrir Docker Desktop: {e}")))?;
        }
        *self.launched_at.lock().unwrap() = Some(Instant::now());
        self.wake.notify_one();
        Ok(())
    }

    fn launching(&self) -> bool {
        let mut at = self.launched_at.lock().unwrap();
        match *at {
            Some(t) if t.elapsed() < LAUNCH_TIMEOUT => true,
            Some(_) => {
                *at = None;
                false
            }
            None => false,
        }
    }

    fn publish(&self, app: &AppHandle, status: EngineStatus) {
        self.status.send_replace(status.clone());
        let _ = app.emit(STATUS_EVENT, status);
    }

    fn base_status(&self, state: EngineState, message: Option<String>) -> EngineStatus {
        EngineStatus {
            state,
            endpoint: connection::endpoint(),
            message,
            info: None,
            docker_desktop_available: diagnostics::docker_desktop_path().is_some(),
            launching: self.launching(),
        }
    }
}

/// Lanza el bucle de supervisión. Se ejecuta durante toda la vida de la app.
pub fn spawn(app: AppHandle, engine: Arc<Engine>, settings: Arc<SettingsStore>) {
    tauri::async_runtime::spawn(async move {
        let mut attempt = 0usize;
        loop {
            match connection::connect().await {
                Ok(docker) => {
                    attempt = 0;
                    *engine.launched_at.lock().unwrap() = None;
                    engine.auto_start_attempted.store(true, Ordering::Relaxed);
                    let info = system::engine_info(&docker).await.ok();
                    *engine.client.write().await = Some(docker.clone());
                    let mut status = engine.base_status(EngineState::Connected, None);
                    status.info = info;
                    engine.publish(&app, status);

                    // Permanece aquí mientras el Engine responda.
                    events::run_until_disconnected(&app, &docker).await;

                    *engine.client.write().await = None;
                    engine.publish(
                        &app,
                        engine.base_status(
                            EngineState::Connecting,
                            Some("Se perdió la conexión con Docker Engine".into()),
                        ),
                    );
                }
                Err(err) => {
                    let (state, message) = diagnostics::classify(&err);

                    // Arranque automático: solo la primera vez y si está activado.
                    if state == EngineState::NotRunning
                        && settings.get().auto_start_docker
                        && !engine.auto_start_attempted.swap(true, Ordering::Relaxed)
                        && diagnostics::docker_desktop_path().is_some()
                    {
                        let _ = engine.launch_docker_desktop();
                    }

                    engine.publish(&app, engine.base_status(state, Some(message)));

                    let delay = if engine.launching() {
                        LAUNCH_POLL
                    } else {
                        let d = BACKOFF[attempt.min(BACKOFF.len() - 1)];
                        attempt += 1;
                        d
                    };
                    tokio::select! {
                        _ = tokio::time::sleep(delay) => {}
                        _ = engine.wake.notified() => { attempt = 0; }
                    }
                }
            }
        }
    });
}
