//! Dedicated, schema-accurate per-provider LLM call interfaces & capability descriptors.
//!
//! Each supported API protocol (`Ollama`, `OpenAI / OpenAI-Compatible`, `Anthropic`, `Google Gemini`)
//! has its own request builder, role-normalization rules, thinking/reasoning schema, and
//! `ProviderCapabilities` descriptor so Ollama-specific options (`num_ctx`, `repeat_penalty`,
//! VRAM preload) never leak to cloud APIs and strict cloud schemas (e.g. alternating turns on
//! Anthropic/Gemini, `developer` role & omitted `temperature` on OpenAI `o`-series/`gpt-5`,
//! `thinkingConfig` family gating on Gemini 2.5 vs 3.x vs 2.0/Gemma) are always respected.

use crate::ollama::{ChatMessage, ChatOptions};
use crate::providers::{LlmProtocol, LlmProviderConfig};
use serde_json::{Map, Value, json};
use std::io::Cursor;
use std::path::Path;

/// Maximum long-edge dimension (px) for vision images sent to LLMs (preserves aspect ratio).
pub const VISION_MAX_EDGE_PX: u32 = 1536;
/// Maximum images attached to a single user turn.
pub const VISION_MAX_ATTACHMENTS_PER_TURN: usize = 4;
/// Number of most-recent user turns with images kept as live pixel payloads in LLM history.
pub const VISION_HISTORY_IMAGE_TURNS: usize = 2;

/// Base64-encoded image ready for wire transmission across Ollama / OpenAI / Anthropic / Gemini.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodedVisionImage {
    pub mime_type: String,
    pub base64_data: String,
}

/// Loads a local image file, downscales preserving aspect ratio if its longest edge exceeds
/// `max_edge_px`, encodes compactly (PNG for alpha/small graphics, JPEG q88 for larger photos/renders),
/// and returns its MIME type and base64 payload.
pub fn encode_vision_image(path: &Path, max_edge_px: u32) -> anyhow::Result<EncodedVisionImage> {
    let img = image::open(path)
        .map_err(|e| anyhow::anyhow!("failed to decode image '{}': {e}", path.display()))?;
    let (w, h) = (img.width(), img.height());
    let resized = if max_edge_px > 0 && w.max(h) > max_edge_px {
        img.resize(
            max_edge_px,
            max_edge_px,
            image::imageops::FilterType::Triangle,
        )
    } else {
        img
    };
    let (rw, rh) = (resized.width(), resized.height());
    let use_png = resized.color().has_alpha() || (u64::from(rw) * u64::from(rh) <= 512 * 512);
    let mut bytes = Vec::new();
    let mime_type = if use_png {
        resized
            .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
            .map_err(|e| anyhow::anyhow!("failed to encode PNG: {e}"))?;
        "image/png".to_string()
    } else {
        let rgb = resized.to_rgb8();
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 88);
        enc.encode_image(&rgb)
            .map_err(|e| anyhow::anyhow!("failed to encode JPEG: {e}"))?;
        "image/jpeg".to_string()
    };
    Ok(EncodedVisionImage {
        mime_type,
        base64_data: crate::export::base64_encode(&bytes),
    })
}

/// Retains `images` only on the most recent `max_vision_turns` user messages that contain images,
/// clearing older image payloads so conversation history stays fast and within context budgets.
pub fn prune_history_message_images(messages: &mut [ChatMessage], max_vision_turns: usize) {
    let mut kept = 0usize;
    for m in messages.iter_mut().rev() {
        if m.images.is_empty() {
            continue;
        }
        if kept < max_vision_turns {
            kept += 1;
        } else {
            m.images.clear();
        }
    }
}

/// Explicit UI & transport capability flags derived from the active provider protocol and model ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderCapabilities {
    /// Whether the provider supports explicit VRAM preloading (`/api/generate keep_alive`).
    pub supports_preload: bool,
    /// Whether `num_ctx` override applies (Ollama local context sizing).
    pub supports_num_ctx: bool,
    /// Whether `repeat_penalty` applies (Ollama local sampling).
    pub supports_repeat_penalty: bool,
    /// Whether live `/api/ps` GPU VRAM % telemetry is available.
    pub supports_gpu_telemetry: bool,
    /// Whether `temperature` is accepted by the selected model/schema.
    pub supports_temperature: bool,
    /// Whether the selected model supports native reasoning/thinking traces.
    pub supports_thinking: bool,
    /// Whether the selected model supports multimodal image (vision) inputs.
    pub supports_vision: bool,
    /// Whether the provider supports Anthropic-style explicit prompt caching on system blocks.
    pub supports_prompt_cache: bool,
}

/// Heuristic fallback for vision-capable model families when authoritative runtime/catalog
/// probe metadata is not available.
pub fn is_known_vision_model(model: &str) -> bool {
    let low = model
        .trim()
        .rsplit('/')
        .next()
        .unwrap_or(model)
        .to_ascii_lowercase();
    if low.is_empty() {
        return false;
    }
    if low.contains("-text") || low.contains("text-only") || low.contains("embed") {
        return false;
    }
    low.contains("vision")
        || low.contains("-vl")
        || low.contains("vl-")
        || low.contains("mmproj")
        || low.contains("llava")
        || low.contains("pixtral")
        || low.contains("minicpm-v")
        || low.contains("moondream")
        || low.contains("internvl")
        || low.contains("qwen2.5-vl")
        || low.contains("qwen3-vl")
        || low.contains("qwen3.5")
        || low.contains("qwen3.6")
        || low.contains("qwen3.8")
        || low.contains("gemma3")
        || low.contains("gemma-3")
        || low.contains("gemma4")
        || low.contains("gemma-4")
        || low.starts_with("gpt-4o")
        || low.starts_with("gpt-4.1")
        || low.starts_with("gpt-4.5")
        || low.starts_with("gpt-5")
        || low.starts_with("o1")
        || low.starts_with("o3")
        || low.starts_with("o4")
        || low.starts_with("claude-3")
        || low.starts_with("claude-sonnet-4")
        || low.starts_with("claude-opus-4")
        || low.starts_with("claude-haiku-4")
        || low.starts_with("claude-4")
        || low.starts_with("gemini-")
}

/// Computes exact capabilities for a `(provider, model)` pair using protocol + model family rules.
pub fn provider_capabilities(
    provider: &LlmProviderConfig,
    model: &str,
    thinking_enabled: bool,
) -> ProviderCapabilities {
    provider_capabilities_with_probes(provider, model, thinking_enabled, None, None)
}

/// Computes exact capabilities for a `(provider, model)` pair, preferring an authoritative
/// runtime/catalog `probed_thinking` result whenever available.
pub fn provider_capabilities_with_probe(
    provider: &LlmProviderConfig,
    model: &str,
    thinking_enabled: bool,
    probed_thinking: Option<bool>,
) -> ProviderCapabilities {
    provider_capabilities_with_probes(provider, model, thinking_enabled, probed_thinking, None)
}

/// Computes exact capabilities for a `(provider, model)` pair, preferring authoritative
/// runtime/catalog `probed_thinking` and `probed_vision` results (Ollama `/api/show`,
/// OpenRouter model metadata, or `llama-server /props`) whenever available.
pub fn provider_capabilities_with_probes(
    provider: &LlmProviderConfig,
    model: &str,
    thinking_enabled: bool,
    probed_thinking: Option<bool>,
    probed_vision: Option<bool>,
) -> ProviderCapabilities {
    match provider.protocol {
        LlmProtocol::Ollama => ProviderCapabilities {
            supports_preload: true,
            supports_num_ctx: true,
            supports_repeat_penalty: true,
            supports_gpu_telemetry: true,
            supports_temperature: true,
            supports_thinking: probed_thinking
                .unwrap_or_else(|| ollama_default_supports_thinking(model)),
            supports_vision: probed_vision.unwrap_or_else(|| is_known_vision_model(model)),
            supports_prompt_cache: false,
        },
        LlmProtocol::OpenAiCompatible => {
            let is_official_oai = provider
                .base_url
                .to_ascii_lowercase()
                .contains("api.openai.com");
            let reasoning = is_openai_reasoning_model(model);
            let supports_thinking = probed_thinking
                .unwrap_or_else(|| reasoning || is_known_thinking_model(model));
            let supports_vision = probed_vision.unwrap_or_else(|| is_known_vision_model(model));
            ProviderCapabilities {
                supports_preload: false,
                supports_num_ctx: false,
                supports_repeat_penalty: false,
                supports_gpu_telemetry: false,
                // OpenAI o1/o3/o4/gpt-5 reject custom `temperature` with HTTP 400.
                supports_temperature: !(is_official_oai && reasoning),
                supports_thinking,
                supports_vision,
                supports_prompt_cache: false,
            }
        }
        LlmProtocol::Anthropic => {
            let can_think = probed_thinking.unwrap_or_else(|| anthropic_supports_thinking(model));
            ProviderCapabilities {
                supports_preload: false,
                supports_num_ctx: false,
                supports_repeat_penalty: false,
                supports_gpu_telemetry: false,
                // Anthropic rejects custom `temperature` whenever `thinking` is enabled.
                supports_temperature: !(can_think && thinking_enabled),
                supports_thinking: can_think,
                supports_vision: probed_vision.unwrap_or(true),
                supports_prompt_cache: true,
            }
        }
        LlmProtocol::Gemini => {
            let can_think = probed_thinking
                .unwrap_or_else(|| gemini_thinking_mode(model) != GeminiThinkingMode::Unsupported);
            ProviderCapabilities {
                supports_preload: false,
                supports_num_ctx: false,
                supports_repeat_penalty: false,
                supports_gpu_telemetry: false,
                supports_temperature: true,
                supports_thinking: can_think,
                supports_vision: probed_vision.unwrap_or_else(|| is_known_vision_model(model)),
                supports_prompt_cache: false,
            }
        }
    }
}

/// Identifies open-weight / OpenAI-compatible models known to support native thinking/reasoning.
pub fn is_known_thinking_model(model: &str) -> bool {
    let low = model
        .trim()
        .rsplit('/')
        .next()
        .unwrap_or(model)
        .to_ascii_lowercase();
    if low.is_empty() {
        return false;
    }
    if is_openai_reasoning_model(&low) {
        return true;
    }
    if low.contains("deepseek-r1")
        || low.contains("deepseek-reasoner")
        || low.contains("qwq")
        || low.contains("gemma4")
        || low.contains("gemma-4")
        || low.contains("muse-glimmer")
        || low.contains("muse_glimmer")
        || low.contains("gpt-oss")
        || low.contains("magistral")
        || low.contains("cogito")
        || low.contains("phi-4-reasoning")
        || low.contains("phi4-reasoning")
        || low.contains("kimi-k2-thinking")
        || low.contains("minimax-m2")
        || low.contains("nemotron-ultra")
        || low.contains("nemotron-super")
        || low.contains("glm-4.5")
        || low.contains("glm-4.6")
        || low.contains("glm-4.7")
        || low.contains("glm-z1")
        || low.contains("thinking")
        || low.contains("reasoner")
        || low.contains("-r1")
        || low.starts_with("r1-")
    {
        return true;
    }
    // Qwen3 family supports hybrid thinking by default unless explicitly `-instruct`
    if (low.starts_with("qwen3") || low.starts_with("qwen-3")) && !low.contains("instruct") {
        return true;
    }
    false
}

/// Baseline Ollama thinking-support heuristic used before live `POST /api/show` completes.
/// Known non-thinking families immediately resolve to `false`; known thinking families resolve to
/// `true`; custom/unrecognized model names default to `true` until `/api/show` confirms.
pub fn ollama_default_supports_thinking(model: &str) -> bool {
    let low = model
        .trim()
        .rsplit('/')
        .next()
        .unwrap_or(model)
        .to_ascii_lowercase();
    if low.is_empty() || is_known_thinking_model(&low) {
        return true;
    }
    let family = low.split(':').next().unwrap_or(&low);
    const NON_THINKING_PREFIXES: &[&str] = &[
        "llama2",
        "llama3",
        "llama-2",
        "llama-3",
        "llama4",
        "llama-4",
        "mistral",
        "mixtral",
        "ministral",
        "devstral",
        "pixtral",
        "gemma2",
        "gemma3",
        "gemma-2",
        "gemma-3",
        "qwen2",
        "qwen-2",
        "phi3",
        "phi-3",
        "codellama",
        "starcoder",
        "nomic-embed",
        "mxbai-embed",
        "bge-",
        "llava",
        "moondream",
        "smollm",
        "granite3",
        "command-r",
        "dolphin",
        "yi",
        "zephyr",
        "orca",
        "vicuna",
        "tinyllama",
        "stablelm",
        "solar",
        "aya",
        "falcon",
        "nous-hermes",
        "openhermes",
        "neural-chat",
        "starling",
        "internlm",
    ];
    if family == "gemma"
        || family == "qwen"
        || family == "phi"
        || family == "phi4"
        || family == "phi-4"
        || family == "qwen3-instruct"
        || (family.starts_with("qwen3") && low.contains("instruct"))
        || NON_THINKING_PREFIXES
            .iter()
            .any(|p| family.starts_with(p))
    {
        return false;
    }
    true
}

/// Identifies OpenAI reasoning model families (`o1`, `o3`, `o4`, `gpt-5`) that use `developer`
/// system messages, `reasoning_effort`, and reject `temperature` / legacy `max_tokens`.
pub fn is_openai_reasoning_model(model: &str) -> bool {
    let clean = model
        .trim()
        .rsplit('/')
        .next()
        .unwrap_or(model)
        .to_ascii_lowercase();
    clean == "o1"
        || clean.starts_with("o1-")
        || clean == "o3"
        || clean.starts_with("o3-")
        || clean == "o4"
        || clean.starts_with("o4-")
        || clean == "gpt-5"
        || clean.starts_with("gpt-5-")
        || clean.starts_with("gpt-5.")
}

/// Identifies Anthropic Claude models that support extended `thinking` blocks (Claude 3.7+ / 4.x).
pub fn anthropic_supports_thinking(model: &str) -> bool {
    let low = model.trim().to_ascii_lowercase();
    if low.is_empty() {
        return false;
    }
    low.contains("claude-3-7")
        || low.contains("claude-3.7")
        || low.contains("claude-sonnet-4")
        || low.contains("claude-opus-4")
        || low.contains("claude-haiku-4")
        || low.contains("claude-4")
}

/// Model-family-specific thinking schema for Google's Generative Language API.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeminiThinkingMode {
    /// Gemini 2.0 / 1.5 / Gemma reject `thinkingConfig` with HTTP 400.
    Unsupported,
    /// Gemini 2.5 family uses `thinkingConfig: { includeThoughts, thinkingBudget }`.
    Budget25,
    /// Gemini 3.x family uses `thinkingConfig: { includeThoughts, thinkingLevel }`.
    Level3,
}

pub fn gemini_thinking_mode(model: &str) -> GeminiThinkingMode {
    let low = model
        .trim()
        .strip_prefix("models/")
        .unwrap_or(model.trim())
        .to_ascii_lowercase();
    if low.starts_with("gemini-3") || low.starts_with("gemini-4") {
        GeminiThinkingMode::Level3
    } else if low.starts_with("gemini-2.5")
        || matches!(
            low.as_str(),
            "gemini-flash-latest" | "gemini-flash-lite-latest" | "gemini-pro-latest"
        )
    {
        GeminiThinkingMode::Budget25
    } else {
        GeminiThinkingMode::Unsupported
    }
}

/// Coalesces non-system chat turns into a strictly alternating sequence (`user` / `assistant_role`)
/// preserving multimodal image attachments on user turns, as required by Anthropic `/v1/messages`
/// and Google Gemini `:streamGenerateContent`.
fn coalesce_strict_alternating_multimodal_turns(
    messages: &[ChatMessage],
    assistant_role: &'static str,
) -> (Vec<String>, Vec<(String, String, Vec<String>)>) {
    let mut system_parts: Vec<String> = Vec::new();
    let mut turns: Vec<(String, String, Vec<String>)> = Vec::new();

    for m in messages {
        let content = m.content.trim();
        if content.is_empty() && m.images.is_empty() {
            continue;
        }
        if m.role == "system" {
            if !content.is_empty() {
                system_parts.push(content.to_string());
            }
            continue;
        }
        let role = if m.role == "assistant" || m.role == "model" {
            assistant_role.to_string()
        } else {
            "user".to_string()
        };
        if let Some((last_role, last_text, last_imgs)) = turns.last_mut()
            && *last_role == role
        {
            if !content.is_empty() {
                if !last_text.is_empty() {
                    last_text.push_str("\n\n");
                }
                last_text.push_str(content);
            }
            if !m.images.is_empty() {
                last_imgs.extend(m.images.iter().cloned());
            }
            continue;
        }
        turns.push((role, content.to_string(), m.images.clone()));
    }

    if turns.first().map(|(r, _, _)| r.as_str()) != Some("user") {
        turns.insert(0, ("user".to_string(), "Continue.".to_string(), Vec::new()));
    }

    (system_parts, turns)
}

/// Coalesces non-system chat turns into a strictly alternating sequence (`user` / `assistant_role`)
/// that always starts with `user`, as strictly required by Anthropic `/v1/messages` and
/// Google Gemini `:streamGenerateContent`.
pub fn coalesce_strict_alternating_turns(
    messages: &[ChatMessage],
    assistant_role: &'static str,
) -> (Vec<String>, Vec<(String, String)>) {
    let (sys, multi) = coalesce_strict_alternating_multimodal_turns(messages, assistant_role);
    let plain = multi.into_iter().map(|(r, t, _)| (r, t)).collect();
    (sys, plain)
}

// ---------------------------------------------------------------------------
// Dedicated Per-Provider Wire Payload Builders (Pure & Unit-Tested)
// ---------------------------------------------------------------------------

/// Dedicated OpenAI / OpenAI-Compatible (`/v1/chat/completions`) adapter.
pub struct OpenAiAdapter;

impl OpenAiAdapter {
    pub fn build_chat_payload(
        base_url: &str,
        model: &str,
        messages: &[ChatMessage],
        think: Option<bool>,
        options: &ChatOptions,
    ) -> Value {
        let base_low = base_url.to_ascii_lowercase();
        let is_official_oai = base_low.contains("api.openai.com");
        let is_reasoning = is_openai_reasoning_model(model);
        let use_developer_role = is_official_oai && is_reasoning;

        let mut wire_msgs: Vec<Value> = Vec::with_capacity(messages.len());
        let mut leading_sys: Vec<String> = Vec::new();
        let mut saw_non_system = false;

        for m in messages {
            if m.content.trim().is_empty() && m.images.is_empty() {
                continue;
            }
            if !saw_non_system && m.role == "system" && m.images.is_empty() {
                leading_sys.push(m.content.trim().to_string());
                continue;
            }
            if !saw_non_system {
                saw_non_system = true;
                if !leading_sys.is_empty() {
                    let sys_role = if use_developer_role { "developer" } else { "system" };
                    wire_msgs.push(json!({
                        "role": sys_role,
                        "content": leading_sys.join("\n\n---\n\n"),
                    }));
                }
            }
            let role = if m.role == "system" && use_developer_role {
                "developer"
            } else {
                m.role.as_str()
            };
            let encoded: Vec<EncodedVisionImage> = m
                .images
                .iter()
                .filter_map(|p| encode_vision_image(Path::new(p), VISION_MAX_EDGE_PX).ok())
                .collect();
            if encoded.is_empty() {
                wire_msgs.push(json!({
                    "role": role,
                    "content": m.content,
                }));
            } else {
                let mut parts: Vec<Value> = Vec::with_capacity(encoded.len() + 1);
                let text = if m.content.trim().is_empty() {
                    "Describe this image."
                } else {
                    m.content.as_str()
                };
                parts.push(json!({ "type": "text", "text": text }));
                for img in encoded {
                    parts.push(json!({
                        "type": "image_url",
                        "image_url": {
                            "url": format!("data:{};base64,{}", img.mime_type, img.base64_data)
                        }
                    }));
                }
                wire_msgs.push(json!({
                    "role": role,
                    "content": parts,
                }));
            }
        }
        if !saw_non_system && !leading_sys.is_empty() {
            let sys_role = if use_developer_role { "developer" } else { "system" };
            wire_msgs.push(json!({
                "role": sys_role,
                "content": leading_sys.join("\n\n---\n\n"),
            }));
        }

        let mut payload = Map::new();
        payload.insert("model".into(), json!(model));
        payload.insert("messages".into(), Value::Array(wire_msgs));
        payload.insert("stream".into(), json!(true));

        // OpenAI / OpenRouter / Groq / DeepSeek require `stream_options.include_usage` to report
        // live prompt & completion token counts on SSE streams.
        if is_official_oai
            || base_low.contains("openrouter.ai")
            || base_low.contains("groq.com")
            || base_low.contains("deepseek.com")
        {
            payload.insert("stream_options".into(), json!({ "include_usage": true }));
        }

        let effort = options
            .reasoning_effort
            .unwrap_or(crate::ReasoningEffort::Auto);
        if is_official_oai && is_reasoning {
            if think == Some(true) {
                let eff_str = match effort {
                    crate::ReasoningEffort::Low => "low",
                    crate::ReasoningEffort::Auto | crate::ReasoningEffort::Medium => "medium",
                    crate::ReasoningEffort::High | crate::ReasoningEffort::Max => "high",
                };
                payload.insert("reasoning_effort".into(), json!(eff_str));
            }
            // Do NOT send `temperature` on official OpenAI reasoning models (returns HTTP 400).
        } else {
            if let Some(temp) = options.temperature {
                payload.insert("temperature".into(), json!(temp.clamp(0.0, 2.0)));
            }
            // OpenAI-compatible servers (llama-server, OpenRouter, LM Studio, vLLM) accept
            // `reasoning_effort` when an explicit non-Auto effort is chosen with Thinking ON.
            if think == Some(true) && effort != crate::ReasoningEffort::Auto {
                let eff_str = match effort {
                    crate::ReasoningEffort::Auto => "medium",
                    crate::ReasoningEffort::Low => "low",
                    crate::ReasoningEffort::Medium => "medium",
                    crate::ReasoningEffort::High => "high",
                    crate::ReasoningEffort::Max => "xhigh",
                };
                payload.insert("reasoning_effort".into(), json!(eff_str));
            }
        }

        if let Some(ref schema) = options.structured_schema {
            let schema_name = options
                .structured_schema_name
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or("jinrai_output");
            payload.insert(
                "response_format".into(),
                json!({
                    "type": "json_schema",
                    "json_schema": {
                        "name": schema_name,
                        "strict": true,
                        "schema": schema,
                    }
                }),
            );
        }

        Value::Object(payload)
    }
}

/// Dedicated Anthropic (`/v1/messages`) adapter.
pub struct AnthropicAdapter;

impl AnthropicAdapter {
    pub fn build_messages_payload(
        model: &str,
        messages: &[ChatMessage],
        think: Option<bool>,
        options: &ChatOptions,
    ) -> Value {
        let (sys_parts, turns) = coalesce_strict_alternating_multimodal_turns(messages, "assistant");
        let can_think = anthropic_supports_thinking(model);
        let enable_thinking = think == Some(true) && can_think;

        let wire_msgs: Vec<Value> = turns
            .into_iter()
            .map(|(role, content, images)| {
                let encoded: Vec<EncodedVisionImage> = images
                    .iter()
                    .filter_map(|p| encode_vision_image(Path::new(p), VISION_MAX_EDGE_PX).ok())
                    .collect();
                if encoded.is_empty() {
                    json!({ "role": role, "content": content })
                } else {
                    let mut blocks: Vec<Value> = Vec::with_capacity(encoded.len() + 1);
                    for img in encoded {
                        blocks.push(json!({
                            "type": "image",
                            "source": {
                                "type": "base64",
                                "media_type": img.mime_type,
                                "data": img.base64_data,
                            }
                        }));
                    }
                    let text = if content.trim().is_empty() {
                        "Describe this image.".to_string()
                    } else {
                        content
                    };
                    blocks.push(json!({ "type": "text", "text": text }));
                    json!({ "role": role, "content": blocks })
                }
            })
            .collect();

        let effort = options
            .reasoning_effort
            .unwrap_or(crate::ReasoningEffort::Auto);
        let (budget_tokens, max_tokens): (u32, u32) = if enable_thinking {
            match effort {
                crate::ReasoningEffort::Low => (1024, 8192),
                crate::ReasoningEffort::Auto | crate::ReasoningEffort::Medium => (2048, 8192),
                crate::ReasoningEffort::High => (8192, 16384),
                crate::ReasoningEffort::Max => (16384, 24576),
            }
        } else {
            (0, 4096)
        };
        let mut payload = Map::new();
        payload.insert("model".into(), json!(model));
        payload.insert("max_tokens".into(), json!(max_tokens));
        payload.insert("messages".into(), Value::Array(wire_msgs));
        payload.insert("stream".into(), json!(true));

        if !sys_parts.is_empty() {
            // Phase 1.4C: Preserve Anthropic's 2-block static/volatile prompt-cache split!
            // The first block (stable skills/pins/bible) carries `cache_control: ephemeral`;
            // any trailing volatile per-turn blocks (active slices, live web search results)
            // remain uncached so cache hits succeed across turns.
            if sys_parts.len() == 1 {
                payload.insert(
                    "system".into(),
                    json!([
                        {
                            "type": "text",
                            "text": sys_parts[0],
                            "cache_control": { "type": "ephemeral" }
                        }
                    ]),
                );
            } else {
                let stable = &sys_parts[0];
                let volatile = sys_parts[1..].join("\n\n---\n\n");
                payload.insert(
                    "system".into(),
                    json!([
                        {
                            "type": "text",
                            "text": stable,
                            "cache_control": { "type": "ephemeral" }
                        },
                        {
                            "type": "text",
                            "text": volatile
                        }
                    ]),
                );
            }
        }

        if enable_thinking {
            // Anthropic requires `budget_tokens < max_tokens` and forbids custom `temperature`.
            payload.insert(
                "thinking".into(),
                json!({ "type": "enabled", "budget_tokens": budget_tokens }),
            );
        } else if let Some(temp) = options.temperature {
            payload.insert("temperature".into(), json!(temp.clamp(0.0, 1.0)));
        }

        Value::Object(payload)
    }
}

/// Dedicated Google Gemini (`/v1beta/models/{model}:streamGenerateContent?alt=sse`) adapter.
pub struct GeminiAdapter;

impl GeminiAdapter {
    pub fn build_generate_payload(
        model: &str,
        messages: &[ChatMessage],
        think: Option<bool>,
        options: &ChatOptions,
    ) -> Value {
        let model_clean = model
            .trim()
            .strip_prefix("models/")
            .unwrap_or(model.trim());
        let is_gemma = model_clean.to_ascii_lowercase().starts_with("gemma-");
        let (sys_parts, mut turns) = coalesce_strict_alternating_multimodal_turns(messages, "model");

        // Gemma models on Google's Generative Language API reject `systemInstruction` — fold cleanly
        // into the opening `user` turn instead.
        let mut top_level_system: Option<String> = None;
        if !sys_parts.is_empty() {
            let sys_joined = sys_parts.join("\n\n");
            if is_gemma {
                if let Some((_, first_user, _)) = turns.first_mut() {
                    if first_user.is_empty() {
                        *first_user = sys_joined;
                    } else {
                        *first_user = format!("{sys_joined}\n\n{first_user}");
                    }
                }
            } else {
                top_level_system = Some(sys_joined);
            }
        }

        let contents: Vec<Value> = turns
            .into_iter()
            .map(|(role, text, images)| {
                let encoded: Vec<EncodedVisionImage> = images
                    .iter()
                    .filter_map(|p| encode_vision_image(Path::new(p), VISION_MAX_EDGE_PX).ok())
                    .collect();
                let mut parts: Vec<Value> = Vec::with_capacity(encoded.len() + 1);
                for img in encoded {
                    parts.push(json!({
                        "inlineData": {
                            "mimeType": img.mime_type,
                            "data": img.base64_data,
                        }
                    }));
                }
                let final_text = if text.trim().is_empty() && !parts.is_empty() {
                    "Describe this image.".to_string()
                } else {
                    text
                };
                if !final_text.is_empty() {
                    parts.push(json!({ "text": final_text }));
                }
                json!({
                    "role": role,
                    "parts": parts
                })
            })
            .collect();

        let mut gen_cfg = Map::new();
        if let Some(temp) = options.temperature {
            gen_cfg.insert("temperature".into(), json!(temp.clamp(0.0, 2.0)));
        }
        if let Some(ref schema) = options.structured_schema
            && !is_gemma
        {
            gen_cfg.insert("responseMimeType".into(), json!("application/json"));
            gen_cfg.insert("responseSchema".into(), schema.clone());
        }

        let effort = options
            .reasoning_effort
            .unwrap_or(crate::ReasoningEffort::Auto);
        match gemini_thinking_mode(model_clean) {
            GeminiThinkingMode::Level3 => {
                if think == Some(true) {
                    let level = match effort {
                        crate::ReasoningEffort::Low => "LOW",
                        crate::ReasoningEffort::Auto | crate::ReasoningEffort::Medium => "MEDIUM",
                        crate::ReasoningEffort::High | crate::ReasoningEffort::Max => "HIGH",
                    };
                    gen_cfg.insert(
                        "thinkingConfig".into(),
                        json!({
                            "includeThoughts": true,
                            "thinkingLevel": level
                        }),
                    );
                } else if think == Some(false) {
                    let level = if model_clean.to_ascii_lowercase().contains("flash") {
                        "MINIMAL"
                    } else {
                        "LOW"
                    };
                    gen_cfg.insert(
                        "thinkingConfig".into(),
                        json!({ "thinkingLevel": level }),
                    );
                }
            }
            GeminiThinkingMode::Budget25 => {
                let low_name = model_clean.to_ascii_lowercase();
                if think == Some(true) {
                    let explicit_budget: Option<i32> = match effort {
                        crate::ReasoningEffort::Auto => {
                            if low_name.contains("flash-lite") {
                                Some(-1)
                            } else {
                                None
                            }
                        }
                        crate::ReasoningEffort::Low => Some(1024),
                        crate::ReasoningEffort::Medium => Some(4096),
                        crate::ReasoningEffort::High => Some(16384),
                        crate::ReasoningEffort::Max => Some(24576),
                    };
                    if let Some(budget) = explicit_budget {
                        gen_cfg.insert(
                            "thinkingConfig".into(),
                            json!({ "includeThoughts": true, "thinkingBudget": budget }),
                        );
                    } else {
                        gen_cfg.insert(
                            "thinkingConfig".into(),
                            json!({ "includeThoughts": true }),
                        );
                    }
                } else if think == Some(false) {
                    // Flash allows budget 0 (no hidden thinking); 2.5 Pro requires >= 128
                    // so setting 128 avoids Google's 30s+ unbounded dynamic hidden thinking.
                    let budget = if low_name.contains("flash") { 0 } else { 128 };
                    gen_cfg.insert(
                        "thinkingConfig".into(),
                        json!({ "thinkingBudget": budget }),
                    );
                }
            }
            GeminiThinkingMode::Unsupported => {
                // Explicitly omit `thinkingConfig` on Gemini 2.0 / 1.5 / Gemma (prevents HTTP 400).
            }
        }

        let mut payload = Map::new();
        payload.insert("contents".into(), Value::Array(contents));
        if let Some(sys_text) = top_level_system {
            payload.insert(
                "systemInstruction".into(),
                json!({ "parts": [{ "text": sys_text }] }),
            );
        }
        if !gen_cfg.is_empty() {
            payload.insert("generationConfig".into(), Value::Object(gen_cfg));
        }

        Value::Object(payload)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(role: &str, content: &str) -> ChatMessage {
        ChatMessage::text(role, content)
    }

    #[test]
    fn openai_adapter_separates_reasoning_vs_standard_schemas() {
        let msgs = vec![msg("system", "Be concise."), msg("user", "Explain Rust.")];
        let opts = ChatOptions {
            num_ctx: Some(16384),
            temperature: Some(0.7),
            repeat_penalty: Some(1.1),
            ..Default::default()
        };

        // Standard OpenAI chat model: system role, temperature, stream_options, NO Ollama options
        let std_payload = OpenAiAdapter::build_chat_payload(
            "https://api.openai.com/v1",
            "gpt-4.1",
            &msgs,
            Some(true),
            &opts,
        );
        assert_eq!(std_payload["messages"][0]["role"], "system");
        assert!(std_payload.get("temperature").is_some());
        assert_eq!(std_payload["stream_options"]["include_usage"], true);
        assert!(std_payload.get("reasoning_effort").is_none());
        assert!(std_payload.get("num_ctx").is_none());
        assert!(std_payload.get("repeat_penalty").is_none());

        // Reasoning model (o4-mini / gpt-5): developer role, reasoning_effort, NO temperature
        let o4_payload = OpenAiAdapter::build_chat_payload(
            "https://api.openai.com/v1",
            "o4-mini",
            &msgs,
            Some(true),
            &opts,
        );
        assert_eq!(o4_payload["messages"][0]["role"], "developer");
        assert_eq!(o4_payload["reasoning_effort"], "medium");
        assert!(o4_payload.get("temperature").is_none());
    }

    #[test]
    fn anthropic_adapter_coalesces_consecutive_roles_and_gates_thinking() {
        // Two consecutive user turns (e.g., after a prior error) must be merged into one turn
        let msgs = vec![
            msg("system", "Workspace context"),
            msg("user", "First attempt"),
            msg("user", "Retry please"),
            msg("assistant", "Sure"),
            msg("user", "Thanks"),
        ];
        let opts = ChatOptions {
            num_ctx: Some(8192),
            temperature: Some(0.4),
            repeat_penalty: Some(1.1),
            ..Default::default()
        };

        // Claude 4 with thinking ON: top-level cached system, thinking block, NO temperature
        let think_payload = AnthropicAdapter::build_messages_payload(
            "claude-sonnet-4-6",
            &msgs,
            Some(true),
            &opts,
        );
        assert_eq!(think_payload["system"][0]["cache_control"]["type"], "ephemeral");
        assert_eq!(think_payload["thinking"]["type"], "enabled");
        assert_eq!(think_payload["max_tokens"], 8192);
        assert!(think_payload.get("temperature").is_none());
        let wire = think_payload["messages"].as_array().unwrap();
        assert_eq!(wire.len(), 3);
        assert_eq!(wire[0]["role"], "user");
        assert!(wire[0]["content"].as_str().unwrap().contains("First attempt"));
        assert!(wire[0]["content"].as_str().unwrap().contains("Retry please"));
        assert_eq!(wire[1]["role"], "assistant");
        assert_eq!(wire[2]["role"], "user");

        // Claude 3.5 Haiku does NOT support thinking -> omits `thinking`, keeps `temperature`
        let haiku_payload = AnthropicAdapter::build_messages_payload(
            "claude-3-5-haiku-latest",
            &msgs,
            Some(true),
            &opts,
        );
        assert!(haiku_payload.get("thinking").is_none());
        assert!(haiku_payload.get("temperature").is_some());
    }

    #[test]
    fn gemini_adapter_handles_family_thinking_gemma_system_folding_and_role_alternation() {
        let msgs = vec![
            msg("system", "Act as an editor."),
            msg("user", "Line 1"),
            msg("user", "Line 2"),
            msg("assistant", "Looks good"),
            msg("user", "Polish it"),
        ];
        let opts = ChatOptions {
            num_ctx: Some(8192),
            temperature: Some(0.5),
            repeat_penalty: Some(1.1),
            ..Default::default()
        };

        // Gemini 2.5 Flash (thinking ON): systemInstruction + includeThoughts + strict user/model alternation
        let g25 = GeminiAdapter::build_generate_payload(
            "gemini-2.5-flash",
            &msgs,
            Some(true),
            &opts,
        );
        assert_eq!(g25["systemInstruction"]["parts"][0]["text"], "Act as an editor.");
        assert_eq!(g25["generationConfig"]["thinkingConfig"]["includeThoughts"], true);
        let contents = g25["contents"].as_array().unwrap();
        assert_eq!(contents.len(), 3);
        assert_eq!(contents[0]["role"], "user");
        assert_eq!(contents[1]["role"], "model");
        assert_eq!(contents[2]["role"], "user");

        // Gemini 3 Flash (thinking ON): uses thinkingLevel MEDIUM; thinking OFF: MINIMAL (fast!)
        let g3 = GeminiAdapter::build_generate_payload(
            "gemini-3-flash-preview",
            &msgs,
            Some(true),
            &opts,
        );
        assert_eq!(g3["generationConfig"]["thinkingConfig"]["thinkingLevel"], "MEDIUM");
        assert_eq!(g3["generationConfig"]["thinkingConfig"]["includeThoughts"], true);

        let g3_off = GeminiAdapter::build_generate_payload(
            "gemini-3-flash-preview",
            &msgs,
            Some(false),
            &opts,
        );
        assert_eq!(g3_off["generationConfig"]["thinkingConfig"]["thinkingLevel"], "MINIMAL");

        let g25_pro_off = GeminiAdapter::build_generate_payload(
            "gemini-2.5-pro",
            &msgs,
            Some(false),
            &opts,
        );
        assert_eq!(g25_pro_off["generationConfig"]["thinkingConfig"]["thinkingBudget"], 128);

        let g25_lite_on = GeminiAdapter::build_generate_payload(
            "gemini-2.5-flash-lite",
            &msgs,
            Some(true),
            &opts,
        );
        assert_eq!(g25_lite_on["generationConfig"]["thinkingConfig"]["includeThoughts"], true);
        assert_eq!(g25_lite_on["generationConfig"]["thinkingConfig"]["thinkingBudget"], -1);

        // Gemini 2.0 Flash: MUST omit thinkingConfig completely!
        let g20 = GeminiAdapter::build_generate_payload(
            "gemini-2.0-flash",
            &msgs,
            Some(true),
            &opts,
        );
        assert!(g20["generationConfig"].get("thinkingConfig").is_none());

        // Gemma 3: MUST omit systemInstruction & thinkingConfig, folding system into first user turn!
        let gemma = GeminiAdapter::build_generate_payload(
            "gemma-3-27b-it",
            &msgs,
            Some(true),
            &opts,
        );
        assert!(gemma.get("systemInstruction").is_none());
        assert!(gemma["generationConfig"].get("thinkingConfig").is_none());
        let first_txt = gemma["contents"][0]["parts"][0]["text"].as_str().unwrap();
        assert!(first_txt.contains("Act as an editor."));
        assert!(first_txt.contains("Line 1"));
    }

    #[test]
    fn provider_capabilities_gate_ollama_and_cloud_model_features_accurately() {
        let ollama = LlmProviderConfig::preset_ollama("http://localhost:11434");
        let caps_o = provider_capabilities(&ollama, "gemma4:latest", true);
        assert!(caps_o.supports_preload && caps_o.supports_num_ctx && caps_o.supports_repeat_penalty);

        let openai = LlmProviderConfig::preset_openai();
        assert!(!provider_capabilities(&openai, "o4-mini", true).supports_temperature);
        assert!(provider_capabilities(&openai, "o4-mini", true).supports_thinking);
        assert!(provider_capabilities(&openai, "gpt-4.1", true).supports_temperature);
        assert!(!provider_capabilities(&openai, "gpt-4.1", true).supports_thinking);

        let anthropic = LlmProviderConfig::preset_anthropic();
        assert!(!provider_capabilities(&anthropic, "claude-sonnet-4-6", true).supports_temperature);
        assert!(provider_capabilities(&anthropic, "claude-sonnet-4-6", false).supports_temperature);

        let gemini = LlmProviderConfig::preset_gemini();
        assert!(provider_capabilities(&gemini, "gemini-2.5-flash", true).supports_thinking);
        assert!(!provider_capabilities(&gemini, "gemini-2.0-flash", true).supports_thinking);

        // Ollama baseline heuristics + authoritative probe overrides
        assert!(provider_capabilities(&ollama, "gemma4:latest", true).supports_thinking);
        assert!(provider_capabilities(&ollama, "qwen3:32b", true).supports_thinking);
        assert!(provider_capabilities(&ollama, "deepseek-r1:14b", true).supports_thinking);
        assert!(!provider_capabilities(&ollama, "llama3.2:latest", true).supports_thinking);
        assert!(!provider_capabilities(&ollama, "mistral:7b", true).supports_thinking);
        assert!(!provider_capabilities(&ollama, "gemma3:12b", true).supports_thinking);
        assert!(!provider_capabilities(&ollama, "qwen2.5:14b", true).supports_thinking);
        assert!(!provider_capabilities(&ollama, "qwen3-instruct:latest", true).supports_thinking);
        assert!(
            !provider_capabilities_with_probe(&ollama, "custom-writer:latest", true, Some(false))
                .supports_thinking
        );
        assert!(
            provider_capabilities_with_probe(&ollama, "llama3.2-thinking-ft:latest", true, Some(true))
                .supports_thinking
        );

        // OpenAI-compatible local/open-weight reasoning families
        let local_oai = LlmProviderConfig::preset_llama_server();
        assert!(provider_capabilities(&local_oai, "qwen3-30b-a3b", true).supports_thinking);
        assert!(provider_capabilities(&local_oai, "gemma-4-26b", true).supports_thinking);
        assert!(provider_capabilities(&local_oai, "gpt-oss-20b", true).supports_thinking);
        assert!(!provider_capabilities(&local_oai, "llama-3.2-8b-instruct", true).supports_thinking);

        // Ollama /api/show and llama-server /props metadata parsers
        assert_eq!(
            crate::ollama::parse_ollama_show_thinking(&json!({
                "capabilities": ["completion", "vision", "tools", "thinking"]
            })),
            Some(true)
        );
        assert_eq!(
            crate::ollama::parse_ollama_show_thinking(&json!({
                "capabilities": ["completion", "tools"]
            })),
            Some(false)
        );
        assert_eq!(
            crate::ollama::parse_ollama_show_thinking(&json!({
                "template": "{{ if .Thinking }}<think>{{ .Thinking }}</think>{{ end }}"
            })),
            Some(true)
        );
        assert_eq!(
            crate::ollama::parse_ollama_show_thinking(&json!({
                "template": "{{ .System }}\n{{ .Prompt }}"
            })),
            Some(false)
        );
        assert_eq!(
            crate::providers::parse_llama_server_props_thinking(&json!({
                "chat_template": "{% if enable_thinking %}<think>{% endif %}"
            })),
            Some(true)
        );
        assert_eq!(
            crate::providers::parse_llama_server_props_thinking(&json!({
                "chat_template": "{% for m in messages %}{{ m.content }}{% endfor %}"
            })),
            Some(false)
        );
    }

    #[test]
    fn vision_encoding_history_pruning_probes_and_all_four_protocol_payloads() {
        // 1. Ollama /api/show vision capability detection
        assert_eq!(
            crate::ollama::parse_ollama_show_vision(&json!({
                "capabilities": ["completion", "vision", "tools", "thinking"]
            })),
            Some(true)
        );
        assert_eq!(
            crate::ollama::parse_ollama_show_vision(&json!({
                "capabilities": ["completion", "tools", "thinking"]
            })),
            Some(false)
        );
        assert_eq!(
            crate::ollama::parse_ollama_show_vision(&json!({
                "projector_info": { "clip.vision.block_count": 24 }
            })),
            Some(true)
        );

        // 2. ProviderCapabilities supports_vision respects probe override over heuristic
        let ollama = LlmProviderConfig::preset_ollama("http://localhost:11434");
        assert!(provider_capabilities(&ollama, "qwen3.5-9b-custom:Q8_0", true).supports_vision);
        assert!(!provider_capabilities(&ollama, "llama3.2:latest", false).supports_vision);
        assert!(
            !provider_capabilities_with_probes(
                &ollama,
                "qwen3.5-9B-textonly:Q8_0",
                true,
                Some(true),
                Some(false),
            )
            .supports_vision
        );

        // 3. Oversized image auto-downscales cleanly to <= 1536px and encodes valid base64
        let tmp = tempfile::tempdir().unwrap();
        let big_path = tmp.path().join("big_render.png");
        let img = image::RgbImage::from_fn(2400, 1200, |x, y| {
            image::Rgb([(x % 256) as u8, (y % 256) as u8, 128])
        });
        img.save(&big_path).unwrap();
        let enc = encode_vision_image(&big_path, VISION_MAX_EDGE_PX).unwrap();
        assert_eq!(enc.mime_type, "image/jpeg");
        assert!(!enc.base64_data.is_empty());

        let small_path = tmp.path().join("tiny.png");
        let tiny = image::RgbaImage::from_pixel(16, 16, image::Rgba([255, 0, 0, 255]));
        tiny.save(&small_path).unwrap();
        let enc_small = encode_vision_image(&small_path, VISION_MAX_EDGE_PX).unwrap();
        assert_eq!(enc_small.mime_type, "image/png");
        assert!(!enc_small.base64_data.is_empty());

        let p_str = small_path.to_string_lossy().to_string();

        // 4. History image pruning keeps only the latest 2 vision turns
        let mut hist = vec![
            ChatMessage::with_images("user", "First image", vec![p_str.clone()]),
            ChatMessage::text("assistant", "Reply 1"),
            ChatMessage::with_images("user", "Second image", vec![p_str.clone()]),
            ChatMessage::text("assistant", "Reply 2"),
            ChatMessage::with_images("user", "Third image", vec![p_str.clone()]),
        ];
        prune_history_message_images(&mut hist, VISION_HISTORY_IMAGE_TURNS);
        assert!(hist[0].images.is_empty(), "oldest 3rd vision turn must be pruned");
        assert_eq!(hist[2].images.len(), 1);
        assert_eq!(hist[4].images.len(), 1);

        // 5. All 4 protocol wire serializers emit exact multimodal schemas
        let multi = vec![
            ChatMessage::text("system", "Be helpful."),
            ChatMessage::with_images("user", "What color is this?", vec![p_str.clone()]),
        ];
        let opts = ChatOptions::default();

        // 5a. Ollama wire messages
        let ollama_wire = crate::ollama::build_ollama_wire_messages(&multi, VISION_MAX_EDGE_PX);
        assert!(ollama_wire[0].images.is_empty());
        assert_eq!(ollama_wire[1].images.len(), 1);
        assert_eq!(ollama_wire[1].images[0], enc_small.base64_data);

        // 5b. OpenAI-Compatible
        let oai = OpenAiAdapter::build_chat_payload(
            "https://api.openai.com/v1",
            "gpt-4.1",
            &multi,
            None,
            &opts,
        );
        let oai_parts = oai["messages"][1]["content"].as_array().unwrap();
        assert_eq!(oai_parts[0]["type"], "text");
        assert_eq!(oai_parts[1]["type"], "image_url");
        assert!(
            oai_parts[1]["image_url"]["url"]
                .as_str()
                .unwrap()
                .starts_with("data:image/png;base64,")
        );

        // 5c. Anthropic
        let ant = AnthropicAdapter::build_messages_payload(
            "claude-sonnet-4-6",
            &multi,
            Some(false),
            &opts,
        );
        let ant_blocks = ant["messages"][0]["content"].as_array().unwrap();
        assert_eq!(ant_blocks[0]["type"], "image");
        assert_eq!(ant_blocks[0]["source"]["type"], "base64");
        assert_eq!(ant_blocks[0]["source"]["media_type"], "image/png");
        assert_eq!(ant_blocks[1]["type"], "text");

        // 5d. Google Gemini
        let gem = GeminiAdapter::build_generate_payload(
            "gemini-2.5-flash",
            &multi,
            Some(false),
            &opts,
        );
        let gem_parts = gem["contents"][0]["parts"].as_array().unwrap();
        assert_eq!(gem_parts[0]["inlineData"]["mimeType"], "image/png");
        assert_eq!(gem_parts[0]["inlineData"]["data"], enc_small.base64_data);
        assert_eq!(gem_parts[1]["text"], "What color is this?");

        // 6. SQLite turn image persistence + duplication preservation
        let db = crate::JinraiStore::open(&tmp.path().join("vision.db")).unwrap();
        let sess = db
            .create_session("Vision Test", "http://localhost:11434", "qwen3.5-9b-custom:Q8_0")
            .unwrap();
        let saved = db
            .append_turn_with_kind_and_images(
                &sess.id,
                "user",
                "Inspect this",
                "",
                "",
                crate::TurnKind::Chat,
                std::slice::from_ref(&p_str),
            )
            .unwrap();
        assert_eq!(saved.images, vec![p_str.clone()]);
        let reloaded = db.list_turns(&sess.id).unwrap();
        assert_eq!(reloaded[0].images, vec![p_str.clone()]);
        let forked = db.fork_session_at_turn(&sess.id, &saved.id).unwrap();
        let forked_turns = db.list_turns(&forked.id).unwrap();
        assert_eq!(forked_turns[0].images, vec![p_str]);
    }

    #[test]
    fn phase_1_4c_coalesced_system_prompts_anthropic_cache_split_and_structured_outputs() {
        let schema = crate::router::table_patch_json_schema();
        let opts = ChatOptions {
            temperature: Some(0.0),
            structured_schema: Some(schema.clone()),
            structured_schema_name: Some("jinrai_table_patch".into()),
            ..Default::default()
        };
        let msgs = vec![
            msg("system", "Stable Skills & Pins"),
            msg("system", "Volatile Live Web Snippets"),
            msg("user", "Fix row 2"),
        ];

        // 1. Ollama coalesces leading system messages into ONE single system message
        let ollama_wire = crate::ollama::build_ollama_wire_messages(&msgs, VISION_MAX_EDGE_PX);
        assert_eq!(ollama_wire.len(), 2);
        assert_eq!(ollama_wire[0].role, "system");
        assert!(ollama_wire[0].content.contains("Stable Skills & Pins"));
        assert!(ollama_wire[0].content.contains("Volatile Live Web Snippets"));

        // 2. OpenAI coalesces leading system messages AND emits strict `response_format`
        let oai = OpenAiAdapter::build_chat_payload(
            "https://api.openai.com/v1",
            "gpt-4.1",
            &msgs,
            Some(false),
            &opts,
        );
        let oai_msgs = oai["messages"].as_array().unwrap();
        assert_eq!(oai_msgs.len(), 2);
        assert_eq!(oai_msgs[0]["role"], "system");
        assert_eq!(oai["response_format"]["type"], "json_schema");
        assert_eq!(oai["response_format"]["json_schema"]["name"], "jinrai_table_patch");
        assert_eq!(oai["response_format"]["json_schema"]["strict"], true);
        assert_eq!(oai["response_format"]["json_schema"]["schema"], schema);

        // 3. Anthropic keeps 2 blocks: block 0 (stable) gets `cache_control: ephemeral`,
        //    block 1 (volatile) stays uncached!
        let ant = AnthropicAdapter::build_messages_payload(
            "claude-sonnet-4-6",
            &msgs,
            Some(false),
            &opts,
        );
        let sys_blocks = ant["system"].as_array().unwrap();
        assert_eq!(sys_blocks.len(), 2);
        assert_eq!(sys_blocks[0]["text"], "Stable Skills & Pins");
        assert_eq!(sys_blocks[0]["cache_control"]["type"], "ephemeral");
        assert_eq!(sys_blocks[1]["text"], "Volatile Live Web Snippets");
        assert!(sys_blocks[1].get("cache_control").is_none());

        // 4. Google Gemini emits `responseMimeType` + `responseSchema` in `generationConfig`
        let gem = GeminiAdapter::build_generate_payload(
            "gemini-2.5-flash",
            &msgs,
            Some(false),
            &opts,
        );
        assert_eq!(gem["generationConfig"]["responseMimeType"], "application/json");
        assert_eq!(gem["generationConfig"]["responseSchema"], schema);
    }

    #[test]
    fn reasoning_effort_maps_across_openai_anthropic_and_gemini() {
        let msgs = vec![msg("user", "Solve 2+2")];
        let low = ChatOptions {
            reasoning_effort: Some(crate::ReasoningEffort::Low),
            ..Default::default()
        };
        let high = ChatOptions {
            reasoning_effort: Some(crate::ReasoningEffort::High),
            ..Default::default()
        };
        let max = ChatOptions {
            reasoning_effort: Some(crate::ReasoningEffort::Max),
            ..Default::default()
        };

        // OpenAI official reasoning model
        let oai_low = OpenAiAdapter::build_chat_payload(
            "https://api.openai.com/v1",
            "o3-mini",
            &msgs,
            Some(true),
            &low,
        );
        assert_eq!(oai_low["reasoning_effort"], "low");
        let oai_max = OpenAiAdapter::build_chat_payload(
            "https://api.openai.com/v1",
            "o3-mini",
            &msgs,
            Some(true),
            &max,
        );
        assert_eq!(oai_max["reasoning_effort"], "high");

        // OpenAI-compatible (llama-server / OpenRouter) forwards explicit effort including xhigh
        let compat_max = OpenAiAdapter::build_chat_payload(
            "http://127.0.0.1:8080/v1",
            "muse-glimmer-1.5-30b",
            &msgs,
            Some(true),
            &max,
        );
        assert_eq!(compat_max["reasoning_effort"], "xhigh");

        // Anthropic scales budget_tokens and max_tokens safely
        let ant_low = AnthropicAdapter::build_messages_payload(
            "claude-sonnet-4-6",
            &msgs,
            Some(true),
            &low,
        );
        assert_eq!(ant_low["thinking"]["budget_tokens"], 1024);
        let ant_high = AnthropicAdapter::build_messages_payload(
            "claude-sonnet-4-6",
            &msgs,
            Some(true),
            &high,
        );
        assert_eq!(ant_high["thinking"]["budget_tokens"], 8192);
        assert_eq!(ant_high["max_tokens"], 16384);

        // Gemini 3 (thinkingLevel) & Gemini 2.5 (thinkingBudget)
        let g3_low =
            GeminiAdapter::build_generate_payload("gemini-3-flash-preview", &msgs, Some(true), &low);
        assert_eq!(g3_low["generationConfig"]["thinkingConfig"]["thinkingLevel"], "LOW");
        let g3_high =
            GeminiAdapter::build_generate_payload("gemini-3-flash-preview", &msgs, Some(true), &high);
        assert_eq!(g3_high["generationConfig"]["thinkingConfig"]["thinkingLevel"], "HIGH");

        let g25_low =
            GeminiAdapter::build_generate_payload("gemini-2.5-pro", &msgs, Some(true), &low);
        assert_eq!(g25_low["generationConfig"]["thinkingConfig"]["thinkingBudget"], 1024);
        let g25_max =
            GeminiAdapter::build_generate_payload("gemini-2.5-pro", &msgs, Some(true), &max);
        assert_eq!(g25_max["generationConfig"]["thinkingConfig"]["thinkingBudget"], 24576);
    }
}
