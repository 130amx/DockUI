//! Extensión Hugging Face: buscar modelos GGUF y descargarlos a un contenedor Ollama.
//!
//! - Búsqueda y archivos: API pública de Hugging Face (sin token, solo lectura).
//! - Descarga: la hace el propio Ollama (`POST /api/pull` con `hf.co/autor/repo:CUANT`),
//!   así el modelo queda directamente disponible en el Chat.
//!
//! Seguridad: el id del repositorio y la referencia se validan antes de usarse, y
//! el destino se resuelve aquí a partir del nombre de un contenedor Ollama real.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bollard::exec::{CreateExecOptions, StartExecResults};
use bollard::query_parameters::ListContainersOptionsBuilder;
use bollard::Docker;
use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::json;
use tauri::async_runtime::JoinHandle;

use crate::docker::ai::{check_status, for_each_line, is_ollama, ollama_endpoint};
use crate::docker::system::container_name;
use crate::error::{AppError, AppResult};
use crate::models::{HfModel, HfQuant, HfRepo, OllamaDownloads, OllamaTarget, PullEvent};

const HF_API: &str = "https://huggingface.co/api";

/// Script fijo (sin datos del usuario) que se ejecuta en el contenedor Ollama:
/// - `P …`: procesos `ollama pull` (el patrón va partido para no encontrarse a sí mismo).
/// - `B tamaño usado_kb segundos_sin_cambios`: archivos `-partial` de los blobs.
const DOWNLOADS_SCRIPT: &str = r#"d="${OLLAMA_MODELS:-/root/.ollama/models}"; now=$(date +%s)
for p in /proc/[0-9]*/cmdline; do c=$(tr '\0' ' ' < "$p" 2>/dev/null) || continue; case "$c" in *"ollama"" pull "*) echo "P $c";; esac; done
for f in "$d"/blobs/*-partial; do [ -f "$f" ] || continue; set -- $(stat -c '%s %Y' "$f"); echo "B $1 $(du -k "$f" | cut -f1) $((now - $2))"; done"#;

/// Segundos sin cambios a partir de los cuales una descarga a medias se da por parada.
const STALLED_AFTER_SECS: u64 = 30;
const SEARCH_LIMIT: u32 = 30;

pub struct HuggingFace {
    /// Cliente HTTPS para la API de Hugging Face.
    hub: reqwest::Client,
    /// Cliente para Ollama (local). Sin timeout total: una descarga puede durar mucho.
    local: reqwest::Client,
    pulls: Mutex<HashMap<u32, JoinHandle<()>>>,
    next: Mutex<u32>,
}

impl HuggingFace {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            hub: reqwest::Client::builder()
                .user_agent(concat!("Dockly/", env!("CARGO_PKG_VERSION")))
                .connect_timeout(Duration::from_secs(8))
                .timeout(Duration::from_secs(20))
                .build()
                .expect("cliente HTTPS"),
            local: reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(3))
                .build()
                .expect("cliente HTTP"),
            pulls: Mutex::default(),
            next: Mutex::new(0),
        })
    }

    /// Repositorios GGUF ordenados por descargas. Consulta vacía = los más populares.
    pub async fn search(&self, query: &str) -> AppResult<Vec<HfModel>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Item {
            id: String,
            #[serde(default)]
            downloads: u64,
            #[serde(default)]
            likes: u64,
            created_at: Option<String>,
            pipeline_tag: Option<String>,
        }
        let limit = SEARCH_LIMIT.to_string();
        let mut params = vec![
            ("filter", "gguf"),
            ("sort", "downloads"),
            ("direction", "-1"),
            ("limit", limit.as_str()),
        ];
        let q = query.trim();
        if !q.is_empty() {
            params.push(("search", q));
        }
        let items: Vec<Item> = self.get_json(&format!("{HF_API}/models"), &params).await?;
        Ok(items
            .into_iter()
            .map(|i| HfModel {
                id: i.id,
                downloads: i.downloads,
                likes: i.likes,
                created_at: i.created_at,
                pipeline: i.pipeline_tag,
            })
            .collect())
    }

    /// Cuantizaciones GGUF de un repositorio, de menor a mayor tamaño.
    pub async fn repo(&self, id: &str) -> AppResult<HfRepo> {
        if !valid_repo_id(id) {
            return Err(AppError::InvalidInput(format!("Repositorio no válido: {id}")));
        }
        #[derive(Deserialize)]
        struct Entry {
            #[serde(rename = "type")]
            kind: String,
            path: String,
            #[serde(default)]
            size: u64,
            lfs: Option<Lfs>,
        }
        #[derive(Deserialize)]
        struct Lfs {
            size: u64,
        }
        let entries: Vec<Entry> = self
            .get_json(&format!("{HF_API}/models/{id}/tree/main"), &[("recursive", "true")])
            .await?;

        let mut quants: Vec<HfQuant> = Vec::new();
        let mut split: Vec<String> = Vec::new();
        for e in entries.into_iter().filter(|e| e.kind == "file") {
            let file = e.path.rsplit('/').next().unwrap_or(&e.path).to_string();
            if !file.to_lowercase().ends_with(".gguf") || file.to_lowercase().contains("mmproj") {
                continue;
            }
            let Some(quant) = quant_of(&file) else { continue };
            if is_split(&file) {
                split.push(quant);
                continue;
            }
            if quants.iter().any(|q| q.quant.eq_ignore_ascii_case(&quant)) {
                continue;
            }
            quants.push(HfQuant {
                ollama_ref: format!("hf.co/{id}:{quant}"),
                quant,
                file,
                size: e.lfs.map(|l| l.size).unwrap_or(e.size),
                recommended: false,
            });
        }
        quants.sort_by_key(|q| q.size);
        split.sort();
        split.dedup();
        split.retain(|s| !quants.iter().any(|q| q.quant.eq_ignore_ascii_case(s)));

        // Recomendada: Q4_K_M (buen equilibrio calidad/tamaño); si no, la Q4 más pequeña.
        let pick = quants
            .iter()
            .position(|q| q.quant.eq_ignore_ascii_case("Q4_K_M"))
            .or_else(|| quants.iter().position(|q| q.quant.to_uppercase().contains("Q4")))
            .or_else(|| (!quants.is_empty()).then_some(quants.len() / 2));
        if let Some(i) = pick {
            quants[i].recommended = true;
        }
        Ok(HfRepo { id: id.to_string(), quants, split_only: split })
    }

    /// Contenedores Ollama en ejecución y si se pueden usar como destino.
    pub async fn targets(docker: &Docker) -> AppResult<Vec<OllamaTarget>> {
        let opts = ListContainersOptionsBuilder::default()
            .filters(&HashMap::from([("status", vec!["running"])]))
            .build();
        Ok(docker
            .list_containers(Some(opts))
            .await?
            .iter()
            .filter(|c| is_ollama(c))
            .map(|c| OllamaTarget {
                container: container_name(c),
                issue: ollama_endpoint(c)
                    .is_none()
                    .then(|| "No publica el puerto 11434".to_string()),
            })
            .collect())
    }

    /// Qué está descargando ahora un contenedor Ollama, lo haya iniciado Dockly o no.
    pub async fn downloads(docker: &Docker, container: &str) -> AppResult<OllamaDownloads> {
        let opts = ListContainersOptionsBuilder::default()
            .filters(&HashMap::from([("status", vec!["running"])]))
            .build();
        let list = docker.list_containers(Some(opts)).await?;
        let target = list
            .iter()
            .find(|c| is_ollama(c) && container_name(c) == container)
            .ok_or_else(|| AppError::NotFound(format!("No hay un contenedor Ollama en ejecución llamado {container}")))?;
        let id = target.id.clone().unwrap_or_else(|| container.to_string());

        let exec = docker
            .create_exec(
                &id,
                CreateExecOptions {
                    cmd: Some(vec!["/bin/sh", "-c", DOWNLOADS_SCRIPT]),
                    attach_stdout: Some(true),
                    attach_stderr: Some(false),
                    tty: Some(false),
                    ..Default::default()
                },
            )
            .await?;
        let mut out = String::new();
        if let StartExecResults::Attached { mut output, .. } = docker.start_exec(&exec.id, None).await? {
            while let Some(Ok(chunk)) = output.next().await {
                out.push_str(&String::from_utf8_lossy(&chunk.into_bytes()));
            }
        }
        Ok(parse_downloads(&out))
    }

    /// Inicia la descarga en segundo plano. Devuelve un id para cancelarla.
    pub async fn start_pull(
        self: &Arc<Self>,
        docker: &Docker,
        container: &str,
        reference: &str,
        emit: impl Fn(PullEvent) + Send + Sync + 'static,
    ) -> AppResult<u32> {
        if !valid_ollama_ref(reference) {
            return Err(AppError::InvalidInput(format!("Referencia no válida: {reference}")));
        }
        let opts = ListContainersOptionsBuilder::default()
            .filters(&HashMap::from([("status", vec!["running"])]))
            .build();
        let list = docker.list_containers(Some(opts)).await?;
        let target = list
            .iter()
            .find(|c| is_ollama(c) && container_name(c) == container)
            .ok_or_else(|| AppError::NotFound(format!("No hay un contenedor Ollama en ejecución llamado {container}")))?;
        let endpoint = ollama_endpoint(target).ok_or_else(|| {
            AppError::InvalidInput(format!("{container} no publica el puerto 11434"))
        })?;

        let id = {
            let mut n = self.next.lock().unwrap();
            *n += 1;
            *n
        };
        let this = Arc::clone(self);
        let reference = reference.to_string();
        let task = tauri::async_runtime::spawn(async move {
            let event = match this.pull(&endpoint, &reference, &emit).await {
                Ok(()) => PullEvent::Done,
                Err(message) => PullEvent::Error { message },
            };
            emit(event);
            this.pulls.lock().unwrap().remove(&id);
        });
        self.pulls.lock().unwrap().insert(id, task);
        Ok(id)
    }

    /// Cancela una descarga. Ollama conserva lo descargado y lo reanuda si se repite.
    pub fn cancel_pull(&self, id: u32) {
        if let Some(task) = self.pulls.lock().unwrap().remove(&id) {
            task.abort();
        }
    }

    /// `POST /api/pull` en streaming; agrega el progreso de todas las capas.
    pub async fn pull(&self, endpoint: &str, reference: &str, emit: &(dyn Fn(PullEvent) + Send + Sync)) -> Result<(), String> {
        #[derive(Deserialize)]
        struct Line {
            status: Option<String>,
            digest: Option<String>,
            total: Option<u64>,
            completed: Option<u64>,
            error: Option<String>,
        }
        let resp = self
            .local
            .post(format!("{endpoint}/api/pull"))
            .json(&json!({ "model": reference, "stream": true }))
            .send()
            .await
            .map_err(|e| format!("Ollama no responde en {endpoint}: {e}"))?;
        let resp = check_status(resp).await?;

        let mut layers: HashMap<String, (u64, u64)> = HashMap::new();
        let mut success = false;
        for_each_line(resp, |line| {
            let l: Line = serde_json::from_str(line).map_err(|e| format!("Respuesta inesperada de Ollama: {e}"))?;
            if let Some(err) = l.error {
                return Err(friendly_pull_error(&err));
            }
            if let (Some(d), Some(total)) = (l.digest.as_ref(), l.total) {
                layers.insert(d.clone(), (l.completed.unwrap_or(0), total));
            }
            let status = l.status.unwrap_or_default();
            // Ollama no siempre informa del último fragmento de las capas pequeñas:
            // tras verificar, todo está descargado.
            if status == "success" || status.starts_with("verifying") || status.starts_with("writing") {
                layers.values_mut().for_each(|(c, t)| *c = *t);
            }
            if status == "success" {
                success = true;
            }
            let (completed, total) = layers.values().fold((0, 0), |a, (c, t)| (a.0 + c, a.1 + t));
            emit(PullEvent::Progress {
                status,
                completed: (total > 0).then_some(completed),
                total: (total > 0).then_some(total),
            });
            Ok(true)
        })
        .await?;
        if success {
            Ok(())
        } else {
            Err("La descarga terminó sin confirmación de Ollama".into())
        }
    }

    async fn get_json<T: for<'de> Deserialize<'de>>(&self, url: &str, query: &[(&str, &str)]) -> AppResult<T> {
        let resp = self
            .hub
            .get(url)
            .query(query)
            .send()
            .await
            .map_err(|e| AppError::Internal(format!("No se pudo conectar con Hugging Face: {e}")))?;
        match resp.status().as_u16() {
            200..=299 => {}
            401 | 403 => {
                return Err(AppError::InvalidInput(
                    "Este repositorio es privado o requiere aceptar condiciones en Hugging Face".into(),
                ))
            }
            404 => return Err(AppError::NotFound("No existe en Hugging Face".into())),
            429 => return Err(AppError::Conflict("Hugging Face está limitando las peticiones; prueba en un minuto".into())),
            s => return Err(AppError::Internal(format!("Hugging Face respondió {s}"))),
        }
        resp.json()
            .await
            .map_err(|e| AppError::Internal(format!("Respuesta inesperada de Hugging Face: {e}")))
    }
}

fn parse_downloads(out: &str) -> OllamaDownloads {
    let mut d = OllamaDownloads { cli_models: Vec::new(), completed: 0, total: 0, stalled: 0 };
    for line in out.lines() {
        let mut parts = line.split_whitespace();
        match parts.next() {
            Some("P") => {
                if let Some(model) = parts.last().filter(|m| {
                    // Solo para mostrarlo: nombre de modelo de Ollama razonable (sin opciones como --insecure).
                    !m.starts_with('-')
                        && m.len() <= 200
                        && m.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | ':' | '.' | '_' | '-'))
                }) {
                    if !d.cli_models.iter().any(|x| x == model) {
                        d.cli_models.push(model.to_string());
                    }
                }
            }
            Some("B") => {
                let nums: Vec<u64> = parts.filter_map(|p| p.parse().ok()).collect();
                let [size, used_kb, idle] = nums[..] else { continue };
                if idle > STALLED_AFTER_SECS {
                    d.stalled += 1;
                } else {
                    // El archivo se reserva entero al empezar: lo ocupado en disco es lo descargado.
                    d.total += size;
                    d.completed += (used_kb * 1024).min(size);
                }
            }
            _ => {}
        }
    }
    d
}

fn friendly_pull_error(err: &str) -> String {
    let lower = err.to_lowercase();
    if lower.contains("401") || lower.contains("403") || lower.contains("unauthorized") {
        "Este modelo requiere aceptar condiciones o un token de Hugging Face".into()
    } else if lower.contains("no space left") {
        "No queda espacio en el disco de Docker".into()
    } else {
        format!("Ollama: {err}")
    }
}

/// `autor/nombre` con caracteres seguros.
fn valid_repo_id(id: &str) -> bool {
    let ok = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    match id.split_once('/') {
        Some((a, b)) => ok(a) && ok(b) && !a.starts_with('.') && !b.starts_with('.'),
        None => false,
    }
}

/// `hf.co/autor/nombre:CUANT`
fn valid_ollama_ref(r: &str) -> bool {
    let Some(rest) = r.strip_prefix("hf.co/") else { return valid_library_ref(r) };
    let (repo, tag) = rest.rsplit_once(':').unwrap_or((rest, "latest"));
    valid_repo_id(repo) && !tag.is_empty() && tag.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// Modelo de la librería oficial de Ollama: `qwen3.5:9b`, `usuario/modelo:tag`.
fn valid_library_ref(r: &str) -> bool {
    let (name, tag) = r.rsplit_once(':').unwrap_or((r, "latest"));
    let part = |s: &str| {
        !s.is_empty()
            && s.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
            && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
    };
    let parts: Vec<&str> = name.split('/').collect();
    parts.len() <= 2
        && parts.iter().all(|p| part(p))
        && !tag.is_empty()
        && tag.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// Extrae la cuantización del nombre de archivo: `Qwen2.5-7B-Instruct-Q4_K_M.gguf` → `Q4_K_M`.
fn quant_of(file: &str) -> Option<String> {
    let stem = file.strip_suffix(".gguf").or_else(|| file.strip_suffix(".GGUF")).unwrap_or(file);
    stem.split(['-', '.'])
        .rev()
        .find(|t| {
            let u = t.to_uppercase();
            let starts_q = (u.starts_with('Q') || u.starts_with("IQ"))
                && u.trim_start_matches('I').chars().nth(1).is_some_and(|c| c.is_ascii_digit());
            starts_q || matches!(u.as_str(), "F16" | "BF16" | "F32") || u.starts_with("MXFP4")
        })
        .map(|t| t.to_uppercase())
}

/// Archivos partidos: `...-00001-of-00003.gguf`.
fn is_split(file: &str) -> bool {
    let lower = file.to_lowercase();
    lower
        .split('-')
        .collect::<Vec<_>>()
        .windows(2)
        .any(|w| w[0].len() == 5 && w[0].chars().all(|c| c.is_ascii_digit()) && w[1] == "of")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_container_downloads() {
        let out = "P ollama pull huihui_ai/qwen3.5-abliterated:9b \n\
                   P ollama pull huihui_ai/qwen3.5-abliterated:9b \n\
                   B 6000 2000 3\nB 100 1 500\nbasura\n";
        let d = parse_downloads(out);
        assert_eq!(d.cli_models, vec!["huihui_ai/qwen3.5-abliterated:9b"]);
        assert_eq!(d.total, 6000);
        assert_eq!(d.completed, 6000);
        assert_eq!(d.stalled, 1);
        let empty = parse_downloads("");
        assert!(empty.cli_models.is_empty() && empty.total == 0);
    }

    #[test]
    fn extracts_quantization() {
        assert_eq!(quant_of("qwen2.5-1.5b-instruct-q4_k_m.gguf").as_deref(), Some("Q4_K_M"));
        assert_eq!(quant_of("Llama-3.2-3B-Instruct-Q8_0.gguf").as_deref(), Some("Q8_0"));
        assert_eq!(quant_of("model.IQ4_XS.gguf").as_deref(), Some("IQ4_XS"));
        assert_eq!(quant_of("gemma-3-4b-it-UD-Q4_K_XL.gguf").as_deref(), Some("Q4_K_XL"));
        assert_eq!(quant_of("phi-4-BF16.gguf").as_deref(), Some("BF16"));
        assert_eq!(quant_of("qwen2.5-1.5b-instruct-fp16.gguf"), None);
        assert_eq!(quant_of("Qwen3-8B-Q4_K_M-00001-of-00002.gguf").as_deref(), Some("Q4_K_M"));
    }

    #[test]
    fn detects_split_files() {
        assert!(is_split("Qwen3-8B-Q4_K_M-00001-of-00002.gguf"));
        assert!(!is_split("Qwen3-8B-Q4_K_M.gguf"));
    }

    #[test]
    fn validates_identifiers() {
        assert!(valid_repo_id("Qwen/Qwen2.5-1.5B-Instruct-GGUF"));
        assert!(!valid_repo_id("../etc"));
        assert!(!valid_repo_id("a/b/c"));
        assert!(!valid_repo_id("a/../b"));
        assert!(valid_ollama_ref("hf.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF:Q4_K_M"));
        // Modelos de la librería de Ollama.
        assert!(valid_ollama_ref("llama3.2"));
        assert!(valid_ollama_ref("qwen3.5:9b"));
        assert!(valid_ollama_ref("huihui_ai/qwen3.5-abliterated:9b"));
        assert!(!valid_ollama_ref("Qwen3.5:9b"));
        assert!(!valid_ollama_ref("a/b/c:1"));
        assert!(!valid_ollama_ref("qwen; rm -rf"));
        assert!(!valid_ollama_ref("../x"));
        assert!(!valid_ollama_ref("hf.co/x/y:Q4 ; rm"));
    }

    /// Contra Hugging Face real: busca y lista cuantizaciones.
    #[tokio::test]
    #[ignore = "requiere conexión a internet"]
    async fn searches_and_lists_real_repo() {
        let hf = HuggingFace::new();
        let found = hf.search("qwen2.5 0.5b instruct").await.expect("búsqueda");
        println!("resultados: {}", found.len());
        assert!(!found.is_empty());
        let repo = hf.repo("Qwen/Qwen2.5-0.5B-Instruct-GGUF").await.expect("repo");
        for q in &repo.quants {
            println!("{} {} {}{}", q.quant, q.size, q.ollama_ref, if q.recommended { " ★" } else { "" });
        }
        assert!(repo.quants.iter().any(|q| q.recommended));
    }

    /// Descarga real de un modelo de prueba (~48 MB) a Ollama y lo borra después.
    #[tokio::test]
    #[ignore = "requiere internet, Docker y un contenedor Ollama; descarga ~48 MB"]
    async fn pulls_into_real_ollama() {
        use crate::docker::connection;
        let docker = connection::connect().await.expect("Engine");
        let targets = HuggingFace::targets(&docker).await.expect("destinos");
        let target = targets.iter().find(|t| t.issue.is_none()).expect("Ollama utilizable");
        let list = docker.list_containers(None::<bollard::query_parameters::ListContainersOptions>).await.unwrap();
        let c = list.iter().find(|c| container_name(c) == target.container).unwrap();
        let endpoint = ollama_endpoint(c).unwrap();

        let hf = HuggingFace::new();
        let reference = "hf.co/ggml-org-dev/tinygemma3-GGUF:Q8_0";
        let events = Arc::new(Mutex::new(0usize));
        let last = Arc::new(Mutex::new(None::<(u64, u64)>));
        let (e2, l2) = (events.clone(), last.clone());
        let emit = move |ev: PullEvent| {
            *e2.lock().unwrap() += 1;
            if let PullEvent::Progress { completed: Some(c), total: Some(t), .. } = ev {
                *l2.lock().unwrap() = Some((c, t));
            }
        };
        hf.pull(&endpoint, reference, &emit).await.expect("descarga");
        println!("eventos: {} · último progreso: {:?}", events.lock().unwrap(), last.lock().unwrap());
        let (c, t) = last.lock().unwrap().expect("hubo progreso");
        assert_eq!(c, t);

        // Limpieza: borrar el modelo descargado.
        let resp = reqwest::Client::new()
            .delete(format!("{endpoint}/api/delete"))
            .json(&json!({ "model": reference }))
            .send()
            .await
            .unwrap();
        assert!(resp.status().is_success(), "borrado: {}", resp.status());
    }
}
