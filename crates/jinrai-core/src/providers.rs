//! Phase 16: Global Online Mode (Local/LAN/Tailscale gate), Unified LLM/ComfyUI Provider Profiles,
//! `0600` `secrets.toml` credential storage, and multi-protocol streaming clients
//! (Ollama, OpenAI-Compatible, Anthropic, Google Gemini).

use anyhow::{Context, Result, anyhow};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

use crate::config::JinraiConfig;
use crate::ollama::{ChatMessage, ChatOptions, DEFAULT_OLLAMA_URL, OllamaClient, OllamaModelInfo, StreamDelta};

pub const DEFAULT_LOCAL_PROVIDER_ID: &str = "ollama-local";

/// Supported LLM provider protocols.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LlmProtocol {
    Ollama,
    OpenAiCompatible,
    Anthropic,
    Gemini,
}

impl LlmProtocol {
    pub const ALL: [Self; 4] = [
        Self::Ollama,
        Self::OpenAiCompatible,
        Self::Anthropic,
        Self::Gemini,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Ollama => "Ollama",
            Self::OpenAiCompatible => "OpenAI-Compatible",
            Self::Anthropic => "Anthropic",
            Self::Gemini => "Google Gemini",
        }
    }

    pub fn default_base_url(self) -> &'static str {
        match self {
            Self::Ollama => DEFAULT_OLLAMA_URL,
            Self::OpenAiCompatible => "https://api.openai.com/v1",
            Self::Anthropic => "https://api.anthropic.com",
            Self::Gemini => "https://generativelanguage.googleapis.com",
        }
    }

    pub fn default_env_vars(self) -> &'static [&'static str] {
        match self {
            Self::Ollama => &[],
            Self::OpenAiCompatible => &["OPENAI_API_KEY", "OPENROUTER_API_KEY"],
            Self::Anthropic => &["ANTHROPIC_API_KEY"],
            Self::Gemini => &["GEMINI_API_KEY", "GOOGLE_API_KEY"],
        }
    }

    pub fn requires_api_key_for_external(self) -> bool {
        !matches!(self, Self::Ollama)
    }

    pub fn parse_label(s: &str) -> Self {
        let low = s.trim().to_ascii_lowercase();
        if low.contains("anthropic") || low.contains("claude") {
            Self::Anthropic
        } else if low.contains("gemini") || low.contains("google") {
            Self::Gemini
        } else if low.contains("openai") || low.contains("openrouter") || low.contains("compat") {
            Self::OpenAiCompatible
        } else {
            Self::Ollama
        }
    }
}

/// Optional authentication mode for ComfyUI endpoints (LAN reverse-proxy or remote/cloud ComfyUI).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ComfyAuthMode {
    #[default]
    None,
    Bearer,
    Basic,
    Header,
}

impl ComfyAuthMode {
    pub const ALL: [Self; 4] = [Self::None, Self::Bearer, Self::Basic, Self::Header];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Bearer => "Bearer Token",
            Self::Basic => "Basic Auth",
            Self::Header => "Custom Header",
        }
    }

    pub fn parse_label(s: &str) -> Self {
        let low = s.trim().to_ascii_lowercase();
        if low.contains("bearer") {
            Self::Bearer
        } else if low.contains("basic") {
            Self::Basic
        } else if low.contains("header") {
            Self::Header
        } else {
            Self::None
        }
    }
}

/// Non-secret LLM provider profile stored in `config.toml`.
/// API keys are stored separately in `0600` `secrets.toml` (or resolved via `env:VAR`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct LlmProviderConfig {
    pub id: String,
    pub name: String,
    pub protocol: LlmProtocol,
    pub base_url: String,
    pub enabled: bool,
}

impl Default for LlmProviderConfig {
    fn default() -> Self {
        Self::preset_ollama(DEFAULT_OLLAMA_URL)
    }
}

impl LlmProviderConfig {
    pub fn is_local(&self) -> bool {
        is_local_or_lan_url(&self.base_url)
    }

    pub fn scope_badge(&self) -> &'static str {
        if self.is_local() {
            "Local/LAN"
        } else {
            "External"
        }
    }

    pub fn preset_ollama(url: &str) -> Self {
        Self {
            id: DEFAULT_LOCAL_PROVIDER_ID.to_string(),
            name: "Ollama (Local)".to_string(),
            protocol: LlmProtocol::Ollama,
            base_url: if url.trim().is_empty() {
                DEFAULT_OLLAMA_URL.to_string()
            } else {
                url.trim().to_string()
            },
            enabled: true,
        }
    }

    pub fn preset_openai() -> Self {
        Self {
            id: "openai".to_string(),
            name: "OpenAI".to_string(),
            protocol: LlmProtocol::OpenAiCompatible,
            base_url: "https://api.openai.com/v1".to_string(),
            enabled: true,
        }
    }

    pub fn preset_openrouter() -> Self {
        Self {
            id: "openrouter".to_string(),
            name: "OpenRouter".to_string(),
            protocol: LlmProtocol::OpenAiCompatible,
            base_url: "https://openrouter.ai/api/v1".to_string(),
            enabled: true,
        }
    }

    pub fn preset_anthropic() -> Self {
        Self {
            id: "anthropic".to_string(),
            name: "Anthropic".to_string(),
            protocol: LlmProtocol::Anthropic,
            base_url: "https://api.anthropic.com".to_string(),
            enabled: true,
        }
    }

    pub fn preset_gemini() -> Self {
        Self {
            id: "gemini".to_string(),
            name: "Google Gemini".to_string(),
            protocol: LlmProtocol::Gemini,
            base_url: "https://generativelanguage.googleapis.com".to_string(),
            enabled: true,
        }
    }

    pub fn preset_groq() -> Self {
        Self {
            id: "groq".to_string(),
            name: "Groq".to_string(),
            protocol: LlmProtocol::OpenAiCompatible,
            base_url: "https://api.groq.com/openai/v1".to_string(),
            enabled: true,
        }
    }

    pub fn preset_mistral() -> Self {
        Self {
            id: "mistral".to_string(),
            name: "Mistral".to_string(),
            protocol: LlmProtocol::OpenAiCompatible,
            base_url: "https://api.mistral.ai/v1".to_string(),
            enabled: true,
        }
    }

    pub fn preset_deepseek() -> Self {
        Self {
            id: "deepseek".to_string(),
            name: "DeepSeek".to_string(),
            protocol: LlmProtocol::OpenAiCompatible,
            base_url: "https://api.deepseek.com/v1".to_string(),
            enabled: true,
        }
    }

    pub fn preset_lmstudio() -> Self {
        Self {
            id: "lmstudio".to_string(),
            name: "LM Studio".to_string(),
            protocol: LlmProtocol::OpenAiCompatible,
            base_url: "http://127.0.0.1:1234/v1".to_string(),
            enabled: true,
        }
    }

    pub fn preset_vllm() -> Self {
        Self {
            id: "vllm".to_string(),
            name: "vLLM / llama.cpp".to_string(),
            protocol: LlmProtocol::OpenAiCompatible,
            base_url: "http://127.0.0.1:8000/v1".to_string(),
            enabled: true,
        }
    }

    pub fn preset_custom() -> Self {
        Self {
            id: "custom".to_string(),
            name: "Custom Provider".to_string(),
            protocol: LlmProtocol::OpenAiCompatible,
            base_url: "http://127.0.0.1:8080/v1".to_string(),
            enabled: true,
        }
    }

    /// Extensible searchable preset catalog for the Providers modal dropdown.
    pub fn preset_catalog(default_ollama_url: &str) -> Vec<(&'static str, Self)> {
        vec![
            ("Ollama (Local / LAN)", Self::preset_ollama(default_ollama_url)),
            ("OpenAI (api.openai.com)", Self::preset_openai()),
            ("OpenRouter (openrouter.ai)", Self::preset_openrouter()),
            ("Anthropic (Claude)", Self::preset_anthropic()),
            ("Google Gemini", Self::preset_gemini()),
            ("Groq (OpenAI-Compat)", Self::preset_groq()),
            ("Mistral (OpenAI-Compat)", Self::preset_mistral()),
            ("DeepSeek (OpenAI-Compat)", Self::preset_deepseek()),
            ("LM Studio (Local OpenAI-Compat)", Self::preset_lmstudio()),
            ("vLLM / llama.cpp (Local OpenAI-Compat)", Self::preset_vllm()),
            ("Custom Provider", Self::preset_custom()),
        ]
    }
}

/// Top-level providers & global online configuration stored under `[providers]` in `config.toml`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ProvidersConfig {
    /// App-wide Global Online toggle (inverse of Steam Offline Mode).
    /// Defaults to `false` (Local-Network Only); persisted across restarts once toggled.
    /// Completely independent from per-session `Search` (`/web`, `/pic`).
    pub global_online: bool,
    /// Active default LLM provider ID for new sessions.
    pub default_llm_id: String,
    /// Configured LLM providers (local Ollama/LAN servers + optional external cloud providers).
    pub llm: Vec<LlmProviderConfig>,
}

impl Default for ProvidersConfig {
    fn default() -> Self {
        Self {
            global_online: false,
            default_llm_id: DEFAULT_LOCAL_PROVIDER_ID.to_string(),
            llm: vec![LlmProviderConfig::preset_ollama(DEFAULT_OLLAMA_URL)],
        }
    }
}

impl ProvidersConfig {
    /// Ensures at least one provider exists and migrates legacy `ollama.default_url` cleanly.
    pub fn normalize(&mut self, legacy_ollama_url: &str) {
        if self.llm.is_empty() {
            self.llm
                .push(LlmProviderConfig::preset_ollama(legacy_ollama_url));
        }
        if self.default_llm_id.trim().is_empty()
            || !self.llm.iter().any(|p| p.id == self.default_llm_id)
        {
            self.default_llm_id = self
                .llm
                .iter()
                .find(|p| p.enabled && p.is_local())
                .or_else(|| self.llm.first())
                .map(|p| p.id.clone())
                .unwrap_or_else(|| DEFAULT_LOCAL_PROVIDER_ID.to_string());
        }
    }

    pub fn find_by_id(&self, id: &str) -> Option<&LlmProviderConfig> {
        self.llm.iter().find(|p| p.id == id)
    }

    pub fn find_by_id_mut(&mut self, id: &str) -> Option<&mut LlmProviderConfig> {
        self.llm.iter_mut().find(|p| p.id == id)
    }

    pub fn external_provider_names(&self) -> Vec<String> {
        self.llm
            .iter()
            .filter(|p| p.enabled && !p.is_local())
            .map(|p| format!("{} ({})", p.name, p.protocol.label()))
            .collect()
    }
}

/// Returns `true` if `raw_url` points to loopback, RFC1918 private LAN, link-local / mDNS (`*.local`),
/// IPv6 ULA (`fc00::/7`), or Tailscale / CGNAT (`100.64.0.0/10`).
/// Any external/public internet host returns `false` and requires Global `Online = ON`.
pub fn is_local_or_lan_url(raw_url: &str) -> bool {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        return true;
    }
    let with_scheme = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("http://{trimmed}")
    };
    let Ok(parsed) = reqwest::Url::parse(&with_scheme) else {
        return false;
    };
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let host_clean = host.trim_matches(['[', ']']).to_ascii_lowercase();
    if host_clean == "localhost"
        || host_clean.ends_with(".localhost")
        || host_clean.ends_with(".local")
        || host_clean.ends_with(".lan")
        || host_clean.ends_with(".home.arpa")
        || host_clean.ends_with(".ts.net")
        || !host_clean.contains('.') && !host_clean.contains(':')
    {
        return true;
    }
    if let Ok(ip) = host_clean.parse::<IpAddr>() {
        return is_local_or_lan_ip(ip);
    }
    false
}

fn is_local_or_lan_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_local_or_lan_ipv4(v4),
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_local_or_lan_ipv4(mapped);
            }
            v6.is_loopback()
                || is_ipv6_ula(v6)
                || is_ipv6_link_local(v6)
                || v6.is_unspecified()
        }
    }
}

fn is_local_or_lan_ipv4(v4: Ipv4Addr) -> bool {
    let [a, b, _, _] = v4.octets();
    v4.is_loopback()
        || v4.is_private()
        || v4.is_link_local()
        || v4.is_unspecified()
        // Tailscale / CGNAT shared address space: 100.64.0.0/10 (100.64.0.0 – 100.127.255.255)
        || (a == 100 && (64..=127).contains(&b))
}

fn is_ipv6_ula(v6: Ipv6Addr) -> bool {
    (v6.segments()[0] & 0xfe00) == 0xfc00
}

fn is_ipv6_link_local(v6: Ipv6Addr) -> bool {
    (v6.segments()[0] & 0xffc0) == 0xfe80
}

/// Hard network gate enforced before EVERY LLM and ComfyUI request.
/// When `global_online == false`, any non-local/non-LAN URL is immediately blocked.
pub fn enforce_global_online_gate(
    url: &str,
    global_online: bool,
    provider_label: &str,
) -> Result<()> {
    if !global_online && !is_local_or_lan_url(url) {
        return Err(anyhow!(
            "Global Online is OFF (Local-Only mode) — blocked external endpoint `{provider_label}` ({url}). Toggle Online ON in the top-left bar or switch to a Local/LAN provider."
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Separate `0600` `secrets.toml` credential storage (+ env:VAR & env fallback)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct SecretsStore {
    /// Map of LLM provider ID -> API key or `env:VAR_NAME`.
    pub llm: BTreeMap<String, String>,
    /// Optional ComfyUI token/password (or `env:VAR_NAME`).
    pub comfyui_token: String,
}

impl SecretsStore {
    pub fn default_path() -> Result<PathBuf> {
        Ok(JinraiConfig::default_config_dir()?.join("secrets.toml"))
    }

    pub fn load_or_default(path: &Path) -> Self {
        let Ok(raw) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        toml::from_str(&raw).unwrap_or_default()
    }

    /// Saves secrets atomically with owner-only `0600` permissions on Unix.
    pub fn save_to(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("failed to create secrets dir {}", parent.display()))?;
        }
        let body = toml::to_string_pretty(self).context("failed to serialize secrets.toml")?;
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, &body)
            .with_context(|| format!("failed to write temp secrets {}", tmp.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
        }
        std::fs::rename(&tmp, path)
            .with_context(|| format!("failed to install secrets {}", path.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }

    pub fn raw_llm_key(&self, provider_id: &str) -> String {
        self.llm.get(provider_id).cloned().unwrap_or_default()
    }

    pub fn set_llm_key(&mut self, provider_id: &str, key: &str) {
        let trimmed = key.trim();
        if trimmed.is_empty() {
            self.llm.remove(provider_id);
        } else {
            self.llm.insert(provider_id.to_string(), trimmed.to_string());
        }
    }

    /// Resolves the effective API key for a provider:
    /// 1. Explicit value in `secrets.toml` (expanding `env:VAR_NAME` if prefixed)
    /// 2. Standard environment-variable fallback matching the provider/protocol
    pub fn resolve_llm_api_key(&self, provider: &LlmProviderConfig) -> Option<String> {
        if let Some(raw) = self.llm.get(&provider.id) {
            if let Some(resolved) = resolve_secret_value(raw) {
                return Some(resolved);
            }
        }
        // Smart env-var fallback for well-known cloud providers
        let url_low = provider.base_url.to_ascii_lowercase();
        let env_candidates: &[&str] = if url_low.contains("openrouter.ai") {
            &["OPENROUTER_API_KEY", "OPENAI_API_KEY"]
        } else if url_low.contains("groq.com") {
            &["GROQ_API_KEY", "OPENAI_API_KEY"]
        } else if url_low.contains("deepseek.com") {
            &["DEEPSEEK_API_KEY", "OPENAI_API_KEY"]
        } else if url_low.contains("mistral.ai") {
            &["MISTRAL_API_KEY", "OPENAI_API_KEY"]
        } else {
            provider.protocol.default_env_vars()
        };
        for var in env_candidates {
            if let Ok(val) = std::env::var(var) {
                let t = val.trim();
                if !t.is_empty() {
                    return Some(t.to_string());
                }
            }
        }
        None
    }

    pub fn resolve_comfy_token(&self) -> Option<String> {
        resolve_secret_value(&self.comfyui_token)
    }
}

pub fn resolve_secret_value(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(var_name) = trimmed
        .strip_prefix("env:")
        .or_else(|| trimmed.strip_prefix('$'))
    {
        let name = var_name.trim().trim_matches(['{', '}']);
        if name.is_empty() {
            return None;
        }
        return std::env::var(name)
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty());
    }
    Some(trimmed.to_string())
}

// ---------------------------------------------------------------------------
// Unified Multi-Protocol LLM Client (Ollama / OpenAI-Compat / Anthropic / Gemini)
// ---------------------------------------------------------------------------

fn build_http_client(timeout_secs: u64) -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(timeout_secs))
        .user_agent("Jinr.ai/0.16")
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

fn normalized_openai_v1_base(raw: &str) -> String {
    let base = raw.trim().trim_end_matches('/');
    if base.ends_with("/v1") || base.contains("/v1/") {
        base.to_string()
    } else {
        format!("{base}/v1")
    }
}

/// Lists available models from any configured LLM provider, enforcing the Global Online gate.
pub async fn list_provider_models(
    provider: &LlmProviderConfig,
    api_key: Option<&str>,
    global_online: bool,
) -> Result<Vec<OllamaModelInfo>> {
    enforce_global_online_gate(&provider.base_url, global_online, &provider.name)?;

    match provider.protocol {
        LlmProtocol::Ollama => {
            let client = OllamaClient::new(provider.base_url.clone())?;
            client.list_models().await
        }
        LlmProtocol::OpenAiCompatible => {
            let base = normalized_openai_v1_base(&provider.base_url);
            let url = format!("{base}/models");
            let mut req = build_http_client(20).get(&url);
            if let Some(key) = api_key.filter(|k| !k.is_empty()) {
                req = req.bearer_auth(key);
            }
            let resp = req
                .send()
                .await
                .with_context(|| format!("failed to reach {}", provider.name))?;
            if !resp.status().is_success() {
                let st = resp.status();
                let body = resp.text().await.unwrap_or_default();
                return Err(anyhow!("{} returned HTTP {st}: {}", provider.name, body.trim()));
            }
            let val: serde_json::Value = resp.json().await?;
            let mut models: Vec<OllamaModelInfo> = val
                .get("data")
                .and_then(|d| d.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|m| m.get("id").and_then(|id| id.as_str()))
                        .map(|id| OllamaModelInfo {
                            name: id.to_string(),
                            size_bytes: 0,
                            parameter_size: None,
                            quantization_level: None,
                        })
                        .collect()
                })
                .unwrap_or_default();
            models.sort_by(|a, b| a.name.cmp(&b.name));
            Ok(models)
        }
        LlmProtocol::Anthropic => {
            let key = api_key
                .filter(|k| !k.is_empty())
                .ok_or_else(|| anyhow!("Anthropic requires an API key (configure in Providers or set ANTHROPIC_API_KEY)"))?;
            let base = provider.base_url.trim().trim_end_matches('/');
            let url = format!("{base}/v1/models");
            let resp = build_http_client(20)
                .get(&url)
                .header("x-api-key", key)
                .header("anthropic-version", "2023-06-01")
                .send()
                .await
                .with_context(|| format!("failed to reach {}", provider.name))?;
            if !resp.status().is_success() {
                let st = resp.status();
                let body = resp.text().await.unwrap_or_default();
                return Err(anyhow!("{} returned HTTP {st}: {}", provider.name, body.trim()));
            }
            let val: serde_json::Value = resp.json().await?;
            let mut models: Vec<OllamaModelInfo> = val
                .get("data")
                .and_then(|d| d.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|m| m.get("id").and_then(|id| id.as_str()))
                        .map(|id| OllamaModelInfo {
                            name: id.to_string(),
                            size_bytes: 0,
                            parameter_size: None,
                            quantization_level: None,
                        })
                        .collect()
                })
                .unwrap_or_default();
            if models.is_empty() {
                for fallback in [
                    "claude-sonnet-4-6",
                    "claude-opus-4-6",
                    "claude-haiku-4-5",
                ] {
                    models.push(OllamaModelInfo {
                        name: fallback.to_string(),
                        size_bytes: 0,
                        parameter_size: None,
                        quantization_level: None,
                    });
                }
            }
            Ok(models)
        }
        LlmProtocol::Gemini => {
            let key = api_key
                .filter(|k| !k.is_empty())
                .ok_or_else(|| anyhow!("Google Gemini requires an API key (configure in Providers or set GEMINI_API_KEY)"))?;
            let base = provider.base_url.trim().trim_end_matches('/');
            let url = format!("{base}/v1beta/models");
            let resp = build_http_client(20)
                .get(&url)
                .header("x-goog-api-key", key)
                .send()
                .await
                .with_context(|| format!("failed to reach {}", provider.name))?;
            if !resp.status().is_success() {
                let st = resp.status();
                let body = resp.text().await.unwrap_or_default();
                return Err(anyhow!("{} returned HTTP {st}: {}", provider.name, body.trim()));
            }
            let val: serde_json::Value = resp.json().await?;
            let mut models: Vec<OllamaModelInfo> = val
                .get("models")
                .and_then(|d| d.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter(|m| {
                            m.get("supportedGenerationMethods")
                                .and_then(|s| s.as_array())
                                .map(|methods| {
                                    methods
                                        .iter()
                                        .any(|x| x.as_str() == Some("generateContent"))
                                })
                                .unwrap_or(true)
                        })
                        .filter_map(|m| m.get("name").and_then(|n| n.as_str()))
                        .map(|name| OllamaModelInfo {
                            name: name.strip_prefix("models/").unwrap_or(name).to_string(),
                            size_bytes: 0,
                            parameter_size: None,
                            quantization_level: None,
                        })
                        .collect()
                })
                .unwrap_or_default();
            models.sort_by(|a, b| a.name.cmp(&b.name));
            Ok(models)
        }
    }
}

/// Streams a chat completion from ANY configured provider (`Ollama`, `OpenAiCompatible`,
/// `Anthropic`, `Gemini`), emitting unified `StreamDelta` events over `tx`.
#[allow(clippy::too_many_arguments)]
pub async fn stream_provider_chat(
    provider: &LlmProviderConfig,
    api_key: Option<&str>,
    global_online: bool,
    model: String,
    messages: Vec<ChatMessage>,
    think: Option<bool>,
    options: ChatOptions,
    cancel: Arc<AtomicBool>,
    tx: mpsc::UnboundedSender<StreamDelta>,
) {
    if let Err(err) = enforce_global_online_gate(&provider.base_url, global_online, &provider.name) {
        let _ = tx.send(StreamDelta::Error(err.to_string()));
        return;
    }

    match provider.protocol {
        LlmProtocol::Ollama => match OllamaClient::new(provider.base_url.clone()) {
            Ok(client) => {
                let opt_ref = (!options.is_empty()).then_some(&options);
                if let Err(err) = client
                    .chat_stream(&model, &messages, think, opt_ref, cancel, tx.clone())
                    .await
                {
                    let _ = tx.send(StreamDelta::Error(err.to_string()));
                }
            }
            Err(err) => {
                let _ = tx.send(StreamDelta::Error(err.to_string()));
            }
        },
        LlmProtocol::OpenAiCompatible => {
            stream_openai_compatible(provider, api_key, model, messages, options, cancel, tx).await;
        }
        LlmProtocol::Anthropic => {
            stream_anthropic(provider, api_key, model, messages, think, options, cancel, tx).await;
        }
        LlmProtocol::Gemini => {
            stream_gemini(provider, api_key, model, messages, think, options, cancel, tx).await;
        }
    }
}

/// Non-streaming convenience wrapper for `/summarize`, `/compact`, and Lexicon AI Fit across any provider.
pub async fn chat_once_provider(
    provider: &LlmProviderConfig,
    api_key: Option<&str>,
    global_online: bool,
    model: String,
    messages: Vec<ChatMessage>,
    think: Option<bool>,
    options: ChatOptions,
) -> Result<String> {
    enforce_global_online_gate(&provider.base_url, global_online, &provider.name)?;
    if provider.protocol == LlmProtocol::Ollama {
        let client = OllamaClient::new(provider.base_url.clone())?;
        let opt_ref = (!options.is_empty()).then_some(&options);
        return client.chat_once(&model, &messages, think, opt_ref).await;
    }
    let (tx, mut rx) = mpsc::unbounded_channel();
    let cancel = Arc::new(AtomicBool::new(false));
    stream_provider_chat(
        provider,
        api_key,
        global_online,
        model,
        messages,
        think,
        options,
        cancel,
        tx,
    )
    .await;
    let mut out = String::new();
    while let Some(ev) = rx.recv().await {
        match ev {
            StreamDelta::Content(c) => out.push_str(&c),
            StreamDelta::Error(e) => return Err(anyhow!(e)),
            StreamDelta::Cancelled => return Err(anyhow!("Cancelled")),
            StreamDelta::Done { .. } => break,
            StreamDelta::Thinking(_) => {}
        }
    }
    Ok(out)
}

async fn stream_openai_compatible(
    provider: &LlmProviderConfig,
    api_key: Option<&str>,
    model: String,
    messages: Vec<ChatMessage>,
    options: ChatOptions,
    cancel: Arc<AtomicBool>,
    tx: mpsc::UnboundedSender<StreamDelta>,
) {
    let base = normalized_openai_v1_base(&provider.base_url);
    let url = format!("{base}/chat/completions");
    let mut payload = serde_json::json!({
        "model": model,
        "messages": messages,
        "stream": true,
    });
    if let Some(temp) = options.temperature {
        payload["temperature"] = serde_json::json!(temp);
    }

    let mut req = build_http_client(300).post(&url).json(&payload);
    if let Some(key) = api_key.filter(|k| !k.is_empty()) {
        req = req.bearer_auth(key);
    }
    if base.contains("openrouter.ai") {
        req = req
            .header("HTTP-Referer", "https://jinr.ai")
            .header("X-Title", "Jinr.ai");
    }

    let t0 = Instant::now();
    let resp = match req.send().await {
        Ok(r) => r,
        Err(err) => {
            let _ = tx.send(StreamDelta::Error(format!(
                "Failed to connect to {}: {err}",
                provider.name
            )));
            return;
        }
    };
    if !resp.status().is_success() {
        let st = resp.status();
        let body = resp.text().await.unwrap_or_default();
        let _ = tx.send(StreamDelta::Error(format!(
            "{} HTTP {st}: {}",
            provider.name,
            body.trim()
        )));
        return;
    }

    let mut stream = resp.bytes_stream();
    let mut buf = String::new();
    let mut out_chars = 0usize;
    let mut prompt_tokens: Option<u64> = None;
    let mut eval_tokens: Option<u64> = None;

    while let Some(chunk_res) = stream.next().await {
        if cancel.load(Ordering::Relaxed) {
            let _ = tx.send(StreamDelta::Cancelled);
            return;
        }
        let Ok(bytes) = chunk_res else {
            let _ = tx.send(StreamDelta::Error("Stream interrupted".to_string()));
            return;
        };
        buf.push_str(&String::from_utf8_lossy(&bytes));
        while let Some(nl) = buf.find('\n') {
            let line = buf[..nl].trim().to_string();
            buf.drain(..=nl);
            if line.is_empty() || line.starts_with(':') {
                continue;
            }
            if let Some(data) = line.strip_prefix("data:").map(str::trim) {
                if data == "[DONE]" {
                    let secs = t0.elapsed().as_secs_f64().max(0.05);
                    let est_eval = eval_tokens.or_else(|| Some((out_chars / 4).max(1) as u64));
                    let _ = tx.send(StreamDelta::Done {
                        prompt_eval_count: prompt_tokens,
                        eval_count: est_eval,
                        tok_per_sec: est_eval.map(|n| n as f64 / secs),
                    });
                    return;
                }
                for d in parse_openai_sse_data(data, &mut prompt_tokens, &mut eval_tokens) {
                    if let StreamDelta::Content(ref c) = d {
                        out_chars += c.len();
                    }
                    let _ = tx.send(d);
                }
            }
        }
    }
    let secs = t0.elapsed().as_secs_f64().max(0.05);
    let est_eval = eval_tokens.or_else(|| Some((out_chars / 4).max(1) as u64));
    let _ = tx.send(StreamDelta::Done {
        prompt_eval_count: prompt_tokens,
        eval_count: est_eval,
        tok_per_sec: est_eval.map(|n| n as f64 / secs),
    });
}

async fn stream_anthropic(
    provider: &LlmProviderConfig,
    api_key: Option<&str>,
    model: String,
    messages: Vec<ChatMessage>,
    think: Option<bool>,
    options: ChatOptions,
    cancel: Arc<AtomicBool>,
    tx: mpsc::UnboundedSender<StreamDelta>,
) {
    let Some(key) = api_key.filter(|k| !k.is_empty()) else {
        let _ = tx.send(StreamDelta::Error(
            "Anthropic API key missing — configure in Providers or set ANTHROPIC_API_KEY".to_string(),
        ));
        return;
    };
    let mut sys_parts = Vec::new();
    let mut chat_msgs = Vec::new();
    for m in messages {
        if m.role == "system" {
            if !m.content.trim().is_empty() {
                sys_parts.push(m.content);
            }
        } else {
            let role = if m.role == "assistant" { "assistant" } else { "user" };
            chat_msgs.push(serde_json::json!({ "role": role, "content": m.content }));
        }
    }
    let max_tokens: u32 = if think == Some(true) { 8192 } else { 4096 };
    let mut payload = serde_json::json!({
        "model": model,
        "max_tokens": max_tokens,
        "messages": chat_msgs,
        "stream": true,
    });
    if !sys_parts.is_empty() {
        payload["system"] = serde_json::json!(sys_parts.join("\n\n"));
    }
    if think == Some(true) {
        payload["thinking"] = serde_json::json!({ "type": "enabled", "budget_tokens": 2048 });
    } else if let Some(temp) = options.temperature {
        payload["temperature"] = serde_json::json!(temp.clamp(0.0, 1.0));
    }

    let base = provider.base_url.trim().trim_end_matches('/');
    let url = format!("{base}/v1/messages");
    let t0 = Instant::now();
    let resp = match build_http_client(300)
        .post(&url)
        .header("x-api-key", key)
        .header("anthropic-version", "2023-06-01")
        .json(&payload)
        .send()
        .await
    {
        Ok(r) => r,
        Err(err) => {
            let _ = tx.send(StreamDelta::Error(format!(
                "Failed to connect to {}: {err}",
                provider.name
            )));
            return;
        }
    };
    if !resp.status().is_success() {
        let st = resp.status();
        let body = resp.text().await.unwrap_or_default();
        let _ = tx.send(StreamDelta::Error(format!(
            "{} HTTP {st}: {}",
            provider.name,
            body.trim()
        )));
        return;
    }

    let mut stream = resp.bytes_stream();
    let mut buf = String::new();
    let mut out_chars = 0usize;
    let mut prompt_tokens: Option<u64> = None;
    let mut eval_tokens: Option<u64> = None;

    while let Some(chunk_res) = stream.next().await {
        if cancel.load(Ordering::Relaxed) {
            let _ = tx.send(StreamDelta::Cancelled);
            return;
        }
        let Ok(bytes) = chunk_res else {
            let _ = tx.send(StreamDelta::Error("Stream interrupted".to_string()));
            return;
        };
        buf.push_str(&String::from_utf8_lossy(&bytes));
        while let Some(nl) = buf.find('\n') {
            let line = buf[..nl].trim().to_string();
            buf.drain(..=nl);
            if let Some(data) = line.strip_prefix("data:").map(str::trim) {
                for d in parse_anthropic_sse_data(data, &mut prompt_tokens, &mut eval_tokens) {
                    if let StreamDelta::Content(ref c) = d {
                        out_chars += c.len();
                    }
                    let is_err = matches!(d, StreamDelta::Error(_));
                    let _ = tx.send(d);
                    if is_err {
                        return;
                    }
                }
            }
        }
    }
    let secs = t0.elapsed().as_secs_f64().max(0.05);
    let est_eval = eval_tokens.or_else(|| Some((out_chars / 4).max(1) as u64));
    let _ = tx.send(StreamDelta::Done {
        prompt_eval_count: prompt_tokens,
        eval_count: est_eval,
        tok_per_sec: est_eval.map(|n| n as f64 / secs),
    });
}

async fn stream_gemini(
    provider: &LlmProviderConfig,
    api_key: Option<&str>,
    model: String,
    messages: Vec<ChatMessage>,
    think: Option<bool>,
    options: ChatOptions,
    cancel: Arc<AtomicBool>,
    tx: mpsc::UnboundedSender<StreamDelta>,
) {
    let Some(key) = api_key.filter(|k| !k.is_empty()) else {
        let _ = tx.send(StreamDelta::Error(
            "Google Gemini API key missing — configure in Providers or set GEMINI_API_KEY".to_string(),
        ));
        return;
    };
    let mut sys_parts = Vec::new();
    let mut contents = Vec::new();
    for m in messages {
        if m.role == "system" {
            if !m.content.trim().is_empty() {
                sys_parts.push(m.content);
            }
        } else {
            let role = if m.role == "assistant" { "model" } else { "user" };
            contents.push(serde_json::json!({
                "role": role,
                "parts": [{ "text": m.content }]
            }));
        }
    }
    let mut gen_cfg = serde_json::Map::new();
    if let Some(temp) = options.temperature {
        gen_cfg.insert("temperature".into(), serde_json::json!(temp));
    }
    if think == Some(true) {
        gen_cfg.insert(
            "thinkingConfig".into(),
            serde_json::json!({ "includeThoughts": true }),
        );
    }
    let mut payload = serde_json::json!({
        "contents": contents,
    });
    if !sys_parts.is_empty() {
        payload["systemInstruction"] = serde_json::json!({
            "parts": [{ "text": sys_parts.join("\n\n") }]
        });
    }
    if !gen_cfg.is_empty() {
        payload["generationConfig"] = serde_json::Value::Object(gen_cfg);
    }

    let base = provider.base_url.trim().trim_end_matches('/');
    let model_clean = model.strip_prefix("models/").unwrap_or(&model);
    let url = format!("{base}/v1beta/models/{model_clean}:streamGenerateContent?alt=sse");
    let t0 = Instant::now();
    let resp = match build_http_client(300)
        .post(&url)
        .header("x-goog-api-key", key)
        .json(&payload)
        .send()
        .await
    {
        Ok(r) => r,
        Err(err) => {
            let _ = tx.send(StreamDelta::Error(format!(
                "Failed to connect to {}: {err}",
                provider.name
            )));
            return;
        }
    };
    if !resp.status().is_success() {
        let st = resp.status();
        let body = resp.text().await.unwrap_or_default();
        let _ = tx.send(StreamDelta::Error(format!(
            "{} HTTP {st}: {}",
            provider.name,
            body.trim()
        )));
        return;
    }

    let mut stream = resp.bytes_stream();
    let mut buf = String::new();
    let mut out_chars = 0usize;
    let mut prompt_tokens: Option<u64> = None;
    let mut eval_tokens: Option<u64> = None;

    while let Some(chunk_res) = stream.next().await {
        if cancel.load(Ordering::Relaxed) {
            let _ = tx.send(StreamDelta::Cancelled);
            return;
        }
        let Ok(bytes) = chunk_res else {
            let _ = tx.send(StreamDelta::Error("Stream interrupted".to_string()));
            return;
        };
        buf.push_str(&String::from_utf8_lossy(&bytes));
        while let Some(nl) = buf.find('\n') {
            let line = buf[..nl].trim().to_string();
            buf.drain(..=nl);
            if let Some(data) = line.strip_prefix("data:").map(str::trim) {
                for d in parse_gemini_sse_data(data, &mut prompt_tokens, &mut eval_tokens) {
                    if let StreamDelta::Content(ref c) = d {
                        out_chars += c.len();
                    }
                    let _ = tx.send(d);
                }
            }
        }
    }
    let secs = t0.elapsed().as_secs_f64().max(0.05);
    let est_eval = eval_tokens.or_else(|| Some((out_chars / 4).max(1) as u64));
    let _ = tx.send(StreamDelta::Done {
        prompt_eval_count: prompt_tokens,
        eval_count: est_eval,
        tok_per_sec: est_eval.map(|n| n as f64 / secs),
    });
}

pub fn parse_openai_sse_data(
    data: &str,
    prompt_tokens: &mut Option<u64>,
    eval_tokens: &mut Option<u64>,
) -> Vec<StreamDelta> {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(data) else {
        return Vec::new();
    };
    if let Some(usage) = val.get("usage") {
        if let Some(pt) = usage.get("prompt_tokens").and_then(|v| v.as_u64()) {
            *prompt_tokens = Some(pt);
        }
        if let Some(ct) = usage.get("completion_tokens").and_then(|v| v.as_u64()) {
            *eval_tokens = Some(ct);
        }
    }
    let mut out = Vec::new();
    if let Some(delta) = val
        .get("choices")
        .and_then(|c| c.as_array())
        .and_then(|a| a.first())
        .and_then(|c| c.get("delta"))
    {
        if let Some(think) = delta
            .get("reasoning_content")
            .or_else(|| delta.get("reasoning"))
            .and_then(|t| t.as_str())
            .filter(|s| !s.is_empty())
        {
            out.push(StreamDelta::Thinking(think.to_string()));
        }
        if let Some(content) = delta
            .get("content")
            .and_then(|c| c.as_str())
            .filter(|s| !s.is_empty())
        {
            out.push(StreamDelta::Content(content.to_string()));
        }
    }
    out
}

pub fn parse_anthropic_sse_data(
    data: &str,
    prompt_tokens: &mut Option<u64>,
    eval_tokens: &mut Option<u64>,
) -> Vec<StreamDelta> {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(data) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    match val.get("type").and_then(|t| t.as_str()) {
        Some("message_start") => {
            if let Some(it) = val
                .pointer("/message/usage/input_tokens")
                .and_then(|v| v.as_u64())
            {
                *prompt_tokens = Some(it);
            }
        }
        Some("message_delta") => {
            if let Some(ot) = val.pointer("/usage/output_tokens").and_then(|v| v.as_u64()) {
                *eval_tokens = Some(ot);
            }
        }
        Some("content_block_delta") => {
            if let Some(delta) = val.get("delta") {
                match delta.get("type").and_then(|t| t.as_str()) {
                    Some("thinking_delta") => {
                        if let Some(t) = delta.get("thinking").and_then(|s| s.as_str()) {
                            out.push(StreamDelta::Thinking(t.to_string()));
                        }
                    }
                    Some("text_delta") => {
                        if let Some(t) = delta.get("text").and_then(|s| s.as_str()) {
                            out.push(StreamDelta::Content(t.to_string()));
                        }
                    }
                    _ => {}
                }
            }
        }
        Some("error") => {
            let msg = val
                .pointer("/error/message")
                .and_then(|m| m.as_str())
                .unwrap_or("Anthropic stream error");
            out.push(StreamDelta::Error(msg.to_string()));
        }
        _ => {}
    }
    out
}

pub fn parse_gemini_sse_data(
    data: &str,
    prompt_tokens: &mut Option<u64>,
    eval_tokens: &mut Option<u64>,
) -> Vec<StreamDelta> {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(data) else {
        return Vec::new();
    };
    if let Some(usage) = val.get("usageMetadata") {
        if let Some(pt) = usage.get("promptTokenCount").and_then(|v| v.as_u64()) {
            *prompt_tokens = Some(pt);
        }
        if let Some(ct) = usage.get("candidatesTokenCount").and_then(|v| v.as_u64()) {
            *eval_tokens = Some(ct);
        }
    }
    let mut out = Vec::new();
    if let Some(parts) = val
        .pointer("/candidates/0/content/parts")
        .and_then(|p| p.as_array())
    {
        for p in parts {
            let is_thought = p.get("thought").and_then(|b| b.as_bool()).unwrap_or(false);
            if let Some(txt) = p.get("text").and_then(|t| t.as_str()).filter(|s| !s.is_empty()) {
                if is_thought {
                    out.push(StreamDelta::Thinking(txt.to_string()));
                } else {
                    out.push(StreamDelta::Content(txt.to_string()));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_lan_tailscale_classifier_and_global_online_gate() {
        // Local, RFC1918 LAN, mDNS, and Tailscale 100.64.0.0/10 are allowed when Global Online = OFF
        for local_url in [
            "http://localhost:11434",
            "http://127.0.0.1:8188",
            "http://[::1]:11434",
            "http://192.168.1.50:8188",
            "http://10.0.4.12:11434",
            "http://172.16.8.2:11434",
            "http://gpu-box.local:11434",
            "http://100.64.0.5:11434",
            "http://100.101.202.3:8188",
            "http://gpu-rig.tail9a2f.ts.net:11434",
        ] {
            assert!(
                is_local_or_lan_url(local_url),
                "expected local/LAN/Tailscale: {local_url}"
            );
            assert!(enforce_global_online_gate(local_url, false, "Local").is_ok());
        }

        // External / public cloud URLs are strictly blocked while Global Online = OFF
        for ext_url in [
            "https://api.openai.com/v1",
            "https://api.anthropic.com",
            "https://generativelanguage.googleapis.com",
            "https://openrouter.ai/api/v1",
            "https://8.8.8.8:8188",
            "http://100.128.0.1:11434", // Outside 100.64.0.0/10!
        ] {
            assert!(
                !is_local_or_lan_url(ext_url),
                "expected external: {ext_url}"
            );
            assert!(enforce_global_online_gate(ext_url, false, "Cloud").is_err());
            assert!(enforce_global_online_gate(ext_url, true, "Cloud").is_ok());
        }
    }

    #[test]
    fn secrets_store_roundtrips_with_0600_permissions_and_env_expansion() {
        let dir = std::env::temp_dir().join(format!("jinrai_secrets_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("secrets.toml");

        let mut store = SecretsStore::default();
        store.set_llm_key("openai", "sk-test-secret-123");
        store.comfyui_token = "comfy-tok-456".to_string();
        store.save_to(&path).unwrap();

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "secrets.toml must have 0600 permissions");
        }

        let reloaded = SecretsStore::load_or_default(&path);
        assert_eq!(reloaded.raw_llm_key("openai"), "sk-test-secret-123");
        assert_eq!(reloaded.resolve_comfy_token().as_deref(), Some("comfy-tok-456"));
        let p = LlmProviderConfig::preset_openai();
        assert_eq!(
            reloaded.resolve_llm_api_key(&p).as_deref(),
            Some("sk-test-secret-123")
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_openai_anthropic_and_gemini_sse_deltas() {
        let (mut pt, mut et) = (None, None);
        let oai = parse_openai_sse_data(
            r#"{"choices":[{"delta":{"reasoning_content":"Plan","content":"Hello"}}],"usage":{"prompt_tokens":12,"completion_tokens":4}}"#,
            &mut pt,
            &mut et,
        );
        assert_eq!(
            oai,
            vec![
                StreamDelta::Thinking("Plan".into()),
                StreamDelta::Content("Hello".into()),
            ]
        );
        assert_eq!((pt, et), (Some(12), Some(4)));

        let (mut apt, mut aet) = (None, None);
        let a1 = parse_anthropic_sse_data(
            r#"{"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"Step 1"}}"#,
            &mut apt,
            &mut aet,
        );
        let a2 = parse_anthropic_sse_data(
            r#"{"type":"content_block_delta","delta":{"type":"text_delta","text":"Answer"}}"#,
            &mut apt,
            &mut aet,
        );
        assert_eq!(a1, vec![StreamDelta::Thinking("Step 1".into())]);
        assert_eq!(a2, vec![StreamDelta::Content("Answer".into())]);

        let (mut gpt, mut get) = (None, None);
        let g = parse_gemini_sse_data(
            r#"{"candidates":[{"content":{"parts":[{"text":"Idea","thought":true},{"text":"Reply"}]}}],"usageMetadata":{"promptTokenCount":9,"candidatesTokenCount":5}}"#,
            &mut gpt,
            &mut get,
        );
        assert_eq!(
            g,
            vec![
                StreamDelta::Thinking("Idea".into()),
                StreamDelta::Content("Reply".into()),
            ]
        );
        assert_eq!((gpt, get), (Some(9), Some(5)));
    }
}
