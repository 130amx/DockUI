//! Métricas agregadas de CPU y memoria.
//!
//! Diseño para no consumir recursos de más (docs/ARCHITECTURE.md §5.4):
//! - Solo hay trabajo mientras exista al menos un suscriptor.
//! - Un stream de estadísticas por contenedor en ejecución (Docker las envía
//!   cada ~1 s); un agregador emite una muestra combinada cada 2 s.
//! - Al quedarse sin suscriptores se cancelan todas las tareas.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bollard::models::ContainerStatsResponse;
use bollard::query_parameters::{ListContainersOptionsBuilder, StatsOptionsBuilder};
use bollard::Docker;
use futures_util::StreamExt;
use tauri::async_runtime::JoinHandle;
use tauri::ipc::Channel;

use crate::docker::{supervisor::Engine, system::container_name};
use crate::models::{ContainerUsage, ResourceSample};

const TICK: Duration = Duration::from_secs(2);
const WARMUP_TICKS: u32 = 3;

#[derive(Clone)]
struct Usage {
    name: String,
    /// Porcentaje al estilo `docker stats` (100 % = un núcleo).
    cpu_raw: f64,
    memory: u64,
}

type Latest = Arc<Mutex<HashMap<String, Usage>>>;

#[derive(Default)]
struct Inner {
    next_id: u32,
    subscribers: HashMap<u32, Channel<ResourceSample>>,
    task: Option<JoinHandle<()>>,
}

pub struct StatsHub {
    inner: Mutex<Inner>,
}

impl StatsHub {
    pub fn new() -> Arc<Self> {
        Arc::new(Self { inner: Mutex::new(Inner::default()) })
    }

    pub fn subscribe(self: &Arc<Self>, engine: Arc<Engine>, channel: Channel<ResourceSample>) -> u32 {
        let mut inner = self.inner.lock().unwrap();
        inner.next_id += 1;
        let id = inner.next_id;
        inner.subscribers.insert(id, channel);
        if inner.task.is_none() {
            let hub = Arc::downgrade(self);
            inner.task = Some(tauri::async_runtime::spawn(aggregate(hub, engine)));
        }
        id
    }

    pub fn unsubscribe(&self, id: u32) {
        let mut inner = self.inner.lock().unwrap();
        inner.subscribers.remove(&id);
        if inner.subscribers.is_empty() {
            if let Some(task) = inner.task.take() {
                task.abort();
            }
        }
    }

    /// Envía la muestra y descarta los canales cerrados (ventana recargada, etc.).
    fn broadcast(&self, sample: &ResourceSample) {
        let mut inner = self.inner.lock().unwrap();
        inner.subscribers.retain(|_, ch| ch.send(sample.clone()).is_ok());
        if inner.subscribers.is_empty() {
            if let Some(task) = inner.task.take() {
                task.abort();
            }
        }
    }
}

/// Conjunto de streams por contenedor. Al soltarse (tarea cancelada) aborta todos.
#[derive(Default)]
struct Streams(HashMap<String, JoinHandle<()>>);

impl Drop for Streams {
    fn drop(&mut self) {
        for (_, h) in self.0.drain() {
            h.abort();
        }
    }
}

async fn aggregate(hub: std::sync::Weak<StatsHub>, engine: Arc<Engine>) {
    let latest: Latest = Arc::default();
    let mut streams = Streams::default();
    let mut ticker = tokio::time::interval(TICK);
    let mut ticks: u32 = 0;

    loop {
        ticker.tick().await;
        ticks = ticks.saturating_add(1);
        let Some(hub) = hub.upgrade() else { return };

        let Ok(docker) = engine.client().await else {
            // Sin conexión: se limpia y se espera a que vuelva.
            streams.0.drain().for_each(|(_, h)| h.abort());
            latest.lock().unwrap().clear();
            continue;
        };

        let running = ListContainersOptionsBuilder::default()
            .filters(&HashMap::from([("status", vec!["running"])]))
            .build();
        let Ok(containers) = docker.list_containers(Some(running)).await else { continue };

        // Reconciliar: abrir streams nuevos y cerrar los de contenedores parados.
        let ids: HashMap<String, String> = containers
            .iter()
            .filter_map(|c| c.id.clone().map(|id| (id, container_name(c))))
            .collect();
        streams.0.retain(|id, h| {
            let keep = ids.contains_key(id);
            if !keep {
                h.abort();
                latest.lock().unwrap().remove(id);
            }
            keep
        });
        for (id, name) in &ids {
            if !streams.0.contains_key(id) {
                let handle = tauri::async_runtime::spawn(follow(
                    docker.clone(),
                    id.clone(),
                    name.clone(),
                    latest.clone(),
                ));
                streams.0.insert(id.clone(), handle);
            }
        }

        let status = engine.status();
        let host_cpus = status.info.as_ref().map(|i| i.cpus).unwrap_or(1).max(1) as f64;
        let memory_total = status.info.as_ref().map(|i| i.memory_total).unwrap_or(0);

        let snapshot: Vec<(String, Usage)> = latest
            .lock()
            .unwrap()
            .iter()
            .filter(|(id, _)| ids.contains_key(*id))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();

        // Calentamiento: no se emite una muestra incompleta (que mostraría 0 B)
        // mientras llegan las primeras lecturas. Como mucho se espera 3 ticks,
        // para no bloquearse si un contenedor no devuelve estadísticas.
        if snapshot.len() < ids.len() && ticks <= WARMUP_TICKS {
            continue;
        }

        let cpu_raw: f64 = snapshot.iter().map(|(_, u)| u.cpu_raw).sum();
        let memory_used: u64 = snapshot.iter().map(|(_, u)| u.memory).sum();

        let mut top: Vec<ContainerUsage> = snapshot
            .into_iter()
            .map(|(id, u)| ContainerUsage {
                id,
                name: u.name,
                cpu_percent: u.cpu_raw / host_cpus,
                memory_used: u.memory,
            })
            .collect();
        top.sort_by(|a, b| {
            b.cpu_percent
                .total_cmp(&a.cpu_percent)
                .then(b.memory_used.cmp(&a.memory_used))
        });

        hub.broadcast(&ResourceSample {
            timestamp: now_ms(),
            cpu_percent: (cpu_raw / host_cpus).clamp(0.0, 100.0),
            memory_used,
            memory_total,
            running: ids.len() as u32,
            containers: top,
        });
    }
}

/// Sigue el stream de estadísticas de un contenedor y guarda la última lectura.
async fn follow(docker: Docker, id: String, name: String, latest: Latest) {
    let opts = StatsOptionsBuilder::default().stream(true).one_shot(false).build();
    let mut stream = docker.stats(&id, Some(opts));
    while let Some(Ok(stats)) = stream.next().await {
        if let Some((cpu_raw, memory)) = compute(&stats) {
            latest
                .lock()
                .unwrap()
                .insert(id.clone(), Usage { name: name.clone(), cpu_raw, memory });
        }
    }
    latest.lock().unwrap().remove(&id);
}

/// Misma fórmula que `docker stats` (CLI).
fn compute(s: &ContainerStatsResponse) -> Option<(f64, u64)> {
    let cpu = s.cpu_stats.as_ref()?;
    let pre = s.precpu_stats.as_ref()?;

    let total = cpu.cpu_usage.as_ref().and_then(|u| u.total_usage).unwrap_or(0);
    let pre_total = pre.cpu_usage.as_ref().and_then(|u| u.total_usage).unwrap_or(0);
    let system = cpu.system_cpu_usage.unwrap_or(0);
    let pre_system = pre.system_cpu_usage.unwrap_or(0);

    let online = cpu
        .online_cpus
        .filter(|n| *n > 0)
        .map(|n| n as f64)
        .or_else(|| {
            cpu.cpu_usage
                .as_ref()
                .and_then(|u| u.percpu_usage.as_ref())
                .map(|v| v.len() as f64)
        })
        .unwrap_or(1.0);

    // La primera lectura no tiene muestra previa: CPU 0 hasta la siguiente.
    let cpu_raw = if pre_system > 0 && system > pre_system && total >= pre_total {
        (total - pre_total) as f64 / (system - pre_system) as f64 * online * 100.0
    } else {
        0.0
    };

    let mem = s.memory_stats.as_ref()?;
    let usage = mem.usage.unwrap_or(0);
    // cgroup v2: inactive_file; cgroup v1: total_inactive_file.
    let cache = mem
        .stats
        .as_ref()
        .and_then(|m| m.get("inactive_file").or_else(|| m.get("total_inactive_file")).copied())
        .unwrap_or(0);

    Some((cpu_raw, usage.saturating_sub(cache)))
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
