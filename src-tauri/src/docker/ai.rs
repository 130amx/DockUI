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
//! hacer que Dockly llame a una dirección arbitraria.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bollard::models::ContainerSummary;
use bollard::query_parameters::ListContainersOptionsBuilder;
use bollard::Docker;
use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::json;
use tauri::async_runtime::JoinHandle;
use tauri::ipc::Channel;

use crate::docker::system::container_name;
use crate::docker::tools;
use crate::error::{AppError, AppResult};
use crate::models::{
    AiDiscovery, AiModel, AiProviderIssue, AiSource, ChatChunk, ChatMessage, ChatStats,
};

const OLLAMA_PORT: u16 = 11434;
const MODEL_RUNNER_URL: &str = "http://127.0.0.1:12434";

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

        Ok(tags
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
                    endpoint: endpoint.to_string(),
                }
            })
            .collect())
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
                "Solo se pueden borrar desde Dockly los modelos de Ollama".into(),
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

    async fn stream_openai(
        &self,
        model: &AiModel,
        messages: Vec<ChatMessage>,
        emit: &(dyn Fn(ChatChunk) + Send + Sync),
    ) -> Result<Option<ChatStats>, String> {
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
        let msgs = vec![ChatMessage { role: "user".into(), content: "Cuenta del 1 al 10 separando con comas.".into() }];
        let stats = ai.stream(model, msgs, false, &emit).await.expect("respuesta");

        let parts = deltas.lock().unwrap();
        let text: String = parts.concat();
        println!("fragmentos: {} · texto: {text:?} · stats: {stats:?}", parts.len());
        assert!(parts.len() > 1, "debería llegar en varios fragmentos");
        assert!(!text.trim().is_empty());
        assert!(stats.map(|s| s.tokens > 0).unwrap_or(false));
    }
}
