//! Modelos de IA que se ejecutan en Docker: detección y chat en streaming.
//!
//! Orígenes soportados:
//! - **Ollama en contenedor**: contenedores en ejecución cuya imagen es de Ollama
//!   y que publican el puerto 11434 → `GET /api/tags`, `POST /api/chat`.
//! - **Docker Model Runner** (si está activado): `localhost:12434`, API
//!   compatible con OpenAI → `GET /engines/v1/models`, `POST /engines/v1/chat/completions`.
//!
//! Seguridad: la interfaz solo envía el `id` de un modelo detectado; la URL la
//! resuelve el backend desde su propia caché, así que la interfaz nunca puede
//! hacer que DockUI llame a una dirección arbitraria.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bollard::models::ContainerSummary;
use bollard::query_parameters::ListContainersOptionsBuilder;
use bollard::Docker;
use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::{json, Value};
use tauri::async_runtime::JoinHandle;
use tauri::ipc::Channel;

use crate::docker::system::container_name;
use crate::docker::{local_ai, tools};
use crate::error::{AppError, AppResult};
use crate::models::{
    AiDiscovery, AiModel, AiProviderIssue, AiSource, ChatChunk, ChatMessage, ChatStats,
};

const OLLAMA_PORT: u16 = 11434;
const MODEL_RUNNER_URL: &str = "http://127.0.0.1:12434";
/// Cuánto deja Ollama el modelo en memoria tras el último mensaje (por
/// defecto son 5 minutos y habría que volver a cargarlo a menudo).
const KEEP_ALIVE: &str = "30m";
/// Contexto con el que se empieza, y el que se usa si cabe en la gráfica.
const MIN_CONTEXT: u32 = 4_096;
const WIDE_CONTEXT: u32 = 16_384;

/// Modelo que Ollama tiene ahora mismo en memoria (`GET /api/ps`).
#[derive(Debug, Clone, Deserialize)]
struct LoadedModel {
    name: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    size_vram: u64,
    context_length: Option<u32>,
}

pub struct AiService {
    http: reqwest::Client,
    /// Modelos de la última detección, por `id`.
    known: Mutex<HashMap<String, AiModel>>,
    /// Respuestas en curso, por id de stream (para poder cancelarlas).
    streams: Mutex<HashMap<u32, JoinHandle<()>>>,
    next_stream: Mutex<u32>,
}

impl AiService {
    pub fn new() -> Arc<Self> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(3))
            .build()
            .expect("cliente HTTP");
        Arc::new(Self {
            http,
            known: Mutex::default(),
            streams: Mutex::default(),
            next_stream: Mutex::new(0),
        })
    }

    // ── Detección ──────────────────────────────────────────────────────────

    pub async fn discover(&self, docker: &Docker) -> AppResult<AiDiscovery> {
        // Hará falta al chatear, para elegir el contexto.
        local_ai::warm_nvidia_vram();
        let running = ListContainersOptionsBuilder::default()
            .filters(&HashMap::from([("status", vec!["running"])]))
            .build();
        let containers = docker.list_containers(Some(running)).await?;

        let mut models = Vec::new();
        let mut issues = Vec::new();

        let ollama_lookups = containers.iter().filter(|c| is_ollama(c)).map(|c| async move {
            let provider = container_name(c);
            match ollama_endpoint(c) {
                Some(endpoint) => (provider.clone(), self.ollama_models(&provider, &endpoint).await),
                None => (
                    provider,
                    Err(format!(
                        "El contenedor no publica el puerto {OLLAMA_PORT}. Recréalo con -p {OLLAMA_PORT}:{OLLAMA_PORT}."
                    )),
                ),
            }
        });
        let (ollama, runner) = tokio::join!(
            futures_util::future::join_all(ollama_lookups),
            self.model_runner_models()
        );

        for (provider, result) in ollama {
            match result {
                Ok(list) => models.extend(list),
                Err(message) => issues.push(AiProviderIssue { provider, message }),
            }
        }
        // Model Runner es opcional: si no responde, simplemente no está activado.
        models.extend(runner);

        *self.known.lock().unwrap() =
            models.iter().map(|m| (m.id.clone(), m.clone())).collect();

        Ok(AiDiscovery { models, issues })
    }

    async fn ollama_models(&self, provider: &str, endpoint: &str) -> Result<Vec<AiModel>, String> {
        #[derive(Deserialize)]
        struct Tags {
            #[serde(default)]
            models: Vec<Tag>,
        }
        #[derive(Deserialize)]
        struct Tag {
            name: String,
            size: Option<u64>,
            details: Option<Details>,
        }
        #[derive(Deserialize)]
        struct Details {
            family: Option<String>,
            parameter_size: Option<String>,
            quantization_level: Option<String>,
        }

        let tags: Tags = self
            .http
            .get(format!("{endpoint}/api/tags"))
            .timeout(Duration::from_secs(5))
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| format!("Ollama no responde en {endpoint}: {e}"))?
            .json()
            .await
            .map_err(|e| format!("Respuesta inesperada de Ollama: {e}"))?;

        let mut models: Vec<AiModel> = tags
            .models
            .into_iter()
            .map(|t| {
                let d = t.details;
                AiModel {
                    id: format!("ollama/{provider}/{}", t.name),
                    name: t.name,
                    source: AiSource::Ollama,
                    provider: provider.to_string(),
                    size: t.size,
                    parameter_size: d.as_ref().and_then(|d| d.parameter_size.clone()).filter(|s| !s.is_empty()),
                    quantization: d.as_ref().and_then(|d| d.quantization_level.clone()).filter(|s| !s.is_empty()),
                    family: d.and_then(|d| d.family).filter(|s| !s.is_empty()),
                    vision: false,
                    context_length: None,
                    endpoint: endpoint.to_string(),
                }
            })
            .collect();

        // Qué modelos entienden imágenes y cuánto contexto admiten (`/api/show`).
        let checks = models.iter().map(|m| async move {
            #[derive(Deserialize)]
            struct Show {
                #[serde(default)]
                capabilities: Vec<String>,
                #[serde(default)]
                model_info: serde_json::Map<String, Value>,
            }
            let resp = self
                .http
                .post(format!("{endpoint}/api/show"))
                .json(&json!({ "model": m.name }))
                .timeout(Duration::from_secs(5))
                .send()
                .await
                .ok()?;
            let show: Show = resp.json().await.ok()?;
            let context = show
                .model_info
                .iter()
                .find(|(k, _)| k.ends_with(".context_length"))
                .and_then(|(_, v)| v.as_u64())
                .map(|n| n.min(u32::MAX as u64) as u32);
            Some((show.capabilities.iter().any(|c| c == "vision"), context))
        });
        let info = futures_util::future::join_all(checks).await;
        for (m, i) in models.iter_mut().zip(info) {
            if let Some((vision, context)) = i {
                m.vision = vision;
                m.context_length = context;
            }
        }
        Ok(models)
    }

    async fn model_runner_models(&self) -> Vec<AiModel> {
        #[derive(Deserialize)]
        struct List {
            #[serde(default)]
            data: Vec<Item>,
        }
        #[derive(Deserialize)]
        struct Item {
            id: String,
        }

        let Ok(resp) = self
            .http
            .get(format!("{MODEL_RUNNER_URL}/engines/v1/models"))
            .timeout(Duration::from_millis(1500))
            .send()
            .await
        else {
            return Vec::new();
        };
        let Ok(list) = resp.json::<List>().await else { return Vec::new() };
        list.data
            .into_iter()
            .map(|m| AiModel {
                id: format!("runner/{}", m.id),
                name: m.id,
                source: AiSource::ModelRunner,
                provider: "Docker Model Runner".into(),
                size: None,
                parameter_size: None,
                quantization: None,
                family: None,
                vision: false,
                context_length: None,
                endpoint: MODEL_RUNNER_URL.into(),
            })
            .collect()
    }

    // ── Chat ───────────────────────────────────────────────────────────────

    /// Empieza una respuesta en streaming. Devuelve el id para poder cancelarla.
    pub fn start_chat(
        self: &Arc<Self>,
        model_id: &str,
        messages: Vec<ChatMessage>,
        tools: bool,
        channel: Channel<ChatChunk>,
    ) -> AppResult<u32> {
        let model = self
            .known
            .lock()
            .unwrap()
            .get(model_id)
            .cloned()
            .ok_or_else(|| AppError::NotFound("El modelo ya no está disponible. Actualiza la lista.".into()))?;
        if messages.is_empty() {
            return Err(AppError::InvalidInput("La conversación está vacía".into()));
        }
        if tools && !matches!(model.source, AiSource::Ollama) {
            return Err(AppError::InvalidInput(
                "El modo herramientas solo funciona, por ahora, con modelos de Ollama".into(),
            ));
        }

        let id = {
            let mut n = self.next_stream.lock().unwrap();
            *n += 1;
            *n
        };
        let this = self.clone();
        let task = tauri::async_runtime::spawn(async move {
            let emit = |c: ChatChunk| {
                let _ = channel.send(c);
            };
            let result = this.stream(&model, messages, tools, &emit).await;
            let last = match result {
                Ok(stats) => ChatChunk::Done { stats },
                Err(message) => ChatChunk::Error { message },
            };
            let _ = channel.send(last);
            this.streams.lock().unwrap().remove(&id);
        });
        self.streams.lock().unwrap().insert(id, task);
        Ok(id)
    }

    /// Cancela una respuesta. Al soltar la conexión, el servidor deja de generar.
    /// Borra un modelo de Ollama (`DELETE /api/delete`). Solo modelos detectados.
    pub async fn delete_model(&self, model_id: &str) -> AppResult<()> {
        let model = self
            .known
            .lock()
            .unwrap()
            .get(model_id)
            .cloned()
            .ok_or_else(|| AppError::NotFound("El modelo ya no está disponible".into()))?;
        if !matches!(model.source, AiSource::Ollama) {
            return Err(AppError::InvalidInput(
                "Solo se pueden borrar desde DockUI los modelos de Ollama".into(),
            ));
        }
        let resp = self
            .http
            .delete(format!("{}/api/delete", model.endpoint))
            .json(&json!({ "model": model.name }))
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(|e| AppError::Docker(format!("Ollama no responde: {e}")))?;
        check_status(resp).await.map_err(AppError::Docker)?;
        self.known.lock().unwrap().remove(model_id);
        Ok(())
    }

    pub fn cancel_chat(&self, id: u32) {
        if let Some(task) = self.streams.lock().unwrap().remove(&id) {
            task.abort();
        }
    }

    /// Respuesta en streaming, independiente de Tauri (se puede probar sin interfaz).
    pub async fn stream(
        &self,
        model: &AiModel,
        messages: Vec<ChatMessage>,
        tools: bool,
        emit: &(dyn Fn(ChatChunk) + Send + Sync),
    ) -> Result<Option<ChatStats>, String> {
        match model.source {
            AiSource::Ollama => self.stream_ollama(model, messages, tools, emit).await,
            AiSource::ModelRunner => self.stream_openai(model, messages, emit).await,
        }
    }

    async fn stream_ollama(
        &self,
        model: &AiModel,
        messages: Vec<ChatMessage>,
        tools: bool,
        emit: &(dyn Fn(ChatChunk) + Send + Sync),
    ) -> Result<Option<ChatStats>, String> {
        #[derive(Deserialize)]
        struct Line {
            message: Option<Msg>,
            #[serde(default)]
            done: bool,
            error: Option<String>,
            eval_count: Option<u32>,
            eval_duration: Option<u64>,
        }
        #[derive(Deserialize)]
        struct Msg {
            #[serde(default)]
            content: String,
            /// Modelos con razonamiento (qwen3, deepseek-r1…) lo envían aparte.
            #[serde(default)]
            thinking: Option<String>,
            #[serde(default)]
            tool_calls: Vec<RawCall>,
        }
        #[derive(Deserialize)]
        struct RawCall {
            function: RawFunction,
        }
        #[derive(Deserialize)]
        struct RawFunction {
            name: String,
            #[serde(default)]
            arguments: serde_json::Value,
        }

        let mut body = json!({ "model": model.name, "messages": messages, "stream": true });
        if tools {
            let mut msgs = vec![json!({ "role": "system", "content": tools::SYSTEM_PROMPT })];
            msgs.extend(messages.iter().map(|m| json!(m)));
            body["messages"] = json!(msgs);
            body["tools"] = tools::definitions();
        }
        // Ollama usa 4096 tokens de contexto por defecto y rechaza lo que no cabe
        // (las herramientas, el historial y las notas lo superan enseguida).
        let fits = model
            .size
            .zip(local_ai::nvidia_vram_mb())
            .is_some_and(|(size, vram)| local_ai::fits_with_wide_context(size, vram));
        let wanted = context_size(&body, model.context_length, if fits { WIDE_CONTEXT } else { MIN_CONTEXT });
        let loaded = self.loaded_model(model).await;
        let (num_ctx, reload) = reuse_context(wanted, model.context_length, loaded.as_ref());
        body["options"] = json!({ "num_ctx": num_ctx });
        body["keep_alive"] = json!(KEEP_ALIVE);

        if reload {
            // Sin mensajes, Ollama solo carga el modelo y contesta al terminar:
            // así se sabe cuándo acaba la carga y empieza a pensar.
            emit(ChatChunk::Loading { loading: true });
            let resp = self
                .http
                .post(format!("{}/api/chat", model.endpoint))
                .json(&json!({
                    "model": model.name,
                    "messages": [],
                    "stream": false,
                    "options": body["options"],
                    "keep_alive": KEEP_ALIVE,
                }))
                .send()
                .await
                .map_err(|e| format!("No se pudo contactar con Ollama: {e}"))?;
            check_status(resp).await?;
        }
        emit(ChatChunk::Loading { loading: false });

        let resp = self
            .http
            .post(format!("{}/api/chat", model.endpoint))
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("No se pudo contactar con Ollama: {e}"))?;
        let resp = check_status(resp).await?;

        let mut stats = None;
        let mut in_thinking = false;
        for_each_line(resp, |line| {
            let Ok(l) = serde_json::from_str::<Line>(line) else { return Ok(true) };
            if let Some(e) = l.error {
                return Err(e);
            }
            if let Some(m) = l.message {
                // El razonamiento se envuelve en <think> para que la interfaz lo pliegue.
                if let Some(t) = m.thinking.filter(|t| !t.is_empty()) {
                    let text = if in_thinking { t } else { format!("<think>{t}") };
                    in_thinking = true;
                    emit(ChatChunk::Delta { text });
                }
                if !m.content.is_empty() {
                    let text = if in_thinking {
                        in_thinking = false;
                        format!("</think>{}", m.content)
                    } else {
                        m.content
                    };
                    emit(ChatChunk::Delta { text });
                }
                for call in m.tool_calls {
                    if in_thinking {
                        in_thinking = false;
                        emit(ChatChunk::Delta { text: "</think>".into() });
                    }
                    // Algunos modelos devuelven los argumentos como texto JSON.
                    let arguments = match call.function.arguments {
                        serde_json::Value::String(s) => serde_json::from_str(&s).unwrap_or(serde_json::Value::String(s)),
                        serde_json::Value::Null => json!({}),
                        v => v,
                    };
                    let level = tools::level_of(&call.function.name).as_str().to_string();
                    emit(ChatChunk::ToolCall { name: call.function.name, arguments, level });
                }
            }
            if l.done {
                if in_thinking {
                    emit(ChatChunk::Delta { text: "</think>".into() });
                }
                stats = l.eval_count.map(|tokens| ChatStats {
                    tokens,
                    tokens_per_second: l
                        .eval_duration
                        .filter(|d| *d > 0)
                        .map(|d| tokens as f64 / (d as f64 / 1e9)),
                });
                return Ok(false);
            }
            Ok(true)
        })
        .await?;
        Ok(stats)
    }

    /// El modelo, si Ollama ya lo tiene en memoria.
    async fn loaded_model(&self, model: &AiModel) -> Option<LoadedModel> {
        #[derive(Deserialize)]
        struct Ps {
            #[serde(default)]
            models: Vec<LoadedModel>,
        }
        let resp = self
            .http
            .get(format!("{}/api/ps", model.endpoint))
            .timeout(Duration::from_secs(3))
            .send()
            .await
            .ok()?;
        let ps: Ps = resp.json().await.ok()?;
        ps.models.into_iter().find(|m| m.name == model.name)
    }

    async fn stream_openai(
        &self,
        model: &AiModel,
        messages: Vec<ChatMessage>,
        emit: &(dyn Fn(ChatChunk) + Send + Sync),
    ) -> Result<Option<ChatStats>, String> {
        // Model Runner usa el formato de OpenAI: las imágenes no se envían.
        let messages: Vec<ChatMessage> = messages.into_iter().map(|m| ChatMessage { images: None, ..m }).collect();
        #[derive(Deserialize)]
        struct Event {
            #[serde(default)]
            choices: Vec<Choice>,
            usage: Option<Usage>,
        }
        #[derive(Deserialize)]
        struct Choice {
            delta: Option<Delta>,
        }
        #[derive(Deserialize)]
        struct Delta {
            content: Option<String>,
        }
        #[derive(Deserialize)]
        struct Usage {
            completion_tokens: Option<u32>,
        }

        let started = std::time::Instant::now();
        let resp = self
            .http
            .post(format!("{}/engines/v1/chat/completions", model.endpoint))
            .json(&json!({
                "model": model.name,
                "messages": messages,
                "stream": true,
                "stream_options": { "include_usage": true }
            }))
            .send()
            .await
            .map_err(|e| format!("No se pudo contactar con Docker Model Runner: {e}"))?;
        let resp = check_status(resp).await?;

        let mut tokens = None;
        for_each_line(resp, |line| {
            let Some(data) = line.strip_prefix("data:").map(str::trim) else { return Ok(true) };
            if data == "[DONE]" {
                return Ok(false);
            }
            let Ok(ev) = serde_json::from_str::<Event>(data) else { return Ok(true) };
            for c in ev.choices {
                if let Some(text) = c.delta.and_then(|d| d.content).filter(|t| !t.is_empty()) {
                    emit(ChatChunk::Delta { text });
                }
            }
            if let Some(u) = ev.usage {
                tokens = u.completion_tokens;
            }
            Ok(true)
        })
        .await?;

        Ok(tokens.map(|tokens| ChatStats {
            tokens,
            tokens_per_second: Some(tokens as f64 / started.elapsed().as_secs_f64().max(0.001)),
        }))
    }
}

/// Tokens que se piden a Ollama: lo que ocupa la petición (unos 3 caracteres
/// por token, ~1.000 por imagen) más margen para la respuesta, hasta el máximo
/// que admite el modelo. Crece en saltos (4k, 8k, 16k…) para que Ollama no
/// recargue el modelo en cada mensaje, y no reserva de más: cada token de
/// contexto ocupa memoria de la gráfica.
fn context_size(body: &Value, max: Option<u32>, start: u32) -> u32 {
    let text = body.to_string();
    let images = body["messages"]
        .as_array()
        .map(|ms| ms.iter().filter_map(|m| m["images"].as_array()).map(Vec::len).sum::<usize>())
        .unwrap_or(0);
    let image_chars: usize = body["messages"]
        .as_array()
        .map(|ms| {
            ms.iter()
                .filter_map(|m| m["images"].as_array())
                .flatten()
                .filter_map(Value::as_str)
                .map(str::len)
                .sum()
        })
        .unwrap_or(0);
    let needed = (text.len() - image_chars) / 3 + images * 1_000 + 2_048;
    // Sin dato del modelo, 32k: lo que admite casi cualquiera actual.
    let max = max.unwrap_or(32_768).max(2_048);
    let mut n: u32 = start;
    while (n as usize) < needed && n < max {
        n = n.saturating_mul(2);
    }
    n.min(max)
}

/// Contexto que se pide al final y si obliga a (re)cargar el modelo. Cambiar el
/// contexto recarga el modelo entero, así que si ya está cargado con suficiente
/// se aprovecha. Excepción: si no cabe en la gráfica y con menos contexto iría
/// más rápido, sí se reduce.
fn reuse_context(wanted: u32, max: Option<u32>, loaded: Option<&LoadedModel>) -> (u32, bool) {
    let Some((l, current)) = loaded.and_then(|l| Some((l, l.context_length?))) else {
        return (wanted, true);
    };
    let spilled = l.size_vram > 0 && l.size_vram < l.size;
    let too_big = max.is_some_and(|m| current > m) || (spilled && wanted < current);
    if current >= wanted && !too_big {
        (current, false)
    } else {
        (wanted, true)
    }
}

pub(crate) fn is_ollama(c: &ContainerSummary) -> bool {
    let image = c.image.as_deref().unwrap_or("").to_lowercase();
    let repo = image.split(['@', ':']).next().unwrap_or("");
    repo == "ollama/ollama" || repo.ends_with("/ollama") || repo == "ollama"
}

/// URL en el host del puerto 11434 publicado por el contenedor.
pub(crate) fn ollama_endpoint(c: &ContainerSummary) -> Option<String> {
    let port = c
        .ports
        .as_deref()?
        .iter()
        .find(|p| p.private_port == OLLAMA_PORT && p.public_port.is_some())?;
    let host = match port.ip.as_deref() {
        None | Some("") | Some("0.0.0.0") | Some("::") => "127.0.0.1",
        Some(ip) => ip,
    };
    let host = if host.contains(':') { format!("[{host}]") } else { host.to_string() };
    Some(format!("http://{host}:{}", port.public_port?))
}

pub(crate) async fn check_status(resp: reqwest::Response) -> Result<reqwest::Response, String> {
    if resp.status().is_success() {
        return Ok(resp);
    }
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    // Ollama y Model Runner devuelven {"error": "..."} o {"error": {"message": "..."}}.
    let msg = serde_json::from_str::<serde_json::Value>(&body)
        .ok()
        .and_then(|v| {
            v.get("error").and_then(|e| {
                e.as_str().map(str::to_owned).or_else(|| e.get("message")?.as_str().map(str::to_owned))
            })
        })
        .unwrap_or(body);
    Err(format!("El modelo respondió {status}: {msg}"))
}

/// Recorre el cuerpo línea a línea (NDJSON o SSE). `f` devuelve `false` para terminar.
pub(crate) async fn for_each_line(
    resp: reqwest::Response,
    mut f: impl FnMut(&str) -> Result<bool, String>,
) -> Result<(), String> {
    let mut stream = resp.bytes_stream();
    let mut buf: Vec<u8> = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("Se cortó la respuesta del modelo: {e}"))?;
        buf.extend_from_slice(&chunk);
        while let Some(pos) = buf.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = buf.drain(..=pos).collect();
            let line = String::from_utf8_lossy(&line);
            let line = line.trim();
            if !line.is_empty() && !f(line)? {
                return Ok(());
            }
        }
    }
    let rest = String::from_utf8_lossy(&buf);
    if !rest.trim().is_empty() {
        f(rest.trim())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docker::connection;

    #[test]
    fn reuses_the_loaded_context() {
        let loaded = |ctx, size_vram| LoadedModel {
            name: "m".into(),
            size: 100,
            size_vram,
            context_length: Some(ctx),
        };
        let max = Some(262_144);
        // Sin cargar: hay que cargarlo.
        assert_eq!(reuse_context(16_384, max, None), (16_384, true));
        // Cargado con lo justo o de sobra: no se recarga.
        assert_eq!(reuse_context(16_384, max, Some(&loaded(16_384, 100))), (16_384, false));
        assert_eq!(reuse_context(4_096, max, Some(&loaded(32_768, 100))), (32_768, false));
        // Solo con el procesador tampoco.
        assert_eq!(reuse_context(4_096, max, Some(&loaded(32_768, 0))), (32_768, false));
        // Se queda corto: se recarga con más.
        assert_eq!(reuse_context(32_768, max, Some(&loaded(16_384, 100))), (32_768, true));
        // No cabe en la gráfica y se necesita menos: se reduce.
        assert_eq!(reuse_context(4_096, max, Some(&loaded(65_536, 60))), (4_096, true));
        assert_eq!(reuse_context(4_096, max, Some(&loaded(4_096, 60))), (4_096, false));
    }

    #[test]
    fn asks_for_enough_context() {
        let small = json!({ "messages": [{ "role": "user", "content": "hola" }] });
        assert_eq!(context_size(&small, Some(262_144), MIN_CONTEXT), 4_096);
        let long = json!({ "messages": [{ "role": "user", "content": "a".repeat(27_000) }] });
        assert_eq!(context_size(&long, Some(262_144), MIN_CONTEXT), 16_384);
        // La imagen cuenta como ~1.000 tokens, no por lo que ocupa en base64.
        let img = json!({ "messages": [{ "role": "user", "content": "", "images": ["x".repeat(400_000)] }] });
        assert_eq!(context_size(&img, Some(262_144), MIN_CONTEXT), 4_096);
        // Crece hasta lo que admite cada modelo, no más.
        let huge = json!({ "messages": [{ "role": "user", "content": "a".repeat(500_000) }] });
        assert_eq!(context_size(&huge, Some(262_144), MIN_CONTEXT), 262_144);
        assert_eq!(context_size(&huge, Some(32_768), MIN_CONTEXT), 32_768);
        assert_eq!(context_size(&huge, None, MIN_CONTEXT), 32_768);
        assert_eq!(context_size(&small, Some(2_048), MIN_CONTEXT), 2_048);
        // Si cabe en la gráfica, se empieza con más.
        assert_eq!(context_size(&small, Some(262_144), WIDE_CONTEXT), 16_384);
        assert_eq!(context_size(&small, Some(8_192), WIDE_CONTEXT), 8_192);
    }

    /// Contra el Engine real: detecta los modelos de los contenedores Ollama.
    #[tokio::test]
    #[ignore = "requiere Docker Engine y un contenedor Ollama"]
    async fn discovers_ollama_models() {
        let docker = connection::connect().await.expect("Engine");
        let ai = AiService::new();
        let found = ai.discover(&docker).await.expect("detección");
        println!("{:#?}", found.models.iter().map(|m| (&m.id, &m.parameter_size)).collect::<Vec<_>>());
        println!("issues: {:?}", found.issues);
        assert!(!found.models.is_empty(), "no se detectó ningún modelo");
    }

    /// Contra el modelo real: la respuesta llega en fragmentos y termina con estadísticas.
    #[tokio::test]
    #[ignore = "requiere Docker Engine y un contenedor Ollama con modelos"]
    async fn streams_a_real_answer() {
        let docker = connection::connect().await.expect("Engine");
        let ai = AiService::new();
        let found = ai.discover(&docker).await.expect("detección");
        // El modelo más pequeño, para que la prueba sea rápida.
        let model = found.models.iter().min_by_key(|m| m.size.unwrap_or(u64::MAX)).expect("algún modelo");
        println!("modelo: {}", model.name);

        let deltas = Arc::new(Mutex::new(Vec::<String>::new()));
        let sink = deltas.clone();
        let emit = move |c: ChatChunk| {
            if let ChatChunk::Delta { text } = c {
                sink.lock().unwrap().push(text);
            }
        };
        let msgs = vec![ChatMessage {
            role: "user".into(),
            content: "Cuenta del 1 al 10 separando con comas.".into(),
            images: None,
        }];
        let stats = ai.stream(model, msgs, false, &emit).await.expect("respuesta");

        let parts = deltas.lock().unwrap();
        let text: String = parts.concat();
        println!("fragmentos: {} · texto: {text:?} · stats: {stats:?}", parts.len());
        assert!(parts.len() > 1, "debería llegar en varios fragmentos");
        assert!(!text.trim().is_empty());
        assert!(stats.map(|s| s.tokens > 0).unwrap_or(false));
    }

    /// Contra el modelo ya cargado (o el más pequeño): el segundo mensaje no recarga.
    #[tokio::test]
    #[ignore = "requiere Docker Engine y un contenedor Ollama con modelos"]
    async fn second_message_does_not_reload() {
        let docker = connection::connect().await.expect("Engine");
        let ai = AiService::new();
        let found = ai.discover(&docker).await.expect("detección");
        tokio::time::sleep(Duration::from_secs(6)).await; // lectura de la gráfica
        let mut model = found.models.iter().min_by_key(|m| m.size.unwrap_or(u64::MAX)).expect("algún modelo");
        for m in &found.models {
            if ai.loaded_model(m).await.is_some() {
                model = m;
            }
        }
        println!("modelo: {} · gráfica: {:?} MB", model.name, local_ai::nvidia_vram_mb());
        let mut history = Vec::new();
        for (i, q) in ["Di solo: hola", "Di solo: adiós"].into_iter().enumerate() {
            history.push(ChatMessage { role: "user".into(), content: q.into(), images: None });
            let seen = Arc::new(Mutex::new(Vec::<bool>::new()));
            let sink = seen.clone();
            let emit = move |c: ChatChunk| {
                if let ChatChunk::Loading { loading } = c {
                    sink.lock().unwrap().push(loading);
                }
            };
            let started = std::time::Instant::now();
            ai.stream(model, history.clone(), false, &emit).await.expect("respuesta");
            let ctx = ai.loaded_model(model).await.and_then(|l| l.context_length);
            println!("mensaje {}: carga {:?} · {:?} · contexto {ctx:?}", i + 1, seen.lock().unwrap(), started.elapsed());
            if i == 1 {
                assert_eq!(*seen.lock().unwrap(), [false]);
            }
        }
    }
}
