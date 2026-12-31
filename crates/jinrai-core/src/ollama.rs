use anyhow::{Context, Result, anyhow};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;
use tokio::sync::mpsc;

pub const DEFAULT_OLLAMA_URL: &str = "http://localhost:11434";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
    /// Optional local image file paths attached to this turn for multimodal Vision LLMs.
    /// Encoded to base64 (with auto-downscaling) only at request-build time, never persisted as base64.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<String>,
}

impl ChatMessage {
    pub fn text(role: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            role: role.into(),
            content: content.into(),
            images: Vec::new(),
        }
    }

    pub fn with_images(
        role: impl Into<String>,
        content: impl Into<String>,
        images: Vec<String>,
    ) -> Self {
        Self {
            role: role.into(),
            content: content.into(),
            images,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OllamaModelInfo {
    pub name: String,
    pub size_bytes: u64,
    pub parameter_size: Option<String>,
    pub quantization_level: Option<String>,
    /// True when the model is hosted remotely/online-only (external cloud provider OR Ollama Cloud `*:cloud`/`*-cloud`/`remote_host`).
    #[serde(default)]
    pub is_cloud: bool,
    /// Authoritative thinking/reasoning support reported by server metadata (e.g. Ollama `/api/show`
    /// `capabilities`, OpenRouter `supported_parameters`, or llama-server `/props`), when known.
    #[serde(default)]
    pub supports_thinking: Option<bool>,
    /// Authoritative vision/image-input support reported by server metadata (e.g. Ollama `/api/show`
    /// `capabilities`/`projector_info`, OpenRouter `architecture.modality`, or llama-server `/props`).
    #[serde(default)]
    pub supports_vision: Option<bool>,
}

/// Parses Ollama `POST /api/show` JSON to determine whether a model supports vision input.
/// Prefers the native `capabilities` array (`"vision"`), falling back to `projector_info` or
/// `vision.*` / `clip.*` tensor metadata.
pub fn parse_ollama_show_vision(val: &serde_json::Value) -> Option<bool> {
    if let Some(caps) = val.get("capabilities").and_then(|c| c.as_array()) {
        let has_vision = caps.iter().any(|item| {
            item.as_str()
                .is_some_and(|s| s.eq_ignore_ascii_case("vision"))
        });
        return Some(has_vision);
    }
    if val.get("projector_info").is_some_and(|v| !v.is_null()) {
        return Some(true);
    }
    if let Some(mi) = val.get("model_info").and_then(|m| m.as_object()) {
        let has_vision_keys = mi.keys().any(|k| {
            let low = k.to_ascii_lowercase();
            low.contains("vision.") || low.starts_with("clip.")
        });
        if has_vision_keys {
            return Some(true);
        }
    }
    None
}

/// Parses Ollama `POST /api/show` JSON to determine whether a model supports thinking traces.
/// Prefers the native `capabilities` array (Ollama 0.9+), falling back to inspecting `template`.
pub fn parse_ollama_show_thinking(val: &serde_json::Value) -> Option<bool> {
    if let Some(caps) = val.get("capabilities").and_then(|c| c.as_array()) {
        let has_thinking = caps.iter().any(|item| {
            item.as_str()
                .is_some_and(|s| s.eq_ignore_ascii_case("thinking"))
        });
        return Some(has_thinking);
    }
    if let Some(tpl) = val.get("template").and_then(|t| t.as_str()) {
        let trimmed = tpl.trim();
        if !trimmed.is_empty() {
            let low = trimmed.to_ascii_lowercase();
            let has_thinking = trimmed.contains(".Thinking")
                || low.contains("<think>")
                || low.contains("<|thought|>")
                || low.contains("enable_thinking");
            return Some(has_thinking);
        }
    }
    None
}

fn is_ollama_unsupported_thinking_error(status: reqwest::StatusCode, body: &str) -> bool {
    status == reqwest::StatusCode::BAD_REQUEST
        && body.to_ascii_lowercase().contains("does not support thinking")
}

/// Returns `true` when an Ollama model routes traffic to an online/cloud host rather than running
/// locally (either `/api/tags` reported `remote_host`/`remote_model`, or the model tag ends with
/// `:cloud` / `-cloud`).
pub fn is_ollama_cloud_model(name: &str, remote_host: Option<&str>) -> bool {
    if let Some(host) = remote_host.map(str::trim).filter(|s| !s.is_empty())
        && !crate::providers::is_local_or_lan_url(host)
    {
        return true;
    }
    let low = name.trim().to_ascii_lowercase();
    if low.ends_with(":cloud") || low.ends_with("-cloud") {
        return true;
    }
    if let Some((_, tag)) = low.split_once(':') {
        return tag == "cloud"
            || tag.ends_with("-cloud")
            || tag.starts_with("cloud-")
            || tag.contains("-cloud-");
    }
    false
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ChatOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub num_ctx: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeat_penalty: Option<f32>,
    /// Optional JSON Schema for protocol-level constrained structured decoding
    /// (Ollama `format`, OpenAI `response_format`, Gemini `responseSchema`).
    #[serde(skip)]
    pub structured_schema: Option<serde_json::Value>,
    /// Optional schema identifier for OpenAI `json_schema.name` (defaults to `"jinrai_output"`).
    #[serde(skip)]
    pub structured_schema_name: Option<String>,
}

impl ChatOptions {
    pub fn is_empty(&self) -> bool {
        self.num_ctx.is_none() && self.temperature.is_none() && self.repeat_penalty.is_none()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RunningModelPs {
    pub name: String,
    pub size_bytes: u64,
    pub size_vram_bytes: u64,
    pub context_length: Option<u32>,
}

impl RunningModelPs {
    pub fn gpu_pct(&self) -> u8 {
        if self.size_bytes == 0 {
            return 0;
        }
        ((self.size_vram_bytes as f64 / self.size_bytes as f64) * 100.0)
            .round()
            .clamp(0.0, 100.0) as u8
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum StreamDelta {
    Thinking(String),
    Content(String),
    Done {
        prompt_eval_count: Option<u64>,
        eval_count: Option<u64>,
        tok_per_sec: Option<f64>,
    },
    Cancelled,
    Error(String),
}

#[derive(Debug, Deserialize)]
struct TagsResponse {
    #[serde(default)]
    models: Vec<RawTagModel>,
}

#[derive(Debug, Deserialize)]
struct RawTagModel {
    name: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    remote_host: Option<String>,
    #[serde(default)]
    remote_model: Option<String>,
    #[serde(default)]
    details: Option<RawModelDetails>,
}

#[derive(Debug, Deserialize)]
struct RawModelDetails {
    parameter_size: Option<String>,
    quantization_level: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct OllamaWireMessage {
    pub role: String,
    pub content: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<String>,
}

/// Converts internal `ChatMessage`s (holding local image file paths) into Ollama `/api/chat`
/// wire messages with auto-downscaled base64 image payloads, coalescing all leading `system`
/// messages into ONE single leading `system` message so chat templates never drop earlier blocks.
pub fn build_ollama_wire_messages(
    messages: &[ChatMessage],
    max_edge_px: u32,
) -> Vec<OllamaWireMessage> {
    let mut out: Vec<OllamaWireMessage> = Vec::with_capacity(messages.len());
    let mut leading_sys: Vec<String> = Vec::new();
    let mut saw_non_system = false;

    for m in messages {
        if !saw_non_system && m.role == "system" && m.images.is_empty() {
            let trimmed = m.content.trim();
            if !trimmed.is_empty() {
                leading_sys.push(trimmed.to_string());
            }
            continue;
        }
        if !saw_non_system {
            saw_non_system = true;
            if !leading_sys.is_empty() {
                out.push(OllamaWireMessage {
                    role: "system".to_string(),
                    content: leading_sys.join("\n\n---\n\n"),
                    images: Vec::new(),
                });
            }
        }
        let encoded: Vec<String> = m
            .images
            .iter()
            .filter_map(|p| {
                crate::provider_adapters::encode_vision_image(
                    std::path::Path::new(p),
                    max_edge_px,
                )
                .ok()
                .map(|img| img.base64_data)
            })
            .collect();
        let content = if m.content.trim().is_empty() && !encoded.is_empty() {
            "Describe this image.".to_string()
        } else {
            m.content.clone()
        };
        out.push(OllamaWireMessage {
            role: m.role.clone(),
            content,
            images: encoded,
        });
    }
    if !saw_non_system && !leading_sys.is_empty() {
        out.push(OllamaWireMessage {
            role: "system".to_string(),
            content: leading_sys.join("\n\n---\n\n"),
            images: Vec::new(),
        });
    }
    out
}

#[derive(Debug, Serialize)]
struct ChatRequest<'a> {
    model: &'a str,
    messages: &'a [OllamaWireMessage],
    stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    think: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    format: Option<&'a serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    options: Option<&'a ChatOptions>,
}

#[derive(Debug, Deserialize)]
struct PsResponse {
    #[serde(default)]
    models: Vec<RawPsModel>,
}

#[derive(Debug, Deserialize)]
struct RawPsModel {
    name: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    size_vram: u64,
    #[serde(default)]
    context_length: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct RawStreamChunk {
    #[serde(default)]
    message: Option<RawStreamMessage>,
    #[serde(default)]
    done: bool,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    prompt_eval_count: Option<u64>,
    #[serde(default)]
    eval_count: Option<u64>,
    #[serde(default)]
    eval_duration: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct RawStreamMessage {
    #[serde(default)]
    content: String,
    #[serde(default)]
    thinking: Option<String>,
}

#[derive(Clone)]
pub struct OllamaClient {
    base_url: String,
    http: reqwest::Client,
    /// Optional per-provider timeout override in seconds:
    /// `None` = Auto defaults, `Some(0)` = Unlimited, `Some(n)` = exact seconds.
    timeout_override: Option<u64>,
}

impl OllamaClient {
    pub fn new(base_url: impl Into<String>) -> Result<Self> {
        Self::with_timeout(base_url, None)
    }

    pub fn with_timeout(base_url: impl Into<String>, timeout_secs: Option<u64>) -> Result<Self> {
        let base_url = base_url.into().trim().trim_end_matches('/').to_string();
        let timeout_override = timeout_secs.map(|v| if v == 0 { 0 } else { v.clamp(5, 86_400) });
        let connect_dur = match timeout_override {
            Some(0) => Duration::from_secs(60),
            Some(n) => Duration::from_secs((n / 3).clamp(5, 60).min(n)),
            None => Duration::from_secs(10),
        };
        let mut builder = reqwest::Client::builder().connect_timeout(connect_dur);
        match timeout_override {
            Some(0) => {} // Unlimited: no read timeout
            Some(n) => {
                builder = builder.read_timeout(Duration::from_secs(n));
            }
            None => {
                builder = builder.read_timeout(Duration::from_secs(
                    crate::providers::LlmProviderConfig::DEFAULT_LOCAL_TIMEOUT_SECS,
                ));
            }
        }
        let http = builder.build().context("failed to build HTTP client")?;
        Ok(Self {
            base_url,
            http,
            timeout_override,
        })
    }

    fn apply_timeout(&self, req: reqwest::RequestBuilder, auto_default_secs: u64) -> reqwest::RequestBuilder {
        match self.timeout_override {
            Some(0) => req,
            Some(n) => req.timeout(Duration::from_secs(n)),
            None => req.timeout(Duration::from_secs(auto_default_secs)),
        }
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub async fn list_models(&self) -> Result<Vec<OllamaModelInfo>> {
        let url = format!("{}/api/tags", self.base_url);
        let resp = self
            .apply_timeout(self.http.get(&url), 10)
            .send()
            .await
            .with_context(|| format!("could not connect to Ollama at {}", self.base_url))?
            .error_for_status()
            .with_context(|| format!("Ollama returned error from {url}"))?;
        let parsed: TagsResponse = resp.json().await.context("invalid /api/tags JSON")?;
        let mut out: Vec<OllamaModelInfo> = parsed
            .models
            .into_iter()
            .map(|m| {
                let has_remote_model = m
                    .remote_model
                    .as_deref()
                    .is_some_and(|s| !s.trim().is_empty());
                let is_cloud =
                    is_ollama_cloud_model(&m.name, m.remote_host.as_deref()) || has_remote_model;
                OllamaModelInfo {
                    name: m.name,
                    size_bytes: m.size,
                    parameter_size: m.details.as_ref().and_then(|d| d.parameter_size.clone()),
                    quantization_level: m
                        .details
                        .as_ref()
                        .and_then(|d| d.quantization_level.clone()),
                    is_cloud,
                    supports_thinking: None,
                    supports_vision: None,
                }
            })
            .collect();
        out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        Ok(out)
    }

    pub async fn preload_model(&self, model: &str, num_ctx: Option<u32>) -> Result<()> {
        let url = format!("{}/api/generate", self.base_url);
        let mut body = serde_json::json!({
            "model": model,
            "prompt": "",
            "stream": false,
        });
        if let Some(ctx) = num_ctx {
            body["options"] = serde_json::json!({ "num_ctx": ctx });
        }
        self.apply_timeout(self.http.post(&url), 120)
            .json(&body)
            .send()
            .await
            .with_context(|| format!("failed to preload model '{model}' at {}", self.base_url))?
            .error_for_status()
            .with_context(|| format!("Ollama preload error for '{model}'"))?;
        Ok(())
    }

    pub async fn list_running_models(&self) -> Result<Vec<RunningModelPs>> {
        let url = format!("{}/api/ps", self.base_url);
        let resp = self
            .apply_timeout(self.http.get(&url), 6)
            .send()
            .await
            .with_context(|| format!("failed to query {url}"))?
            .error_for_status()?;
        let parsed: PsResponse = resp.json().await.context("invalid /api/ps JSON")?;
        Ok(parsed
            .models
            .into_iter()
            .map(|m| RunningModelPs {
                name: m.name,
                size_bytes: m.size,
                size_vram_bytes: m.size_vram,
                context_length: m.context_length,
            })
            .collect())
    }

    /// Queries `POST /api/show` (metadata-only, zero VRAM load) to detect whether `model`
    /// natively supports thinking traces and/or vision input in a single round-trip.
    pub async fn probe_model_capabilities(
        &self,
        model: &str,
    ) -> Result<(Option<bool>, Option<bool>)> {
        let m = model.trim();
        if m.is_empty() {
            return Ok((None, None));
        }
        let url = format!("{}/api/show", self.base_url);
        let resp = self
            .apply_timeout(self.http.post(&url), 6)
            .json(&serde_json::json!({ "model": m }))
            .send()
            .await
            .with_context(|| format!("failed to query {url} for '{m}'"))?
            .error_for_status()?;
        let val: serde_json::Value = resp.json().await.context("invalid /api/show JSON")?;
        Ok((
            parse_ollama_show_thinking(&val),
            parse_ollama_show_vision(&val),
        ))
    }

    /// Queries `POST /api/show` (metadata-only, zero VRAM load) to detect whether `model`
    /// natively supports thinking traces.
    pub async fn probe_model_thinking(&self, model: &str) -> Result<Option<bool>> {
        Ok(self.probe_model_capabilities(model).await?.0)
    }

    pub async fn chat_once(
        &self,
        model: &str,
        messages: &[ChatMessage],
        think: Option<bool>,
        options: Option<&ChatOptions>,
    ) -> Result<String> {
        let url = format!("{}/api/chat", self.base_url);
        let opt_ref = options.filter(|o| !o.is_empty());
        let format_ref = options.and_then(|o| o.structured_schema.as_ref());
        let wire_messages = build_ollama_wire_messages(
            messages,
            crate::provider_adapters::VISION_MAX_EDGE_PX,
        );
        let mut resp = self
            .apply_timeout(self.http.post(&url), 180)
            .json(&ChatRequest {
                model,
                messages: &wire_messages,
                stream: false,
                think,
                format: format_ref,
                options: opt_ref,
            })
            .send()
            .await
            .with_context(|| format!("failed to POST {url}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            if think.is_some() && is_ollama_unsupported_thinking_error(status, &body) {
                resp = self
                    .apply_timeout(self.http.post(&url), 180)
                    .json(&ChatRequest {
                        model,
                        messages: &wire_messages,
                        stream: false,
                        think: None,
                        format: format_ref,
                        options: opt_ref,
                    })
                    .send()
                    .await
                    .with_context(|| format!("failed to POST {url}"))?;
                if !resp.status().is_success() {
                    let s2 = resp.status();
                    let b2 = resp.text().await.unwrap_or_default();
                    return Err(anyhow!("Ollama HTTP {s2}: {}", b2.trim()));
                }
            } else {
                return Err(anyhow!("Ollama HTTP {status}: {}", body.trim()));
            }
        }
        let chunk: RawStreamChunk = resp.json().await.context("invalid /api/chat JSON")?;
        if let Some(err) = chunk.error {
            return Err(anyhow!(err));
        }
        Ok(chunk.message.map(|m| m.content).unwrap_or_default())
    }

    pub async fn chat_stream(
        &self,
        model: &str,
        messages: &[ChatMessage],
        think: Option<bool>,
        options: Option<&ChatOptions>,
        cancel: Arc<AtomicBool>,
        tx: mpsc::UnboundedSender<StreamDelta>,
    ) -> Result<()> {
        let url = format!("{}/api/chat", self.base_url);
        let opt_ref = options.filter(|o| !o.is_empty());
        let format_ref = options.and_then(|o| o.structured_schema.as_ref());
        let wire_messages = build_ollama_wire_messages(
            messages,
            crate::provider_adapters::VISION_MAX_EDGE_PX,
        );
        let mut resp = self
            .http
            .post(&url)
            .json(&ChatRequest {
                model,
                messages: &wire_messages,
                stream: true,
                think,
                format: format_ref,
                options: opt_ref,
            })
            .send()
            .await
            .with_context(|| format!("failed to POST {url}"))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            if think.is_some() && is_ollama_unsupported_thinking_error(status, &body) {
                resp = self
                    .http
                    .post(&url)
                    .json(&ChatRequest {
                        model,
                        messages: &wire_messages,
                        stream: true,
                        think: None,
                        format: format_ref,
                        options: opt_ref,
                    })
                    .send()
                    .await
                    .with_context(|| format!("failed to POST {url}"))?;
                if !resp.status().is_success() {
                    let s2 = resp.status();
                    let b2 = resp.text().await.unwrap_or_default();
                    let msg = format!("Ollama HTTP {s2}: {}", b2.trim());
                    let _ = tx.send(StreamDelta::Error(msg.clone()));
                    return Err(anyhow!(msg));
                }
            } else {
                let msg = format!("Ollama HTTP {status}: {}", body.trim());
                let _ = tx.send(StreamDelta::Error(msg.clone()));
                return Err(anyhow!(msg));
            }
        }

        let mut stream = resp.bytes_stream();
        let mut buf = String::new();
        let mut sent_done = false;

        while let Some(chunk_res) = stream.next().await {
            if cancel.load(Ordering::Relaxed) {
                let _ = tx.send(StreamDelta::Cancelled);
                return Ok(());
            }
            let bytes = match chunk_res {
                Ok(b) => b,
                Err(err) => {
                    let msg = format!("stream read error: {err}");
                    let _ = tx.send(StreamDelta::Error(msg.clone()));
                    return Err(anyhow!(msg));
                }
            };
            buf.push_str(&String::from_utf8_lossy(&bytes));

            while let Some(nl_idx) = buf.find('\n') {
                let line = buf[..nl_idx].trim().to_string();
                buf.drain(..=nl_idx);
                if line.is_empty() {
                    continue;
                }
                for delta in parse_stream_ndjson_line(&line)? {
                    if matches!(delta, StreamDelta::Done { .. }) {
                        sent_done = true;
                    }
                    let _ = tx.send(delta);
                }
            }
        }

        let tail = buf.trim();
        if !tail.is_empty() {
            for delta in parse_stream_ndjson_line(tail)? {
                if matches!(delta, StreamDelta::Done { .. }) {
                    sent_done = true;
                }
                let _ = tx.send(delta);
            }
        }
        if !sent_done {
            let _ = tx.send(StreamDelta::Done {
                prompt_eval_count: None,
                eval_count: None,
                tok_per_sec: None,
            });
        }
        Ok(())
    }
}

pub fn parse_stream_ndjson_line(line: &str) -> Result<Vec<StreamDelta>> {
    let chunk: RawStreamChunk =
        serde_json::from_str(line).with_context(|| format!("malformed NDJSON line: {line}"))?;
    if let Some(err) = chunk.error {
        return Ok(vec![StreamDelta::Error(err)]);
    }
    let mut out = Vec::new();
    if let Some(msg) = chunk.message {
        if let Some(t) = msg.thinking
            && !t.is_empty()
        {
            out.push(StreamDelta::Thinking(t));
        }
        if !msg.content.is_empty() {
            out.push(StreamDelta::Content(msg.content));
        }
    }
    if chunk.done {
        let tok_per_sec = match (chunk.eval_count, chunk.eval_duration) {
            (Some(ec), Some(ns)) if ns > 0 && ec > 0 => Some(ec as f64 / (ns as f64 / 1e9)),
            _ => None,
        };
        out.push(StreamDelta::Done {
            prompt_eval_count: chunk.prompt_eval_count,
            eval_count: chunk.eval_count,
            tok_per_sec,
        });
    }
    Ok(out)
}

/// Builds a concise prompt asking the local Ollama model to compact older turns
/// into a dense summary while preserving goals, decisions, constraints, and file paths.
pub fn build_compaction_messages(older_turns: &[crate::TurnRecord]) -> Vec<ChatMessage> {
    let mut transcript = String::new();
    for t in older_turns {
        let speaker = if t.role == "user" { "User" } else { "Assistant" };
        transcript.push_str(speaker);
        transcript.push_str(": ");
        let body = t.content.trim();
        if body.len() > 4000 {
            let mut end = 4000;
            while !body.is_char_boundary(end) && end > 0 {
                end -= 1;
            }
            transcript.push_str(&body[..end]);
            transcript.push_str("… [truncated]");
        } else {
            transcript.push_str(body);
        }
        transcript.push_str("\n\n");
    }

    vec![
        ChatMessage::text(
            "system",
            "You compact earlier conversation history into a concise, high-signal markdown bullet summary. Preserve: user goals, key decisions, constraints, file paths, parameter choices, and unresolved questions. Omit pleasantries and repetition.",
        ),
        ChatMessage::text(
            "user",
            format!(
                "Summarize these {} earlier messages so the conversation can continue seamlessly:\n\n{}",
                older_turns.len(),
                transcript
            ),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_thinking_and_content_ndjson() {
        let line = r#"{"message":{"role":"assistant","thinking":"plan first","content":"Hello!"},"done":false}"#;
        let deltas = parse_stream_ndjson_line(line).unwrap();
        assert_eq!(
            deltas,
            vec![
                StreamDelta::Thinking("plan first".into()),
                StreamDelta::Content("Hello!".into()),
            ]
        );
    }

    #[test]
    fn parses_done_metrics_and_error() {
        let done_line = r#"{"done":true,"prompt_eval_count":42,"eval_count":100,"eval_duration":2000000000}"#;
        assert_eq!(
            parse_stream_ndjson_line(done_line).unwrap(),
            vec![StreamDelta::Done {
                prompt_eval_count: Some(42),
                eval_count: Some(100),
                tok_per_sec: Some(50.0),
            }]
        );

        let err_line = r#"{"error":"model not found"}"#;
        assert_eq!(
            parse_stream_ndjson_line(err_line).unwrap(),
            vec![StreamDelta::Error("model not found".into())]
        );

        let ps = RunningModelPs {
            name: "gemma4:latest".into(),
            size_bytes: 10_000,
            size_vram_bytes: 9_500,
            context_length: Some(32768),
        };
        assert_eq!(ps.gpu_pct(), 95);

        let msgs = build_compaction_messages(&[crate::TurnRecord {
            id: "1".into(),
            session_id: "s".into(),
            seq: 0,
            role: "user".into(),
            content: "Plan our Rust migration".into(),
            thinking: String::new(),
            model: String::new(),
            kind: crate::TurnKind::Chat,
            images: Vec::new(),
            created_at: String::new(),
        }]);
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0].role, "system");
        assert!(msgs[1].content.contains("Plan our Rust migration"));
    }

    #[test]
    fn detects_ollama_cloud_models_and_enforces_online_gate() {
        assert!(is_ollama_cloud_model("qwen3-coder:480b-cloud", None));
        assert!(is_ollama_cloud_model("glm-4.6:cloud", None));
        assert!(is_ollama_cloud_model("deepseek-v3.1:671b-cloud", None));
        assert!(is_ollama_cloud_model("custom-model", Some("https://ollama.com")));
        assert!(!is_ollama_cloud_model("gemma4:26b", None));
        assert!(!is_ollama_cloud_model("qwen3:32b", Some("http://192.168.1.50:11434")));

        let local_ollama = crate::LlmProviderConfig::preset_ollama(DEFAULT_OLLAMA_URL);
        assert!(
            crate::enforce_model_online_gate(&local_ollama, "gemma4:26b", false).is_ok(),
            "Local Ollama model must be allowed when Global Online is OFF"
        );
        assert!(
            crate::enforce_model_online_gate(&local_ollama, "qwen3-coder:480b-cloud", false)
                .is_err(),
            "Ollama Cloud model must be blocked when Global Online is OFF"
        );
        assert!(
            crate::enforce_model_online_gate(&local_ollama, "qwen3-coder:480b-cloud", true)
                .is_ok(),
            "Ollama Cloud model must be allowed when Global Online is ON"
        );
    }
}
