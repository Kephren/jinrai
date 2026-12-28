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
    /// Whether the provider supports Anthropic-style explicit prompt caching on system blocks.
    pub supports_prompt_cache: bool,
}

/// Computes exact capabilities for a `(provider, model)` pair using protocol + model family rules.
pub fn provider_capabilities(
    provider: &LlmProviderConfig,
    model: &str,
    thinking_enabled: bool,
) -> ProviderCapabilities {
    provider_capabilities_with_probe(provider, model, thinking_enabled, None)
}

/// Computes exact capabilities for a `(provider, model)` pair, preferring an authoritative
/// runtime/catalog `probed_thinking` result (e.g. Ollama `/api/show`, OpenRouter
/// `supported_parameters`, or llama-server `/props`) whenever available.
pub fn provider_capabilities_with_probe(
    provider: &LlmProviderConfig,
    model: &str,
    thinking_enabled: bool,
    probed_thinking: Option<bool>,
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
            ProviderCapabilities {
                supports_preload: false,
                supports_num_ctx: false,
                supports_repeat_penalty: false,
                supports_gpu_telemetry: false,
                // OpenAI o1/o3/o4/gpt-5 reject custom `temperature` with HTTP 400.
                supports_temperature: !(is_official_oai && reasoning),
                supports_thinking,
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
/// that always starts with `user`, as strictly required by Anthropic `/v1/messages` and
/// Google Gemini `:streamGenerateContent`.
pub fn coalesce_strict_alternating_turns(
    messages: &[ChatMessage],
    assistant_role: &'static str,
) -> (Vec<String>, Vec<(String, String)>) {
    let mut system_parts: Vec<String> = Vec::new();
    let mut turns: Vec<(String, String)> = Vec::new();

    for m in messages {
        let content = m.content.trim();
        if content.is_empty() {
            continue;
        }
        if m.role == "system" {
            system_parts.push(content.to_string());
            continue;
        }
        let role = if m.role == "assistant" || m.role == "model" {
            assistant_role.to_string()
        } else {
            "user".to_string()
        };
        if let Some((last_role, last_text)) = turns.last_mut()
            && *last_role == role
        {
            last_text.push_str("\n\n");
            last_text.push_str(content);
            continue;
        }
        turns.push((role, content.to_string()));
    }

    if turns.first().map(|(r, _)| r.as_str()) != Some("user") {
        turns.insert(0, ("user".to_string(), "Continue.".to_string()));
    }

    (system_parts, turns)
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

        let wire_msgs: Vec<Value> = messages
            .iter()
            .filter(|m| !m.content.trim().is_empty())
            .map(|m| {
                let role = if m.role == "system" && use_developer_role {
                    "developer"
                } else {
                    m.role.as_str()
                };
                json!({
                    "role": role,
                    "content": m.content,
                })
            })
            .collect();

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

        if is_official_oai && is_reasoning {
            if think == Some(true) {
                payload.insert("reasoning_effort".into(), json!("medium"));
            }
            // Do NOT send `temperature` on official OpenAI reasoning models (returns HTTP 400).
        } else if let Some(temp) = options.temperature {
            payload.insert("temperature".into(), json!(temp.clamp(0.0, 2.0)));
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
        let (sys_parts, turns) = coalesce_strict_alternating_turns(messages, "assistant");
        let can_think = anthropic_supports_thinking(model);
        let enable_thinking = think == Some(true) && can_think;

        let wire_msgs: Vec<Value> = turns
            .into_iter()
            .map(|(role, content)| json!({ "role": role, "content": content }))
            .collect();

        let max_tokens: u32 = if enable_thinking { 8192 } else { 4096 };
        let mut payload = Map::new();
        payload.insert("model".into(), json!(model));
        payload.insert("max_tokens".into(), json!(max_tokens));
        payload.insert("messages".into(), Value::Array(wire_msgs));
        payload.insert("stream".into(), json!(true));

        if !sys_parts.is_empty() {
            let sys_joined = sys_parts.join("\n\n");
            payload.insert(
                "system".into(),
                json!([
                    {
                        "type": "text",
                        "text": sys_joined,
                        "cache_control": { "type": "ephemeral" }
                    }
                ]),
            );
        }

        if enable_thinking {
            // Anthropic requires `budget_tokens < max_tokens` and forbids custom `temperature`.
            payload.insert(
                "thinking".into(),
                json!({ "type": "enabled", "budget_tokens": 2048 }),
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
        let (sys_parts, mut turns) = coalesce_strict_alternating_turns(messages, "model");

        // Gemma models on Google's Generative Language API reject `systemInstruction` — fold cleanly
        // into the opening `user` turn instead.
        let mut top_level_system: Option<String> = None;
        if !sys_parts.is_empty() {
            let sys_joined = sys_parts.join("\n\n");
            if is_gemma {
                if let Some((_, first_user)) = turns.first_mut() {
                    *first_user = format!("{sys_joined}\n\n{first_user}");
                }
            } else {
                top_level_system = Some(sys_joined);
            }
        }

        let contents: Vec<Value> = turns
            .into_iter()
            .map(|(role, text)| {
                json!({
                    "role": role,
                    "parts": [{ "text": text }]
                })
            })
            .collect();

        let mut gen_cfg = Map::new();
        if let Some(temp) = options.temperature {
            gen_cfg.insert("temperature".into(), json!(temp.clamp(0.0, 2.0)));
        }

        match gemini_thinking_mode(model_clean) {
            GeminiThinkingMode::Level3 => {
                if think == Some(true) {
                    gen_cfg.insert(
                        "thinkingConfig".into(),
                        json!({
                            "includeThoughts": true,
                            "thinkingLevel": "MEDIUM"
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
                    if low_name.contains("flash-lite") {
                        gen_cfg.insert(
                            "thinkingConfig".into(),
                            json!({ "includeThoughts": true, "thinkingBudget": -1 }),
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
        ChatMessage {
            role: role.to_string(),
            content: content.to_string(),
        }
    }

    #[test]
    fn openai_adapter_separates_reasoning_vs_standard_schemas() {
        let msgs = vec![msg("system", "Be concise."), msg("user", "Explain Rust.")];
        let opts = ChatOptions {
            num_ctx: Some(16384),
            temperature: Some(0.7),
            repeat_penalty: Some(1.1),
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
}
