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
pub const DEFAULT_LOCAL_COMFY_ID: &str = "comfy-local";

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
    /// Optional non-secret OAuth 2.0 Desktop Client ID (e.g. for Google Gemini OAuth browser sign-in).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oauth_client_id: Option<String>,
    /// Optional per-provider request & stream idle timeout in seconds:
    /// - `None` = Auto default (180s for Local/LAN, 120s for Cloud/External)
    /// - `Some(0)` = Unlimited (never times out; cancel anytime with Esc / Stop)
    /// - `Some(n)` = exact timeout in seconds (clamped to 5..=86400)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_secs: Option<u64>,
}

impl Default for LlmProviderConfig {
    fn default() -> Self {
        Self::preset_ollama(DEFAULT_OLLAMA_URL)
    }
}

impl LlmProviderConfig {
    pub const DEFAULT_LOCAL_TIMEOUT_SECS: u64 = 180;
    pub const DEFAULT_CLOUD_TIMEOUT_SECS: u64 = 120;

    /// Parses a user-entered timeout string from the Providers modal:
    /// blank / `"auto"` → `None` (Auto), `"0"` / `"unlimited"` / `"none"` → `Some(0)`,
    /// positive integer (with optional `s` suffix) → `Some(n.clamp(5, 86_400))`.
    pub fn parse_timeout_input(raw: &str) -> Result<Option<u64>, &'static str> {
        let t = raw.trim().to_ascii_lowercase();
        if t.is_empty() || t == "auto" || t == "default" {
            return Ok(None);
        }
        if matches!(t.as_str(), "0" | "0s" | "none" | "off" | "unlimited" | "inf" | "∞") {
            return Ok(Some(0));
        }
        let num_str = t.strip_suffix("sec")
            .or_else(|| t.strip_suffix('s'))
            .unwrap_or(&t)
            .trim();
        let n = num_str
            .parse::<u64>()
            .map_err(|_| "Timeout must be seconds (e.g. 120), 0 for unlimited, or blank for Auto")?;
        if n == 0 {
            Ok(Some(0))
        } else {
            Ok(Some(n.clamp(5, 86_400)))
        }
    }

    pub fn format_timeout_input(&self) -> String {
        self.timeout_secs.map(|v| v.to_string()).unwrap_or_default()
    }

    pub fn default_timeout_secs(&self) -> u64 {
        if self.is_local() {
            Self::DEFAULT_LOCAL_TIMEOUT_SECS
        } else {
            Self::DEFAULT_CLOUD_TIMEOUT_SECS
        }
    }

    /// Effective stream/request idle timeout (`None` means Unlimited when `timeout_secs == Some(0)`).
    pub fn effective_timeout_secs(&self) -> Option<u64> {
        match self.timeout_secs {
            Some(0) => None,
            Some(n) => Some(n.clamp(5, 86_400)),
            None => Some(self.default_timeout_secs()),
        }
    }

    pub fn connect_timeout(&self) -> Duration {
        match self.effective_timeout_secs() {
            Some(t) => Duration::from_secs((t / 3).clamp(5, 60).min(t)),
            None => Duration::from_secs(60),
        }
    }

    /// Timeout for metadata calls (`/models`, connection tests, probes).
    /// Honors explicit user `timeout_secs` directly (including `Some(0)` unlimited);
    /// otherwise uses a snappy 20s Auto default.
    pub fn metadata_timeout(&self) -> Option<Duration> {
        match self.timeout_secs {
            Some(0) => None,
            Some(n) => Some(Duration::from_secs(n.clamp(5, 86_400))),
            None => Some(Duration::from_secs(20)),
        }
    }

    pub fn stream_chunk_timeout(&self) -> Option<Duration> {
        self.effective_timeout_secs().map(Duration::from_secs)
    }

    pub fn timeout_display_label(&self) -> String {
        match self.effective_timeout_secs() {
            Some(secs) => format!("{secs}s"),
            None => "unlimited".to_string(),
        }
    }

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
            oauth_client_id: None,
            timeout_secs: None,
        }
    }

    pub fn preset_openai() -> Self {
        Self {
            id: "openai".to_string(),
            name: "OpenAI".to_string(),
            protocol: LlmProtocol::OpenAiCompatible,
            base_url: "https://api.openai.com/v1".to_string(),
            enabled: true,
            oauth_client_id: None,
            timeout_secs: None,
        }
    }

    pub fn preset_openrouter() -> Self {
        Self {
            id: "openrouter".to_string(),
            name: "OpenRouter".to_string(),
            protocol: LlmProtocol::OpenAiCompatible,
            base_url: "https://openrouter.ai/api/v1".to_string(),
            enabled: true,
            oauth_client_id: None,
            timeout_secs: None,
        }
    }

    pub fn preset_anthropic() -> Self {
        Self {
            id: "anthropic".to_string(),
            name: "Anthropic".to_string(),
            protocol: LlmProtocol::Anthropic,
            base_url: "https://api.anthropic.com".to_string(),
            enabled: true,
            oauth_client_id: None,
            timeout_secs: None,
        }
    }

    pub fn preset_gemini() -> Self {
        Self {
            id: "gemini".to_string(),
            name: "Google Gemini".to_string(),
            protocol: LlmProtocol::Gemini,
            base_url: "https://generativelanguage.googleapis.com".to_string(),
            enabled: true,
            oauth_client_id: None,
            timeout_secs: None,
        }
    }

    pub fn preset_groq() -> Self {
        Self {
            id: "groq".to_string(),
            name: "Groq".to_string(),
            protocol: LlmProtocol::OpenAiCompatible,
            base_url: "https://api.groq.com/openai/v1".to_string(),
            enabled: true,
            oauth_client_id: None,
            timeout_secs: None,
        }
    }

    pub fn preset_mistral() -> Self {
        Self {
            id: "mistral".to_string(),
            name: "Mistral".to_string(),
            protocol: LlmProtocol::OpenAiCompatible,
            base_url: "https://api.mistral.ai/v1".to_string(),
            enabled: true,
            oauth_client_id: None,
            timeout_secs: None,
        }
    }

    pub fn preset_deepseek() -> Self {
        Self {
            id: "deepseek".to_string(),
            name: "DeepSeek".to_string(),
            protocol: LlmProtocol::OpenAiCompatible,
            base_url: "https://api.deepseek.com/v1".to_string(),
            enabled: true,
            oauth_client_id: None,
            timeout_secs: None,
        }
    }

    pub fn preset_lmstudio() -> Self {
        Self {
            id: "lmstudio".to_string(),
            name: "LM Studio".to_string(),
            protocol: LlmProtocol::OpenAiCompatible,
            base_url: "http://127.0.0.1:1234/v1".to_string(),
            enabled: true,
            oauth_client_id: None,
            timeout_secs: None,
        }
    }

    pub fn preset_llama_server() -> Self {
        Self {
            id: "llama-server".to_string(),
            name: "llama.cpp (llama-server)".to_string(),
            protocol: LlmProtocol::OpenAiCompatible,
            base_url: "http://127.0.0.1:8080/v1".to_string(),
            enabled: true,
            oauth_client_id: None,
            timeout_secs: None,
        }
    }

    pub fn preset_vllm() -> Self {
        Self {
            id: "vllm".to_string(),
            name: "vLLM".to_string(),
            protocol: LlmProtocol::OpenAiCompatible,
            base_url: "http://127.0.0.1:8000/v1".to_string(),
            enabled: true,
            oauth_client_id: None,
            timeout_secs: None,
        }
    }

    pub fn preset_jan() -> Self {
        Self {
            id: "jan".to_string(),
            name: "Jan".to_string(),
            protocol: LlmProtocol::OpenAiCompatible,
            base_url: "http://127.0.0.1:1337/v1".to_string(),
            enabled: true,
            oauth_client_id: None,
            timeout_secs: None,
        }
    }

    pub fn preset_localai() -> Self {
        Self {
            id: "localai".to_string(),
            name: "LocalAI".to_string(),
            protocol: LlmProtocol::OpenAiCompatible,
            base_url: "http://127.0.0.1:8080/v1".to_string(),
            enabled: true,
            oauth_client_id: None,
            timeout_secs: None,
        }
    }

    pub fn preset_koboldcpp() -> Self {
        Self {
            id: "koboldcpp".to_string(),
            name: "KoboldCpp".to_string(),
            protocol: LlmProtocol::OpenAiCompatible,
            base_url: "http://127.0.0.1:5001/v1".to_string(),
            enabled: true,
            oauth_client_id: None,
            timeout_secs: None,
        }
    }

    pub fn preset_tabbyapi() -> Self {
        Self {
            id: "tabbyapi".to_string(),
            name: "TabbyAPI / oobabooga".to_string(),
            protocol: LlmProtocol::OpenAiCompatible,
            base_url: "http://127.0.0.1:5000/v1".to_string(),
            enabled: true,
            oauth_client_id: None,
            timeout_secs: None,
        }
    }

    pub fn preset_sglang() -> Self {
        Self {
            id: "sglang".to_string(),
            name: "SGLang".to_string(),
            protocol: LlmProtocol::OpenAiCompatible,
            base_url: "http://127.0.0.1:30000/v1".to_string(),
            enabled: true,
            oauth_client_id: None,
            timeout_secs: None,
        }
    }

    pub fn preset_mlx() -> Self {
        Self {
            id: "mlx".to_string(),
            name: "MLX (mlx_lm.server)".to_string(),
            protocol: LlmProtocol::OpenAiCompatible,
            base_url: "http://127.0.0.1:8080/v1".to_string(),
            enabled: true,
            oauth_client_id: None,
            timeout_secs: None,
        }
    }

    pub fn preset_custom() -> Self {
        Self {
            id: "custom".to_string(),
            name: "Custom Provider".to_string(),
            protocol: LlmProtocol::OpenAiCompatible,
            base_url: "http://127.0.0.1:8080/v1".to_string(),
            enabled: true,
            oauth_client_id: None,
            timeout_secs: None,
        }
    }

    /// Extensible searchable preset catalog for the Providers modal dropdown (Local/LAN first, then Cloud).
    pub fn preset_catalog(default_ollama_url: &str) -> Vec<(&'static str, Self)> {
        vec![
            ("Local · Ollama (:11434)", Self::preset_ollama(default_ollama_url)),
            ("Local · llama.cpp / llama-server (:8080)", Self::preset_llama_server()),
            ("Local · LM Studio (:1234)", Self::preset_lmstudio()),
            ("Local · vLLM (:8000)", Self::preset_vllm()),
            ("Local · Jan (:1337)", Self::preset_jan()),
            ("Local · LocalAI (:8080)", Self::preset_localai()),
            ("Local · KoboldCpp (:5001)", Self::preset_koboldcpp()),
            ("Local · TabbyAPI / oobabooga (:5000)", Self::preset_tabbyapi()),
            ("Local · SGLang (:30000)", Self::preset_sglang()),
            ("Local · MLX mlx_lm.server (:8080)", Self::preset_mlx()),
            ("Local · Custom OpenAI-Compat (:8080)", Self::preset_custom()),
            ("Cloud · OpenAI (api.openai.com)", Self::preset_openai()),
            ("Cloud · OpenRouter (openrouter.ai)", Self::preset_openrouter()),
            ("Cloud · Anthropic (Claude)", Self::preset_anthropic()),
            ("Cloud · Google Gemini", Self::preset_gemini()),
            ("Cloud · Groq (OpenAI-Compat)", Self::preset_groq()),
            ("Cloud · Mistral (OpenAI-Compat)", Self::preset_mistral()),
            ("Cloud · DeepSeek (OpenAI-Compat)", Self::preset_deepseek()),
        ]
    }
}

/// Non-secret ComfyUI server profile stored in `config.toml` under `[[providers.comfy]]`.
/// Any auth token/password lives strictly inside `0600` `secrets.toml`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ComfyProviderConfig {
    pub id: String,
    pub name: String,
    pub url: String,
    pub auth_mode: ComfyAuthMode,
    pub auth_username: String,
    pub auth_header_name: String,
    pub enabled: bool,
    /// Optional per-server render & request timeout in seconds:
    /// - `None` = Auto default (600s render deadline; 30s local / 180s remote HTTP)
    /// - `Some(0)` = Unlimited (no render deadline; cancel anytime with Esc / Stop)
    /// - `Some(n)` = exact timeout in seconds (clamped to 10..=86400)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_secs: Option<u64>,
}

impl Default for ComfyProviderConfig {
    fn default() -> Self {
        Self::preset_local("http://127.0.0.1:8188")
    }
}

impl ComfyProviderConfig {
    pub const DEFAULT_RENDER_TIMEOUT_SECS: u64 = 600;

    pub fn parse_timeout_input(raw: &str) -> Result<Option<u64>, &'static str> {
        match LlmProviderConfig::parse_timeout_input(raw)? {
            None => Ok(None),
            Some(0) => Ok(Some(0)),
            Some(n) => Ok(Some(n.clamp(10, 86_400))),
        }
    }

    pub fn format_timeout_input(&self) -> String {
        self.timeout_secs.map(|v| v.to_string()).unwrap_or_default()
    }

    pub fn effective_render_timeout(&self) -> Option<Duration> {
        match self.timeout_secs {
            Some(0) => None,
            Some(n) => Some(Duration::from_secs(n.clamp(10, 86_400))),
            None => Some(Duration::from_secs(Self::DEFAULT_RENDER_TIMEOUT_SECS)),
        }
    }

    pub fn is_local(&self) -> bool {
        is_local_or_lan_url(&self.url)
    }

    pub fn scope_badge(&self) -> &'static str {
        if self.is_local() {
            "Local/LAN"
        } else {
            "External"
        }
    }

    pub fn build_auth_header(&self, token: Option<&str>) -> Option<(String, String)> {
        let tok = token.map(str::trim).filter(|s| !s.is_empty())?;
        match self.auth_mode {
            ComfyAuthMode::None => None,
            ComfyAuthMode::Bearer => Some(("Authorization".to_string(), format!("Bearer {tok}"))),
            ComfyAuthMode::Basic => {
                let creds = format!("{}:{tok}", self.auth_username.trim());
                let encoded = crate::export::base64_encode(creds.as_bytes());
                Some(("Authorization".to_string(), format!("Basic {encoded}")))
            }
            ComfyAuthMode::Header => {
                let hdr = if self.auth_header_name.trim().is_empty() {
                    "X-API-Key"
                } else {
                    self.auth_header_name.trim()
                };
                Some((hdr.to_string(), tok.to_string()))
            }
        }
    }

    pub fn preset_local(url: &str) -> Self {
        Self {
            id: DEFAULT_LOCAL_COMFY_ID.to_string(),
            name: "ComfyUI (Local)".to_string(),
            url: if url.trim().is_empty() {
                "http://127.0.0.1:8188".to_string()
            } else {
                url.trim().to_string()
            },
            auth_mode: ComfyAuthMode::None,
            auth_username: String::new(),
            auth_header_name: "X-API-Key".to_string(),
            enabled: true,
            timeout_secs: None,
        }
    }

    pub fn preset_lan() -> Self {
        Self {
            id: "comfy-lan".to_string(),
            name: "ComfyUI (LAN GPU)".to_string(),
            url: "http://192.168.1.100:8188".to_string(),
            auth_mode: ComfyAuthMode::None,
            auth_username: String::new(),
            auth_header_name: "X-API-Key".to_string(),
            enabled: true,
            timeout_secs: None,
        }
    }

    pub fn preset_tailscale() -> Self {
        Self {
            id: "comfy-tailscale".to_string(),
            name: "ComfyUI (Tailscale)".to_string(),
            url: "http://gpu-box.ts.net:8188".to_string(),
            auth_mode: ComfyAuthMode::None,
            auth_username: String::new(),
            auth_header_name: "X-API-Key".to_string(),
            enabled: true,
            timeout_secs: None,
        }
    }

    pub fn preset_remote_bearer() -> Self {
        Self {
            id: "comfy-remote".to_string(),
            name: "ComfyUI (Remote Bearer)".to_string(),
            url: "https://comfy.example.com".to_string(),
            auth_mode: ComfyAuthMode::Bearer,
            auth_username: String::new(),
            auth_header_name: "X-API-Key".to_string(),
            enabled: true,
            timeout_secs: None,
        }
    }

    pub fn preset_remote_basic() -> Self {
        Self {
            id: "comfy-basic".to_string(),
            name: "ComfyUI (Remote Basic Auth)".to_string(),
            url: "https://comfy.example.com".to_string(),
            auth_mode: ComfyAuthMode::Basic,
            auth_username: "admin".to_string(),
            auth_header_name: "X-API-Key".to_string(),
            enabled: true,
            timeout_secs: None,
        }
    }

    pub fn preset_comfy_cloud() -> Self {
        Self {
            id: "comfy-cloud".to_string(),
            name: "Comfy Cloud".to_string(),
            url: "https://cloud.comfy.org/api".to_string(),
            auth_mode: ComfyAuthMode::Header,
            auth_username: String::new(),
            auth_header_name: "X-API-Key".to_string(),
            enabled: true,
            timeout_secs: None,
        }
    }

    pub fn preset_remote_header() -> Self {
        Self {
            id: "comfy-header".to_string(),
            name: "ComfyUI (Remote API Header)".to_string(),
            url: "https://comfy.example.com".to_string(),
            auth_mode: ComfyAuthMode::Header,
            auth_username: String::new(),
            auth_header_name: "X-API-Key".to_string(),
            enabled: true,
            timeout_secs: None,
        }
    }

    /// Extensible searchable preset catalog for the ComfyUI tab's `+ Add Preset…` dropdown.
    pub fn preset_catalog(default_url: &str) -> Vec<(&'static str, Self)> {
        vec![
            ("ComfyUI (Local — 127.0.0.1)", Self::preset_local(default_url)),
            ("ComfyUI (LAN GPU Box)", Self::preset_lan()),
            ("ComfyUI (Tailscale Node)", Self::preset_tailscale()),
            ("Comfy Cloud (cloud.comfy.org)", Self::preset_comfy_cloud()),
            ("ComfyUI (Remote HTTPS + Bearer)", Self::preset_remote_bearer()),
            ("ComfyUI (Remote HTTPS + Basic Auth)", Self::preset_remote_basic()),
            ("ComfyUI (Remote HTTPS + Custom Header)", Self::preset_remote_header()),
        ]
    }
}

/// Top-level providers & global online configuration stored under `[providers]` in `config.toml`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ProvidersConfig {
    /// App-wide Global Online toggle (inverse of Steam Offline Mode).
    /// Defaults to `false` (Local-Network Only); persisted across restarts once toggled.
    /// Completely independent from per-session `Search` (`/search-web`, `/search-picture`).
    pub global_online: bool,
    /// Active default LLM provider ID for new sessions.
    pub default_llm_id: String,
    /// Configured LLM providers (local Ollama/LAN servers + optional external cloud providers).
    pub llm: Vec<LlmProviderConfig>,
    /// Active default ComfyUI server profile ID.
    pub default_comfy_id: String,
    /// Configured ComfyUI server profiles (local/LAN/Tailscale/remote).
    pub comfy: Vec<ComfyProviderConfig>,
}

impl Default for ProvidersConfig {
    fn default() -> Self {
        Self {
            global_online: false,
            default_llm_id: DEFAULT_LOCAL_PROVIDER_ID.to_string(),
            llm: vec![LlmProviderConfig::preset_ollama(DEFAULT_OLLAMA_URL)],
            default_comfy_id: DEFAULT_LOCAL_COMFY_ID.to_string(),
            comfy: vec![ComfyProviderConfig::preset_local("http://127.0.0.1:8188")],
        }
    }
}

impl ProvidersConfig {
    /// Ensures at least one LLM provider exists and migrates legacy `ollama.default_url` cleanly.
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

    /// Ensures at least one ComfyUI server profile exists, migrating legacy `[comfyui]` settings
    /// so existing local/LAN setups are never lost when adding remote ComfyUI presets.
    pub fn normalize_comfy(&mut self, legacy: &crate::config::ComfyUiConfig) {
        if self.comfy.is_empty() {
            let mut base = ComfyProviderConfig::preset_local(&legacy.url);
            base.auth_mode = legacy.auth_mode;
            base.auth_username = legacy.auth_username.clone();
            if !legacy.auth_header_name.trim().is_empty() {
                base.auth_header_name = legacy.auth_header_name.clone();
            }
            self.comfy.push(base);
        }
        if self.default_comfy_id.trim().is_empty()
            || !self.comfy.iter().any(|p| p.id == self.default_comfy_id)
        {
            self.default_comfy_id = self
                .comfy
                .iter()
                .find(|p| p.enabled && p.is_local())
                .or_else(|| self.comfy.first())
                .map(|p| p.id.clone())
                .unwrap_or_else(|| DEFAULT_LOCAL_COMFY_ID.to_string());
        }
    }

    pub fn find_by_id(&self, id: &str) -> Option<&LlmProviderConfig> {
        self.llm.iter().find(|p| p.id == id)
    }

    pub fn find_by_id_mut(&mut self, id: &str) -> Option<&mut LlmProviderConfig> {
        self.llm.iter_mut().find(|p| p.id == id)
    }

    pub fn find_comfy_by_id(&self, id: &str) -> Option<&ComfyProviderConfig> {
        self.comfy.iter().find(|p| p.id == id)
    }

    pub fn find_comfy_by_id_mut(&mut self, id: &str) -> Option<&mut ComfyProviderConfig> {
        self.comfy.iter_mut().find(|p| p.id == id)
    }

    pub fn active_comfy(&self, id: &str) -> ComfyProviderConfig {
        self.find_comfy_by_id(id)
            .or_else(|| self.find_comfy_by_id(&self.default_comfy_id))
            .or_else(|| self.comfy.first())
            .cloned()
            .unwrap_or_default()
    }

    pub fn external_provider_names(&self) -> Vec<String> {
        self.llm
            .iter()
            .filter(|p| p.enabled && !p.is_local())
            .map(|p| format!("{} ({})", p.name, p.protocol.label()))
            .collect()
    }

    /// Reorders an LLM provider profile by `delta` (`-1` = up/earlier, `+1` = down/later).
    pub fn move_llm_provider(&mut self, id: &str, delta: isize) -> bool {
        let Some(pos) = self.llm.iter().position(|p| p.id == id) else {
            return false;
        };
        let target = pos as isize + delta;
        if target < 0 || target >= self.llm.len() as isize {
            return false;
        }
        self.llm.swap(pos, target as usize);
        true
    }

    /// Marks `id` as the default LLM provider for new sessions.
    pub fn set_default_llm_provider(&mut self, id: &str) -> bool {
        if self.llm.iter().any(|p| p.id == id) {
            self.default_llm_id = id.to_string();
            true
        } else {
            false
        }
    }

    /// Reorders a ComfyUI server profile by `delta` (`-1` = up/earlier, `+1` = down/later).
    pub fn move_comfy_provider(&mut self, id: &str, delta: isize) -> bool {
        let Some(pos) = self.comfy.iter().position(|p| p.id == id) else {
            return false;
        };
        let target = pos as isize + delta;
        if target < 0 || target >= self.comfy.len() as isize {
            return false;
        }
        self.comfy.swap(pos, target as usize);
        true
    }

    /// Marks `id` as the default ComfyUI server profile for new sessions.
    pub fn set_default_comfy_provider(&mut self, id: &str) -> bool {
        if self.comfy.iter().any(|p| p.id == id) {
            self.default_comfy_id = id.to_string();
            true
        } else {
            false
        }
    }
}

/// Detected active local IPv4 address & `/24` LAN subnet (cross-platform, zero outbound traffic).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalSubnetInfo {
    pub local_ip: Ipv4Addr,
    /// Dotted 3-octet prefix ending with `.`, e.g. `"192.168.1."`.
    pub prefix: String,
    /// Display CIDR, e.g. `"192.168.1.0/24"`.
    pub cidr: String,
}

impl LocalSubnetInfo {
    pub fn from_ipv4(ip: Ipv4Addr) -> Option<Self> {
        let [a, b, c, _] = ip.octets();
        let is_private_or_tailscale = ip.is_private() || (a == 100 && (64..=127).contains(&b));
        if !is_private_or_tailscale {
            return None;
        }
        Some(Self {
            local_ip: ip,
            prefix: format!("{a}.{b}.{c}."),
            cidr: format!("{a}.{b}.{c}.0/24"),
        })
    }
}

/// Detects the machine's active LAN IPv4 `/24` subnet via a local UDP route lookup
/// (zero packets transmitted; works offline on Linux, macOS, and Windows).
pub fn detect_local_ipv4_subnet() -> Option<LocalSubnetInfo> {
    // RFC 5737 TEST-NET-1 first (uses default gateway route), then private fallbacks for air-gapped LANs.
    const PROBE_TARGETS: &[&str] = &["192.0.2.1:80", "192.168.1.1:80", "10.255.255.254:80", "172.16.0.1:80"];
    for target in PROBE_TARGETS {
        if let Ok(sock) = std::net::UdpSocket::bind("0.0.0.0:0")
            && sock.connect(target).is_ok()
            && let Ok(std::net::SocketAddr::V4(v4)) = sock.local_addr()
            && let Some(info) = LocalSubnetInfo::from_ipv4(*v4.ip())
        {
            return Some(info);
        }
    }
    None
}

/// Replaces only the host portion of an HTTP(S) URL while preserving scheme, port, and path.
/// Example: `replace_url_host_preserving_port_path("http://127.0.0.1:8080/v1", "192.168.1.")`
/// returns `"http://192.168.1.:8080/v1"`.
pub fn replace_url_host_preserving_port_path(raw_url: &str, new_host: &str) -> String {
    let trimmed = raw_url.trim();
    let host = new_host.trim();
    if host.is_empty() {
        return trimmed.to_string();
    }
    let (scheme, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        ("https://", r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        ("http://", r)
    } else {
        ("http://", trimmed)
    };
    let (authority, path_part) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, ""),
    };
    let port_part = if authority.starts_with('[') {
        authority
            .find(']')
            .and_then(|end| authority[end + 1..].strip_prefix(':'))
            .map(|p| format!(":{p}"))
            .unwrap_or_default()
    } else {
        authority
            .rsplit_once(':')
            .filter(|(_, p)| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
            .map(|(_, p)| format!(":{p}"))
            .unwrap_or_default()
    };
    format!("{scheme}{host}{port_part}{path_part}")
}

/// Which category of local/LAN server to discover.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscoveryTargetKind {
    Llm,
    ComfyUi,
}

/// Default ports scanned on `localhost` / local `/24` LAN for LLM servers.
pub const LOCAL_LLM_DISCOVERY_PORTS: &[u16] = &[11434, 8080, 1234, 8000, 1337, 5000, 5001, 30000];
/// Default ports scanned on `localhost` / local `/24` LAN for ComfyUI servers.
pub const LOCAL_COMFY_DISCOVERY_PORTS: &[u16] = &[8188, 8189];

/// A running local or LAN LLM / ComfyUI server identified by smart discovery.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredServer {
    pub kind: DiscoveryTargetKind,
    pub server_kind: String,
    pub protocol: LlmProtocol,
    pub base_url: String,
    pub host: String,
    pub port: u16,
    pub is_localhost: bool,
    pub model_count: Option<usize>,
    pub sample_model: Option<String>,
    pub detail: String,
}

impl DiscoveredServer {
    pub fn to_llm_provider_config(&self) -> LlmProviderConfig {
        let slug: String = self
            .server_kind
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect::<String>()
            .trim_matches('-')
            .to_string();
        let host_tag = if self.is_localhost {
            "Local".to_string()
        } else {
            self.host.clone()
        };
        let id_suffix = if self.is_localhost {
            "local".to_string()
        } else {
            self.host.replace('.', "-")
        };
        LlmProviderConfig {
            id: format!("{slug}-{id_suffix}"),
            name: format!("{} ({host_tag})", self.server_kind),
            protocol: self.protocol,
            base_url: self.base_url.clone(),
            enabled: true,
            oauth_client_id: None,
            timeout_secs: None,
        }
    }

    pub fn to_comfy_provider_config(&self) -> ComfyProviderConfig {
        let host_tag = if self.is_localhost {
            "Local".to_string()
        } else {
            self.host.clone()
        };
        let id_suffix = if self.is_localhost {
            "local".to_string()
        } else {
            self.host.replace('.', "-")
        };
        ComfyProviderConfig {
            id: format!("comfy-{id_suffix}"),
            name: format!("ComfyUI ({host_tag})"),
            url: self.base_url.clone(),
            auth_mode: ComfyAuthMode::None,
            auth_username: String::new(),
            auth_header_name: "X-API-Key".to_string(),
            enabled: true,
            timeout_secs: None,
        }
    }
}

fn infer_openai_server_kind(port: u16, server_header: &str, body_lower: &str) -> &'static str {
    let hdr = server_header.to_ascii_lowercase();
    if hdr.contains("llama.cpp") || body_lower.contains("llama.cpp") || body_lower.contains("llamacpp") {
        "llama-server"
    } else if hdr.contains("lmstudio") || body_lower.contains("lmstudio") || port == 1234 {
        "LM Studio"
    } else if hdr.contains("vllm") || body_lower.contains("vllm") || port == 8000 {
        "vLLM"
    } else if body_lower.contains("kobold") || port == 5001 {
        "KoboldCpp"
    } else if port == 1337 {
        "Jan"
    } else if port == 30000 {
        "SGLang"
    } else if port == 5000 {
        "TabbyAPI / oobabooga"
    } else if port == 8080 {
        "llama-server / LocalAI"
    } else {
        "OpenAI-Compatible"
    }
}

async fn probe_ollama_tags(
    client: &reqwest::Client,
    url: &str,
) -> Option<(usize, Option<String>, String)> {
    let resp = client.get(format!("{url}/api/tags")).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: serde_json::Value = resp.json().await.ok()?;
    let arr = val.get("models")?.as_array()?;
    let count = arr.len();
    let sample = arr
        .first()
        .and_then(|m| m.get("name").or_else(|| m.get("model")))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let detail = match &sample {
        Some(first) if count > 1 => format!("{count} models • {first}"),
        Some(first) => format!("1 model • {first}"),
        None => "0 models pulled".to_string(),
    };
    Some((count, sample, detail))
}

/// Fingerprints a single local or LAN `host:port` over HTTP (strictly refuses public IPs).
pub async fn fingerprint_local_server(
    host: &str,
    port: u16,
    kind: DiscoveryTargetKind,
) -> Option<DiscoveredServer> {
    let root_url = format!("http://{host}:{port}");
    if !is_local_or_lan_url(&root_url) {
        return None;
    }
    let is_localhost = host == "127.0.0.1" || host.eq_ignore_ascii_case("localhost");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_millis(750))
        .connect_timeout(Duration::from_millis(300))
        .build()
        .ok()?;

    match kind {
        DiscoveryTargetKind::ComfyUi => {
            let resp = client.get(format!("{root_url}/system_stats")).send().await.ok()?;
            if !resp.status().is_success() {
                return None;
            }
            let val: serde_json::Value = resp.json().await.ok()?;
            if val.get("system").is_none() && val.get("devices").is_none() {
                return None;
            }
            let gpu = val
                .get("devices")
                .and_then(|d| d.as_array())
                .and_then(|arr| arr.first())
                .and_then(|dev| dev.get("name"))
                .and_then(|n| n.as_str())
                .map(|s| s.split(':').next_back().unwrap_or(s).trim().to_string());
            let detail = gpu.unwrap_or_else(|| "ComfyUI API ready".to_string());
            Some(DiscoveredServer {
                kind,
                server_kind: "ComfyUI".to_string(),
                protocol: LlmProtocol::Ollama,
                base_url: root_url,
                host: host.to_string(),
                port,
                is_localhost,
                model_count: None,
                sample_model: None,
                detail,
            })
        }
        DiscoveryTargetKind::Llm => {
            // 1. Check Ollama `/api/tags` first on 11434 (or fallback on 8080/custom if `/v1/models` fails).
            if port == 11434
                && let Some((count, sample, detail)) = probe_ollama_tags(&client, &root_url).await
            {
                return Some(DiscoveredServer {
                    kind,
                    server_kind: "Ollama".to_string(),
                    protocol: LlmProtocol::Ollama,
                    base_url: root_url,
                    host: host.to_string(),
                    port,
                    is_localhost,
                    model_count: Some(count),
                    sample_model: sample,
                    detail,
                });
            }

            // 2. Check OpenAI-compatible `/v1/models` (llama-server, LM Studio, vLLM, Jan, LocalAI, KoboldCpp, TabbyAPI, SGLang, MLX).
            if let Ok(resp) = client.get(format!("{root_url}/v1/models")).send().await
                && resp.status().is_success()
            {
                let server_hdr = resp
                    .headers()
                    .get(reqwest::header::SERVER)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("")
                    .to_string();
                if let Ok(body_text) = resp.text().await
                    && let Ok(val) = serde_json::from_str::<serde_json::Value>(&body_text)
                    && let Some(arr) = val.get("data").and_then(|d| d.as_array())
                {
                    let count = arr.len();
                    let sample = arr
                        .first()
                        .and_then(|m| m.get("id"))
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                    let server_kind = infer_openai_server_kind(
                        port,
                        &server_hdr,
                        &body_text.to_ascii_lowercase(),
                    );
                    let detail = match &sample {
                        Some(first) if count > 1 => format!("{count} models • {first}"),
                        Some(first) => format!("1 model • {first}"),
                        None => "API ready (load a model)".to_string(),
                    };
                    return Some(DiscoveredServer {
                        kind,
                        server_kind: server_kind.to_string(),
                        protocol: LlmProtocol::OpenAiCompatible,
                        base_url: format!("{root_url}/v1"),
                        host: host.to_string(),
                        port,
                        is_localhost,
                        model_count: Some(count),
                        sample_model: sample,
                        detail,
                    });
                }
            }

            // 3. Fallback: non-standard port running Ollama
            if port != 11434
                && let Some((count, sample, detail)) = probe_ollama_tags(&client, &root_url).await
            {
                return Some(DiscoveredServer {
                    kind,
                    server_kind: "Ollama".to_string(),
                    protocol: LlmProtocol::Ollama,
                    base_url: root_url,
                    host: host.to_string(),
                    port,
                    is_localhost,
                    model_count: Some(count),
                    sample_model: sample,
                    detail,
                });
            }
            None
        }
    }
}

/// Fast `<200 ms` probe of `127.0.0.1` across all known default ports for `kind`.
pub async fn discover_local_servers(
    kind: DiscoveryTargetKind,
    cancel: Arc<AtomicBool>,
) -> Vec<DiscoveredServer> {
    let ports = match kind {
        DiscoveryTargetKind::Llm => LOCAL_LLM_DISCOVERY_PORTS,
        DiscoveryTargetKind::ComfyUi => LOCAL_COMFY_DISCOVERY_PORTS,
    };
    let mut handles = Vec::with_capacity(ports.len());
    for &port in ports {
        let cancel_c = cancel.clone();
        handles.push(tokio::spawn(async move {
            if cancel_c.load(Ordering::Relaxed) {
                return None;
            }
            let addr = std::net::SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
            let open = tokio::time::timeout(
                Duration::from_millis(120),
                tokio::net::TcpStream::connect(addr),
            )
            .await
            .is_ok_and(|r| r.is_ok());
            if !open || cancel_c.load(Ordering::Relaxed) {
                return None;
            }
            fingerprint_local_server("127.0.0.1", port, kind).await
        }));
    }
    let mut found = Vec::new();
    for h in handles {
        if let Ok(Some(srv)) = h.await {
            found.push(srv);
        }
    }
    found.sort_by_key(|s| (!s.is_localhost, s.host.clone(), s.port));
    found
}

/// Bounded parallel local + `/24` LAN subnet discovery (100% offline/LAN-only, cancellable).
pub async fn discover_lan_servers(
    subnet: &LocalSubnetInfo,
    kind: DiscoveryTargetKind,
    cancel: Arc<AtomicBool>,
) -> Vec<DiscoveredServer> {
    let mut found = discover_local_servers(kind, cancel.clone()).await;
    if cancel.load(Ordering::Relaxed) {
        return found;
    }

    let ports = match kind {
        DiscoveryTargetKind::Llm => LOCAL_LLM_DISCOVERY_PORTS,
        DiscoveryTargetKind::ComfyUi => LOCAL_COMFY_DISCOVERY_PORTS,
    };
    let [a, b, c, self_last] = subnet.local_ip.octets();
    let sem = Arc::new(tokio::sync::Semaphore::new(192));
    let mut handles = Vec::new();

    for host_octet in 1u8..=254u8 {
        if host_octet == self_last {
            // Already probed via 127.0.0.1 above — skip duplicate self-host hits!
            continue;
        }
        let ip = Ipv4Addr::new(a, b, c, host_octet);
        for &port in ports {
            let sem_c = sem.clone();
            let cancel_c = cancel.clone();
            handles.push(tokio::spawn(async move {
                if cancel_c.load(Ordering::Relaxed) {
                    return None;
                }
                let _permit = sem_c.acquire_owned().await.ok()?;
                if cancel_c.load(Ordering::Relaxed) {
                    return None;
                }
                let addr = std::net::SocketAddr::new(IpAddr::V4(ip), port);
                let open = tokio::time::timeout(
                    Duration::from_millis(180),
                    tokio::net::TcpStream::connect(addr),
                )
                .await
                .is_ok_and(|r| r.is_ok());
                if !open || cancel_c.load(Ordering::Relaxed) {
                    return None;
                }
                fingerprint_local_server(&ip.to_string(), port, kind).await
            }));
        }
    }

    for h in handles {
        if let Ok(Some(srv)) = h.await {
            found.push(srv);
        }
    }
    found.sort_by_key(|s| (!s.is_localhost, s.host.clone(), s.port));
    found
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

/// OAuth 2.0 tokens & optional desktop client secret stored strictly inside `0600` `secrets.toml`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct OAuthTokenRecord {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at_unix: i64,
    pub client_secret: String,
}

impl OAuthTokenRecord {
    pub fn is_connected(&self) -> bool {
        !self.access_token.trim().is_empty()
    }

    pub fn is_expiring_soon(&self, margin_secs: i64) -> bool {
        if self.expires_at_unix <= 0 {
            return false;
        }
        let now = chrono::Utc::now().timestamp();
        now + margin_secs >= self.expires_at_unix
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct SecretsStore {
    /// Map of LLM provider ID -> API key or `env:VAR_NAME`.
    pub llm: BTreeMap<String, String>,
    /// Map of LLM provider ID -> OAuth 2.0 tokens & optional client secret.
    pub oauth: BTreeMap<String, OAuthTokenRecord>,
    /// Map of ComfyUI server profile ID -> token/password or `env:VAR_NAME`.
    pub comfy: BTreeMap<String, String>,
    /// Legacy single ComfyUI token/password fallback (migrated smoothly to `comfy["comfy-local"]`).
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

    pub fn oauth_record(&self, provider_id: &str) -> Option<&OAuthTokenRecord> {
        self.oauth.get(provider_id)
    }

    pub fn set_oauth_tokens(
        &mut self,
        provider_id: &str,
        access_token: String,
        refresh_token: Option<String>,
        expires_at_unix: i64,
    ) {
        let entry = self.oauth.entry(provider_id.to_string()).or_default();
        entry.access_token = access_token;
        if let Some(rt) = refresh_token.filter(|s| !s.trim().is_empty()) {
            entry.refresh_token = rt;
        }
        entry.expires_at_unix = expires_at_unix;
    }

    pub fn set_oauth_client_secret(&mut self, provider_id: &str, secret: &str) {
        let trimmed = secret.trim();
        if trimmed.is_empty() {
            if let Some(rec) = self.oauth.get_mut(provider_id) {
                rec.client_secret.clear();
                if !rec.is_connected() && rec.refresh_token.is_empty() {
                    self.oauth.remove(provider_id);
                }
            }
        } else {
            let entry = self.oauth.entry(provider_id.to_string()).or_default();
            entry.client_secret = trimmed.to_string();
        }
    }

    pub fn clear_oauth_tokens(&mut self, provider_id: &str) {
        if let Some(rec) = self.oauth.get_mut(provider_id) {
            rec.access_token.clear();
            rec.refresh_token.clear();
            rec.expires_at_unix = 0;
            if rec.client_secret.is_empty() {
                self.oauth.remove(provider_id);
            }
        }
    }

    /// Resolves the effective credential for a provider:
    /// 1. Explicit static API key in `secrets.toml` (expanding `env:VAR_NAME` if prefixed)
    /// 2. Stored OAuth 2.0 Bearer access token in `secrets.toml` (prefixed with `"oauth:"`)
    /// 3. Standard environment-variable fallback matching the provider/protocol
    pub fn resolve_llm_api_key(&self, provider: &LlmProviderConfig) -> Option<String> {
        if let Some(raw) = self.llm.get(&provider.id) {
            if let Some(resolved) = resolve_secret_value(raw) {
                return Some(resolved);
            }
        }
        if let Some(rec) = self.oauth.get(&provider.id) {
            if rec.is_connected() {
                return Some(format!("oauth:{}", rec.access_token.trim()));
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

    pub fn raw_comfy_token(&self, comfy_id: &str) -> String {
        if let Some(tok) = self.comfy.get(comfy_id) {
            return tok.clone();
        }
        if comfy_id == DEFAULT_LOCAL_COMFY_ID {
            return self.comfyui_token.clone();
        }
        String::new()
    }

    pub fn set_comfy_token(&mut self, comfy_id: &str, token: &str) {
        let trimmed = token.trim();
        if trimmed.is_empty() {
            self.comfy.remove(comfy_id);
        } else {
            self.comfy.insert(comfy_id.to_string(), trimmed.to_string());
        }
        if comfy_id == DEFAULT_LOCAL_COMFY_ID {
            self.comfyui_token = trimmed.to_string();
        }
    }

    pub fn resolve_comfy_profile_token(&self, comfy_id: &str) -> Option<String> {
        if let Some(raw) = self.comfy.get(comfy_id) {
            return resolve_secret_value(raw);
        }
        if comfy_id == DEFAULT_LOCAL_COMFY_ID {
            return self.resolve_comfy_token();
        }
        None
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
        .user_agent(concat!("Jinr.ai/", env!("CARGO_PKG_VERSION")))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

/// Builds a non-streaming HTTP client honoring a provider's configured `timeout_secs`
/// (including `Some(0)` = unlimited).
fn build_http_client_for_provider(provider: &LlmProviderConfig) -> reqwest::Client {
    let mut builder = reqwest::Client::builder()
        .connect_timeout(provider.connect_timeout())
        .user_agent(concat!("Jinr.ai/", env!("CARGO_PKG_VERSION")));
    if let Some(dur) = provider.metadata_timeout() {
        builder = builder.timeout(dur);
    }
    builder.build().unwrap_or_else(|_| reqwest::Client::new())
}

/// Streaming HTTP client for SSE providers (Gemini, Anthropic, OpenAI-compatible):
/// respects the provider's configured `timeout_secs` (per-chunk read timeout, or unlimited when 0)
/// so long active streams aren't killed while tokens keep flowing and slow ISPs / reasoning models
/// never hit a hardcoded ceiling.
fn build_streaming_http_client(provider: &LlmProviderConfig) -> reqwest::Client {
    let mut builder = reqwest::Client::builder()
        .connect_timeout(provider.connect_timeout())
        .user_agent(concat!("Jinr.ai/", env!("CARGO_PKG_VERSION")));
    if let Some(dur) = provider.stream_chunk_timeout() {
        builder = builder.read_timeout(dur);
    }
    builder.build().unwrap_or_else(|_| reqwest::Client::new())
}

/// Awaits `fut` while polling `cancel` every 75ms so pressing `Esc` / `⌘.` / Stop interrupts
/// stalled headers or mid-stream pauses immediately instead of waiting for a network timeout.
async fn await_with_cancel<F, T>(fut: F, cancel: &AtomicBool) -> Option<T>
where
    F: std::future::Future<Output = T>,
{
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    tokio::pin!(fut);
    let mut ticker = tokio::time::interval(Duration::from_millis(75));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            biased;
            res = &mut fut => return Some(res),
            _ = ticker.tick() => {
                if cancel.load(Ordering::Relaxed) {
                    return None;
                }
            }
        }
    }
}

/// Awaits the next stream chunk with both immediate `cancel` responsiveness and an optional
/// upper bound (`max_wait`, e.g., short 1.5s trailing drain after Gemini `finishReason` or
/// Anthropic `message_stop` so keep-alive connections never hang waiting for TCP FIN).
enum NextChunkOutcome<T> {
    Item(Option<T>),
    Cancelled,
    TimedOut,
}

async fn next_chunk_with_cancel<S, T>(
    stream: &mut S,
    cancel: &AtomicBool,
    max_wait: Duration,
) -> NextChunkOutcome<T>
where
    S: futures_util::Stream<Item = T> + Unpin,
{
    if cancel.load(Ordering::Relaxed) {
        return NextChunkOutcome::Cancelled;
    }
    let deadline = tokio::time::sleep(max_wait);
    tokio::pin!(deadline);
    let mut ticker = tokio::time::interval(Duration::from_millis(75));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            biased;
            item = stream.next() => return NextChunkOutcome::Item(item),
            _ = &mut deadline => return NextChunkOutcome::TimedOut,
            _ = ticker.tick() => {
                if cancel.load(Ordering::Relaxed) {
                    return NextChunkOutcome::Cancelled;
                }
            }
        }
    }
}

fn normalized_openai_v1_base(raw: &str) -> String {
    let base = raw.trim().trim_end_matches('/');
    if base.ends_with("/v1") || base.contains("/v1/") {
        base.to_string()
    } else {
        format!("{base}/v1")
    }
}

/// Filters out non-chat, retired, legacy, dated-snapshot, TTS, image-gen, video, robotics,
/// and experimental models from Google's `/v1beta/models` catalog so only current canonical
/// chat models enter the candidate list.
pub fn is_chat_capable_gemini_model(id: &str, description: &str) -> bool {
    let low = id.to_ascii_lowercase();
    let desc = description.to_ascii_lowercase();
    if desc.contains("deprecated")
        || desc.contains("discontinued")
        || desc.contains("retired")
        || desc.contains("shut down")
        || desc.contains("legacy model")
    {
        return false;
    }
    // Retired legacy Gemini generations (1.0, 1.5, 2.0, unversioned gemini-pro)
    if low == "gemini-pro"
        || low == "gemini-pro-vision"
        || low.starts_with("gemini-1.0")
        || low.starts_with("gemini-1.5")
        || low.starts_with("gemini-2.0")
        || low.ends_with("-001")
        || low.ends_with("-002")
        || low.ends_with("-latest")
    {
        return false;
    }
    // Dated preview snapshots (e.g. `gemini-2.5-flash-preview-05-20`, `-preview-09-2025`)
    // are superseded by canonical aliases and frequently retired/404.
    if let Some(after_preview) = low.split("-preview-").nth(1)
        && after_preview
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit())
    {
        return false;
    }
    for blocked in [
        "embedding",
        "aqa",
        "imagen",
        "veo",
        "lyria",
        "-tts",
        "tts-",
        "-image",
        "image-generation",
        "native-audio",
        "audio-dialog",
        "robotics",
        "computer-use",
        "deep-research",
        "nano-banana",
        "customtools",
        "learnlm",
        "bison",
        "gecko",
        "-exp",
        "exp-",
    ] {
        if low.contains(blocked) {
            return false;
        }
    }
    low.starts_with("gemini-") || low.starts_with("gemma-")
}

/// Ranks Gemini models so proven high-availability general chat models appear first.
pub fn gemini_model_sort_key(id: &str) -> (u8, String) {
    let low = id.to_ascii_lowercase();
    let rank = match low.as_str() {
        "gemini-2.5-flash" => 0,
        "gemini-2.5-flash-lite" => 1,
        "gemini-2.5-pro" => 2,
        "gemini-3-flash" | "gemini-3-flash-preview" => 3,
        "gemini-3-pro" | "gemini-3-pro-preview" => 4,
        _ if low.starts_with("gemini-4") && !low.contains("preview") => 5,
        _ if low.starts_with("gemini-3.") && !low.contains("preview") => 6,
        _ if low.starts_with("gemini-2.5-flash") && !low.contains("preview") => 10,
        _ if low.starts_with("gemini-2.5-pro") && !low.contains("preview") => 12,
        _ if low.starts_with("gemini-3") && !low.contains("preview") => 14,
        _ if low.starts_with("gemini-4") => 16,
        _ if low.starts_with("gemini-3") => 18,
        _ if low.starts_with("gemini-2.5") => 20,
        _ if low.starts_with("gemini-") && !low.contains("preview") => 30,
        _ if low.starts_with("gemini-") => 40,
        _ if low.starts_with("gemma-") => 60,
        _ => 80,
    };
    (rank, low)
}

/// Filters non-chat endpoints, retired generations, and dated snapshot duplicates
/// when listing models directly from `api.openai.com`.
pub fn is_chat_capable_openai_model(id: &str) -> bool {
    let low = id.to_ascii_lowercase();
    if low.starts_with("gpt-3.5")
        || low.ends_with("-0125")
        || low.ends_with("-0613")
        || low.ends_with("-1106")
        || low.ends_with("-0301")
        || low.ends_with("-0314")
    {
        return false;
    }
    // Filter dated snapshots like `-2024-08-06`, `-2025-04-14`, `-2026-01-15`
    if low.len() >= 11 {
        let tail = &low[low.len() - 11..];
        let b = tail.as_bytes();
        if b[0] == b'-'
            && b[1..5].iter().all(|c| c.is_ascii_digit())
            && b[5] == b'-'
            && b[6..8].iter().all(|c| c.is_ascii_digit())
            && b[8] == b'-'
            && b[9..11].iter().all(|c| c.is_ascii_digit())
        {
            return false;
        }
    }
    for blocked in [
        "whisper",
        "tts-",
        "dall-e",
        "embedding",
        "moderation",
        "sora",
        "realtime",
        "transcribe",
        "search-preview",
        "audio-preview",
        "codex-mini",
        "image-",
        "-image",
        "-audio",
        "babbage",
        "davinci",
        "curie",
        "ada",
    ] {
        if low.contains(blocked) {
            return false;
        }
    }
    true
}

pub fn openai_model_sort_key(id: &str) -> (u8, String) {
    let low = id.to_ascii_lowercase();
    let rank = match low.as_str() {
        "gpt-4.1" => 0,
        "gpt-4.1-mini" => 1,
        "gpt-4o" => 2,
        "gpt-4o-mini" => 3,
        "o4-mini" => 4,
        "o3" => 5,
        "o3-mini" => 6,
        _ if low.starts_with("gpt-5") => 10,
        _ if low.starts_with("gpt-4.1") => 12,
        _ if low.starts_with("gpt-4o") => 14,
        _ if low.starts_with("o4") || low.starts_with("o3") => 18,
        _ if low.starts_with("gpt-") => 25,
        _ => 50,
    };
    (rank, low)
}

/// Parses provider HTTP error responses into concise, human-readable diagnostics and
/// detects permanent tier/model unavailability (`limit: 0`, `404 model not found`).
pub fn format_provider_http_error(
    provider_name: &str,
    model: &str,
    status: u16,
    body: &str,
) -> (String, bool) {
    let raw_msg = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| {
            v.get("error")
                .and_then(|e| e.get("message").and_then(|m| m.as_str()).map(str::to_string))
                .or_else(|| v.get("message").and_then(|m| m.as_str()).map(str::to_string))
        })
        .unwrap_or_else(|| body.trim().to_string());
    let low_all = format!("{} {}", raw_msg, body).to_ascii_lowercase();

    let is_auth_error = status == 401
        || low_all.contains("api_key_invalid")
        || low_all.contains("api key not valid")
        || low_all.contains("invalid api key")
        || low_all.contains("invalid_api_key");

    let is_limit_zero = !is_auth_error
        && status == 429
        && (low_all.contains("limit: 0")
            || low_all.contains("\"quotavalue\": \"0\"")
            || low_all.contains("\"quotavalue\":\"0\"")
            || low_all.contains("free_tier_requests, limit: 0"));
    let is_not_found = !is_auth_error
        && (status == 404
            || status == 410
            || (status == 403
                && (low_all.contains("model")
                    || low_all.contains("not enabled")
                    || low_all.contains("not authorized")
                    || low_all.contains("permission_denied")))
            || low_all.contains("model_not_found")
            || low_all.contains("is not found for api version")
            || low_all.contains("not supported for generatecontent")
            || low_all.contains("no longer available")
            || low_all.contains("has been retired")
            || low_all.contains("has been shut down")
            || low_all.contains("no longer supported")
            || low_all.contains("does not exist or you do not have access"));

    if is_limit_zero {
        return (
            format!(
                "{provider_name} model '{model}' has quota limit: 0 on your current API tier (hidden from dropdown). Try another model (e.g. gemini-2.5-flash) or enable billing in your provider console."
            ),
            true,
        );
    }
    if is_not_found {
        return (
            format!(
                "{provider_name} model '{model}' is not available for this account/API version (hidden from dropdown)."
            ),
            true,
        );
    }
    let compact = raw_msg
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(2)
        .collect::<Vec<_>>()
        .join(" ");
    let clipped = if compact.len() > 260 {
        format!("{}…", &compact[..260])
    } else {
        compact
    };
    (format!("{provider_name} HTTP {status}: {clipped}"), false)
}

/// Returns `true` when an error string indicates a model is permanently unavailable on the
/// user's current API tier (e.g. `limit: 0`, `404`, retired, or denied), so Jinrai can
/// quarantine it from the dropdown for this API key.
pub fn is_unusable_model_error(err: &str) -> bool {
    let low = err.to_ascii_lowercase();
    low.contains("quota limit: 0")
        || low.contains("limit: 0")
        || low.contains("not available for this account")
        || low.contains("hidden from dropdown")
}

/// Stable, non-reversible 16-hex-char fingerprint of an API key / OAuth token so per-key model
/// availability caches invalidate automatically when the user changes or upgrades keys, without
/// ever storing the secret itself in SQLite.
pub fn api_key_fingerprint(api_key: Option<&str>) -> String {
    let Some(k) = api_key.map(str::trim).filter(|s| !s.is_empty()) else {
        return "anon".to_string();
    };
    let digest = sha256_bytes(k.as_bytes());
    let mut out = String::with_capacity(16);
    for b in &digest[..8] {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelProbeOutcome {
    /// API key successfully invoked this model.
    Usable,
    /// Hard-unusable for this API key (404/410 retired, 403 model denied, or 429 limit: 0).
    Unusable,
    /// Transient error (temporary rate limit, 5xx, timeout, or bad API key) — do NOT hide.
    Inconclusive,
}

/// Performs a minimal 1-token availability probe against a provider model to distinguish
/// models that actually work with the user's API key from retired or `limit: 0` catalog junk.
pub async fn probe_provider_model_usability(
    provider: &LlmProviderConfig,
    api_key: Option<&str>,
    global_online: bool,
    model: &str,
) -> (ModelProbeOutcome, String) {
    if let Err(err) = enforce_global_online_gate(&provider.base_url, global_online, &provider.name) {
        return (ModelProbeOutcome::Inconclusive, err.to_string());
    }
    if provider.protocol == LlmProtocol::Ollama {
        return (ModelProbeOutcome::Usable, "local".to_string());
    }
    let Some(key) = api_key.map(str::trim).filter(|s| !s.is_empty()) else {
        return (ModelProbeOutcome::Inconclusive, "missing key".to_string());
    };
    let base = provider.base_url.trim().trim_end_matches('/');
    let client = build_http_client_for_provider(provider);

    let req = match provider.protocol {
        LlmProtocol::Ollama => unreachable!(),
        LlmProtocol::Gemini => {
            let model_clean = model.strip_prefix("models/").unwrap_or(model);
            let url = format!("{base}/v1beta/models/{model_clean}:generateContent");
            let body = serde_json::json!({
                "contents": [{ "role": "user", "parts": [{ "text": "." }] }],
                "generationConfig": { "maxOutputTokens": 1 }
            });
            let mut r = client.post(&url).json(&body);
            if let Some(bearer) = key.strip_prefix("oauth:") {
                r = r.bearer_auth(bearer);
            } else {
                r = r.header("x-goog-api-key", key);
            }
            r
        }
        LlmProtocol::OpenAiCompatible => {
            let url = format!("{}/chat/completions", normalized_openai_v1_base(base));
            let is_reasoning = crate::provider_adapters::is_openai_reasoning_model(model);
            let body = if is_reasoning {
                serde_json::json!({
                    "model": model,
                    "messages": [{ "role": "user", "content": "." }],
                    "max_completion_tokens": 1
                })
            } else {
                serde_json::json!({
                    "model": model,
                    "messages": [{ "role": "user", "content": "." }],
                    "max_tokens": 1
                })
            };
            client.post(&url).bearer_auth(key).json(&body)
        }
        LlmProtocol::Anthropic => {
            let url = format!("{base}/v1/messages");
            let body = serde_json::json!({
                "model": model,
                "max_tokens": 1,
                "messages": [{ "role": "user", "content": "." }]
            });
            client
                .post(&url)
                .header("x-api-key", key)
                .header("anthropic-version", "2023-06-01")
                .json(&body)
        }
    };

    let resp = match req.send().await {
        Ok(r) => r,
        Err(err) => return (ModelProbeOutcome::Inconclusive, err.to_string()),
    };
    let status = resp.status();
    if status.is_success() {
        return (ModelProbeOutcome::Usable, "ok".to_string());
    }
    let text = resp.text().await.unwrap_or_default();
    let (msg, is_unusable) =
        format_provider_http_error(&provider.name, model, status.as_u16(), &text);
    if is_unusable {
        (ModelProbeOutcome::Unusable, msg)
    } else {
        (ModelProbeOutcome::Inconclusive, msg)
    }
}

/// Probes a batch of candidate models with bounded concurrency (default 4) so verifying a
/// provider catalog finishes in ~0.5–1.5s without hammering rate limits.
pub async fn probe_provider_models_batch(
    provider: &LlmProviderConfig,
    api_key: Option<&str>,
    global_online: bool,
    models: &[String],
    max_concurrency: usize,
) -> Vec<(String, ModelProbeOutcome, String)> {
    use std::sync::Arc;
    use tokio::sync::Semaphore;

    let sem = Arc::new(Semaphore::new(max_concurrency.clamp(1, 6)));
    let mut handles = Vec::with_capacity(models.len());
    for m in models {
        let sem = sem.clone();
        let prov = provider.clone();
        let key = api_key.map(str::to_string);
        let model_name = m.clone();
        handles.push(tokio::spawn(async move {
            let _permit = sem.acquire_owned().await;
            let (outcome, reason) =
                probe_provider_model_usability(&prov, key.as_deref(), global_online, &model_name)
                    .await;
            (model_name, outcome, reason)
        }));
    }
    let mut out = Vec::with_capacity(handles.len());
    for h in handles {
        if let Ok(item) = h.await {
            out.push(item);
        }
    }
    out
}

/// Enforces the Global Online privacy gate for both external provider hosts AND Ollama Cloud models.
pub fn enforce_model_online_gate(
    provider: &LlmProviderConfig,
    model: &str,
    global_online: bool,
) -> Result<()> {
    enforce_global_online_gate(&provider.base_url, global_online, &provider.name)?;
    if !global_online
        && provider.protocol == LlmProtocol::Ollama
        && crate::ollama::is_ollama_cloud_model(model, None)
    {
        return Err(anyhow!(
            "Global Online is OFF — '{}' is an online-only cloud model. Toggle Global Online ON (top-left) to use it.",
            model.trim()
        ));
    }
    Ok(())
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
            let client = OllamaClient::with_timeout(provider.base_url.clone(), provider.timeout_secs)?;
            client.list_models().await
        }
        LlmProtocol::OpenAiCompatible => {
            let base = normalized_openai_v1_base(&provider.base_url);
            let url = format!("{base}/models");
            let mut req = build_http_client_for_provider(provider).get(&url);
            if let Some(key) = api_key.filter(|k| !k.is_empty()) {
                let bearer = key.strip_prefix("oauth:").unwrap_or(key);
                req = req.bearer_auth(bearer);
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
            let is_official_openai = base.to_ascii_lowercase().contains("api.openai.com");
            let mut models: Vec<OllamaModelInfo> = val
                .get("data")
                .and_then(|d| d.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|m| {
                            let id = m.get("id").and_then(|id| id.as_str())?;
                            if is_official_openai && !is_chat_capable_openai_model(id) {
                                return None;
                            }
                            let supports_thinking = m
                                .get("supported_parameters")
                                .and_then(|p| p.as_array())
                                .map(|params| {
                                    params.iter().any(|x| {
                                        x.as_str().is_some_and(|s| {
                                            s.eq_ignore_ascii_case("reasoning")
                                                || s.eq_ignore_ascii_case("include_reasoning")
                                                || s.eq_ignore_ascii_case("reasoning_effort")
                                        })
                                    })
                                });
                            let supports_vision = m
                                .get("architecture")
                                .and_then(|a| {
                                    a.get("input_modalities")
                                        .and_then(|im| im.as_array())
                                        .map(|arr| {
                                            arr.iter().any(|x| {
                                                x.as_str().is_some_and(|s| s.eq_ignore_ascii_case("image"))
                                            })
                                        })
                                        .or_else(|| {
                                            a.get("modality")
                                                .and_then(|s| s.as_str())
                                                .map(|s| s.to_ascii_lowercase().contains("image"))
                                        })
                                });
                            Some(OllamaModelInfo {
                                name: id.to_string(),
                                size_bytes: 0,
                                parameter_size: None,
                                quantization_level: None,
                                is_cloud: !provider.is_local(),
                                supports_thinking,
                                supports_vision,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            if is_official_openai {
                models.sort_by_key(|m| openai_model_sort_key(&m.name));
            } else {
                models.sort_by(|a, b| a.name.cmp(&b.name));
            }
            Ok(models)
        }
        LlmProtocol::Anthropic => {
            let key = api_key
                .filter(|k| !k.is_empty())
                .ok_or_else(|| anyhow!("Anthropic requires an API key (configure in Providers or set ANTHROPIC_API_KEY)"))?;
            let base = provider.base_url.trim().trim_end_matches('/');
            let url = format!("{base}/v1/models");
            let resp = build_http_client_for_provider(provider)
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
                            is_cloud: true,
                            supports_thinking: None,
                            supports_vision: Some(true),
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
                        is_cloud: true,
                        supports_thinking: None,
                        supports_vision: Some(true),
                    });
                }
            }
            Ok(models)
        }
        LlmProtocol::Gemini => {
            let key = api_key
                .filter(|k| !k.is_empty())
                .ok_or_else(|| anyhow!("Google Gemini requires an API key or Browser OAuth sign-in (configure in Providers or set GEMINI_API_KEY)"))?;
            let base = provider.base_url.trim().trim_end_matches('/');
            let url = format!("{base}/v1beta/models");
            let mut req = build_http_client_for_provider(provider).get(&url);
            if let Some(bearer) = key.strip_prefix("oauth:") {
                req = req.bearer_auth(bearer);
            } else {
                req = req.header("x-goog-api-key", key);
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
                                .unwrap_or(false)
                        })
                        .filter_map(|m| {
                            let raw_name = m.get("name").and_then(|n| n.as_str())?;
                            let clean = raw_name.strip_prefix("models/").unwrap_or(raw_name);
                            let desc = m
                                .get("description")
                                .and_then(|d| d.as_str())
                                .unwrap_or("");
                            if !is_chat_capable_gemini_model(clean, desc) {
                                return None;
                            }
                            Some(OllamaModelInfo {
                                name: clean.to_string(),
                                size_bytes: 0,
                                parameter_size: None,
                                quantization_level: None,
                                is_cloud: true,
                                supports_thinking: m.get("thinking").and_then(|v| v.as_bool()),
                                supports_vision: None,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            models.sort_by_key(|m| gemini_model_sort_key(&m.name));
            Ok(models)
        }
    }
}

/// Parses `llama-server` `GET /props` JSON to detect thinking support from its active chat template.
pub fn parse_llama_server_props_thinking(val: &serde_json::Value) -> Option<bool> {
    let tpl = val
        .get("chat_template")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    let low = tpl.to_ascii_lowercase();
    Some(
        low.contains("<think>")
            || low.contains("<|thought|>")
            || low.contains("enable_thinking")
            || low.contains("reasoning_content"),
    )
}

/// Probes live server metadata to authoritatively determine whether `(provider, model)` supports
/// thinking/reasoning traces (`POST /api/show` on Ollama, `GET /props` on local `llama-server`).
/// Returns `None` when the server does not expose capability metadata (fall back to family rules).
/// Probes local server metadata (`POST /api/show` for Ollama, `GET /props` for `llama-server`)
/// to detect `(supports_thinking, supports_vision)` in a single metadata request (zero VRAM load).
pub async fn probe_provider_model_capabilities(
    provider: &LlmProviderConfig,
    model: &str,
    api_key: Option<&str>,
    global_online: bool,
) -> (Option<bool>, Option<bool>) {
    if model.trim().is_empty() {
        return (None, None);
    }
    if enforce_global_online_gate(&provider.base_url, global_online, &provider.name).is_err() {
        return (None, None);
    }
    match provider.protocol {
        LlmProtocol::Ollama => {
            let Ok(client) =
                OllamaClient::with_timeout(provider.base_url.clone(), provider.timeout_secs)
            else {
                return (None, None);
            };
            client
                .probe_model_capabilities(model)
                .await
                .unwrap_or((None, None))
        }
        LlmProtocol::OpenAiCompatible if provider.is_local() => {
            let trimmed = provider.base_url.trim().trim_end_matches('/');
            let root = trimmed.strip_suffix("/v1").unwrap_or(trimmed);
            let url = format!("{root}/props");
            let mut req = build_http_client(3).get(&url);
            if let Some(key) = api_key.filter(|k| !k.is_empty()) {
                let bearer = key.strip_prefix("oauth:").unwrap_or(key);
                req = req.bearer_auth(bearer);
            }
            let Ok(resp) = req.send().await else {
                return (None, None);
            };
            if !resp.status().is_success() {
                return (None, None);
            }
            let Ok(val) = resp.json::<serde_json::Value>().await else {
                return (None, None);
            };
            let thinking = parse_llama_server_props_thinking(&val);
            let vision = val
                .get("modalities")
                .and_then(|m| m.get("vision"))
                .and_then(|v| v.as_bool());
            (thinking, vision)
        }
        _ => (None, None),
    }
}

pub async fn probe_provider_model_thinking(
    provider: &LlmProviderConfig,
    model: &str,
    api_key: Option<&str>,
    global_online: bool,
) -> Option<bool> {
    probe_provider_model_capabilities(provider, model, api_key, global_online)
        .await
        .0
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
    if let Err(err) = enforce_model_online_gate(provider, &model, global_online) {
        let _ = tx.send(StreamDelta::Error(err.to_string()));
        return;
    }

    match provider.protocol {
        LlmProtocol::Ollama => match OllamaClient::with_timeout(provider.base_url.clone(), provider.timeout_secs) {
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
            stream_openai_compatible(provider, api_key, model, messages, think, options, cancel, tx).await;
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
    enforce_model_online_gate(provider, &model, global_online)?;
    if provider.protocol == LlmProtocol::Ollama {
        let client = OllamaClient::with_timeout(provider.base_url.clone(), provider.timeout_secs)?;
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
    think: Option<bool>,
    options: ChatOptions,
    cancel: Arc<AtomicBool>,
    tx: mpsc::UnboundedSender<StreamDelta>,
) {
    let base = normalized_openai_v1_base(&provider.base_url);
    let url = format!("{base}/chat/completions");
    let payload = crate::provider_adapters::OpenAiAdapter::build_chat_payload(
        &provider.base_url,
        &model,
        &messages,
        think,
        &options,
    );

    let mut req = build_streaming_http_client(provider)
        .post(&url)
        .header("Accept", "text/event-stream")
        .header("Cache-Control", "no-cache")
        .json(&payload);
    if let Some(key) = api_key.filter(|k| !k.is_empty()) {
        let bearer = key.strip_prefix("oauth:").unwrap_or(key);
        req = req.bearer_auth(bearer);
    }
    if base.contains("openrouter.ai") {
        req = req
            .header("HTTP-Referer", "https://jinr.ai")
            .header("X-Title", "Jinr.ai");
    }

    let t0 = Instant::now();
    let Some(send_res) = await_with_cancel(req.send(), &cancel).await else {
        let _ = tx.send(StreamDelta::Cancelled);
        return;
    };
    let mut resp = match send_res {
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
        let st = resp.status().as_u16();
        let body = resp.text().await.unwrap_or_default();
        // Graceful fallback: if a legacy OpenAI-compatible server rejects `response_format`
        // (JSON Schema constrained decoding), retry once without `structured_schema`.
        let low_body = body.to_ascii_lowercase();
        if st == 400
            && options.structured_schema.is_some()
            && (low_body.contains("response_format")
                || low_body.contains("json_schema")
                || low_body.contains("unsupported")
                || low_body.contains("invalid"))
        {
            let mut fallback_opts = options.clone();
            fallback_opts.structured_schema = None;
            let fallback_payload = crate::provider_adapters::OpenAiAdapter::build_chat_payload(
                &provider.base_url,
                &model,
                &messages,
                think,
                &fallback_opts,
            );
            let mut req2 = build_streaming_http_client(provider)
                .post(&url)
                .header("Accept", "text/event-stream")
                .header("Cache-Control", "no-cache")
                .json(&fallback_payload);
            if let Some(key) = api_key.filter(|k| !k.is_empty()) {
                let bearer = key.strip_prefix("oauth:").unwrap_or(key);
                req2 = req2.bearer_auth(bearer);
            }
            if base.contains("openrouter.ai") {
                req2 = req2
                    .header("HTTP-Referer", "https://jinr.ai")
                    .header("X-Title", "Jinr.ai");
            }
            let Some(retry_res) = await_with_cancel(req2.send(), &cancel).await else {
                let _ = tx.send(StreamDelta::Cancelled);
                return;
            };
            match retry_res {
                Ok(r2) if r2.status().is_success() => {
                    resp = r2;
                }
                Ok(r2) => {
                    let st2 = r2.status().as_u16();
                    let b2 = r2.text().await.unwrap_or_default();
                    let (msg, _) = format_provider_http_error(&provider.name, &model, st2, &b2);
                    let _ = tx.send(StreamDelta::Error(msg));
                    return;
                }
                Err(err) => {
                    let _ = tx.send(StreamDelta::Error(format!(
                        "Failed to connect to {}: {err}",
                        provider.name
                    )));
                    return;
                }
            }
        } else {
            let (msg, _) = format_provider_http_error(&provider.name, &model, st, &body);
            let _ = tx.send(StreamDelta::Error(msg));
            return;
        }
    }

    let mut stream = resp.bytes_stream();
    let mut buf = String::new();
    let mut out_chars = 0usize;
    let mut prompt_tokens: Option<u64> = None;
    let mut eval_tokens: Option<u64> = None;

    let chunk_wait = provider
        .stream_chunk_timeout()
        .unwrap_or_else(|| Duration::from_secs(86_400 * 365));
    let timeout_lbl = provider.timeout_display_label();
    loop {
        let bytes = match next_chunk_with_cancel(&mut stream, &cancel, chunk_wait).await
        {
            NextChunkOutcome::Cancelled => {
                let _ = tx.send(StreamDelta::Cancelled);
                return;
            }
            NextChunkOutcome::TimedOut => {
                let _ = tx.send(StreamDelta::Error(format!(
                    "Timed out waiting for {} ({model}) stream data after {timeout_lbl} — adjust Timeout in Providers",
                    provider.name
                )));
                return;
            }
            NextChunkOutcome::Item(None) => break,
            NextChunkOutcome::Item(Some(Ok(b))) => b,
            NextChunkOutcome::Item(Some(Err(err))) => {
                let _ = tx.send(StreamDelta::Error(format!(
                    "{} stream interrupted: {err}",
                    provider.name
                )));
                return;
            }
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
    if let Some(data) = buf.trim().strip_prefix("data:").map(str::trim)
        && !data.is_empty()
        && data != "[DONE]"
    {
        for d in parse_openai_sse_data(data, &mut prompt_tokens, &mut eval_tokens) {
            if let StreamDelta::Content(ref c) = d {
                out_chars += c.len();
            }
            let _ = tx.send(d);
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
    let payload = crate::provider_adapters::AnthropicAdapter::build_messages_payload(
        &model,
        &messages,
        think,
        &options,
    );

    let base = provider.base_url.trim().trim_end_matches('/');
    let url = format!("{base}/v1/messages");
    let t0 = Instant::now();
    let req = build_streaming_http_client(provider)
        .post(&url)
        .header("Accept", "text/event-stream")
        .header("Cache-Control", "no-cache")
        .header("x-api-key", key)
        .header("anthropic-version", "2023-06-01")
        .json(&payload);
    let Some(send_res) = await_with_cancel(req.send(), &cancel).await else {
        let _ = tx.send(StreamDelta::Cancelled);
        return;
    };
    let resp = match send_res {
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
        let st = resp.status().as_u16();
        let body = resp.text().await.unwrap_or_default();
        let (msg, _) = format_provider_http_error(&provider.name, &model, st, &body);
        let _ = tx.send(StreamDelta::Error(msg));
        return;
    }

    let mut stream = resp.bytes_stream();
    let mut buf = String::new();
    let mut out_chars = 0usize;
    let mut prompt_tokens: Option<u64> = None;
    let mut eval_tokens: Option<u64> = None;
    let mut saw_message_stop = false;

    let chunk_wait = provider
        .stream_chunk_timeout()
        .unwrap_or_else(|| Duration::from_secs(86_400 * 365));
    let timeout_lbl = provider.timeout_display_label();
    loop {
        let wait = if saw_message_stop {
            Duration::from_millis(500)
        } else {
            chunk_wait
        };
        let bytes = match next_chunk_with_cancel(&mut stream, &cancel, wait).await {
            NextChunkOutcome::Cancelled => {
                let _ = tx.send(StreamDelta::Cancelled);
                return;
            }
            NextChunkOutcome::TimedOut => {
                if saw_message_stop {
                    break;
                }
                let _ = tx.send(StreamDelta::Error(format!(
                    "Timed out waiting for {} ({model}) stream data after {timeout_lbl} — adjust Timeout in Providers",
                    provider.name
                )));
                return;
            }
            NextChunkOutcome::Item(None) => break,
            NextChunkOutcome::Item(Some(Ok(b))) => b,
            NextChunkOutcome::Item(Some(Err(err))) => {
                if saw_message_stop {
                    break;
                }
                let _ = tx.send(StreamDelta::Error(format!(
                    "{} stream interrupted: {err}",
                    provider.name
                )));
                return;
            }
        };
        buf.push_str(&String::from_utf8_lossy(&bytes));
        while let Some(nl) = buf.find('\n') {
            let line = buf[..nl].trim().to_string();
            buf.drain(..=nl);
            if let Some(data) = line.strip_prefix("data:").map(str::trim) {
                if data.contains("\"message_stop\"") {
                    saw_message_stop = true;
                }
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
    let payload = crate::provider_adapters::GeminiAdapter::build_generate_payload(
        &model,
        &messages,
        think,
        &options,
    );

    let base = provider.base_url.trim().trim_end_matches('/');
    let model_clean = model.strip_prefix("models/").unwrap_or(&model);
    let url = format!("{base}/v1beta/models/{model_clean}:streamGenerateContent?alt=sse");
    let t0 = Instant::now();
    let mut req = build_streaming_http_client(provider)
        .post(&url)
        .header("Accept", "text/event-stream")
        .header("Cache-Control", "no-cache")
        .json(&payload);
    if let Some(bearer) = key.strip_prefix("oauth:") {
        req = req.bearer_auth(bearer);
    } else {
        req = req.header("x-goog-api-key", key);
    }
    let Some(send_res) = await_with_cancel(req.send(), &cancel).await else {
        let _ = tx.send(StreamDelta::Cancelled);
        return;
    };
    let resp = match send_res {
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
        let st = resp.status().as_u16();
        let body = resp.text().await.unwrap_or_default();
        let (msg, _) = format_provider_http_error(&provider.name, &model, st, &body);
        let _ = tx.send(StreamDelta::Error(msg));
        return;
    }

    let is_plain_json = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|ct| {
            let low = ct.to_ascii_lowercase();
            low.contains("application/json") && !low.contains("text/event-stream")
        });

    let mut out_chars = 0usize;
    let mut think_chars = 0usize;
    let mut prompt_tokens: Option<u64> = None;
    let mut eval_tokens: Option<u64> = None;
    let mut finish_reason: Option<String> = None;

    // Fallback when a corporate proxy or gateway strips `?alt=sse` and returns plain JSON
    // (single object or JSON array of GenerateContentResponse chunks).
    if is_plain_json {
        let Some(text_res) = await_with_cancel(resp.text(), &cancel).await else {
            let _ = tx.send(StreamDelta::Cancelled);
            return;
        };
        let body = match text_res {
            Ok(b) => b,
            Err(err) => {
                let _ = tx.send(StreamDelta::Error(format!(
                    "{} response read error: {err}",
                    provider.name
                )));
                return;
            }
        };
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&body) {
            let chunks: Vec<&serde_json::Value> = match val.as_array() {
                Some(arr) => arr.iter().collect(),
                None => vec![&val],
            };
            for ch in chunks {
                let raw = ch.to_string();
                for d in parse_gemini_sse_data_with_meta(
                    &raw,
                    &mut prompt_tokens,
                    &mut eval_tokens,
                    &mut finish_reason,
                ) {
                    match &d {
                        StreamDelta::Content(c) => out_chars += c.len(),
                        StreamDelta::Thinking(t) => think_chars += t.len(),
                        StreamDelta::Error(_) => {
                            let _ = tx.send(d);
                            return;
                        }
                        _ => {}
                    }
                    let _ = tx.send(d);
                }
            }
        }
    } else {
        let mut stream = resp.bytes_stream();
        let mut buf = String::new();

        let chunk_wait = provider
            .stream_chunk_timeout()
            .unwrap_or_else(|| Duration::from_secs(86_400 * 365));
        let timeout_lbl = provider.timeout_display_label();
        loop {
            // Once Gemini emits a `finishReason` (e.g. `STOP`), only wait briefly for any
            // trailing `usageMetadata` chunk so HTTP/1.1 keep-alive / macOS proxies can NEVER
            // stall the session waiting for TCP EOF!
            let wait = if finish_reason.is_some() {
                Duration::from_millis(1200)
            } else {
                chunk_wait
            };
            let bytes = match next_chunk_with_cancel(&mut stream, &cancel, wait).await {
                NextChunkOutcome::Cancelled => {
                    let _ = tx.send(StreamDelta::Cancelled);
                    return;
                }
                NextChunkOutcome::TimedOut => {
                    if finish_reason.is_some() || out_chars > 0 || think_chars > 0 {
                        break;
                    }
                    let _ = tx.send(StreamDelta::Error(format!(
                        "Timed out waiting for {} ({model}) response after {timeout_lbl} — adjust Timeout in Providers or check network/proxy",
                        provider.name
                    )));
                    return;
                }
                NextChunkOutcome::Item(None) => break,
                NextChunkOutcome::Item(Some(Ok(b))) => b,
                NextChunkOutcome::Item(Some(Err(err))) => {
                    if finish_reason.is_some() {
                        break;
                    }
                    let _ = tx.send(StreamDelta::Error(format!(
                        "{} stream interrupted: {err}",
                        provider.name
                    )));
                    return;
                }
            };
            buf.push_str(&String::from_utf8_lossy(&bytes));
            while let Some(nl) = buf.find('\n') {
                let line = buf[..nl].trim().to_string();
                buf.drain(..=nl);
                if let Some(data) = line.strip_prefix("data:").map(str::trim) {
                    for d in parse_gemini_sse_data_with_meta(
                        data,
                        &mut prompt_tokens,
                        &mut eval_tokens,
                        &mut finish_reason,
                    ) {
                        match &d {
                            StreamDelta::Content(c) => out_chars += c.len(),
                            StreamDelta::Thinking(t) => think_chars += t.len(),
                            StreamDelta::Error(_) => {
                                let _ = tx.send(d);
                                return;
                            }
                            _ => {}
                        }
                        let _ = tx.send(d);
                    }
                }
            }
        }
        // Flush any final non-newline-terminated `data:` chunk at EOF
        let tail = buf.trim();
        if let Some(data) = tail.strip_prefix("data:").map(str::trim)
            && !data.is_empty()
        {
            for d in parse_gemini_sse_data_with_meta(
                data,
                &mut prompt_tokens,
                &mut eval_tokens,
                &mut finish_reason,
            ) {
                match &d {
                    StreamDelta::Content(c) => out_chars += c.len(),
                    StreamDelta::Thinking(t) => think_chars += t.len(),
                    StreamDelta::Error(_) => {
                        let _ = tx.send(d);
                        return;
                    }
                    _ => {}
                }
                let _ = tx.send(d);
            }
        }
    }

    if out_chars == 0 && think_chars == 0 {
        let reason_note = finish_reason
            .as_deref()
            .filter(|r| !r.is_empty())
            .map(|r| format!(" (finishReason: {r})"))
            .unwrap_or_default();
        let _ = tx.send(StreamDelta::Error(format!(
            "{} ({model}) returned an empty response{reason_note}",
            provider.name
        )));
        return;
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
    let mut finish_reason = None;
    parse_gemini_sse_data_with_meta(data, prompt_tokens, eval_tokens, &mut finish_reason)
}

fn parse_gemini_sse_data_with_meta(
    data: &str,
    prompt_tokens: &mut Option<u64>,
    eval_tokens: &mut Option<u64>,
    finish_reason: &mut Option<String>,
) -> Vec<StreamDelta> {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(data) else {
        return Vec::new();
    };
    if let Some(err_obj) = val.get("error") {
        let msg = err_obj
            .get("message")
            .and_then(|m| m.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Google Gemini stream returned an error");
        return vec![StreamDelta::Error(format!("Google Gemini: {msg}"))];
    }
    if let Some(usage) = val.get("usageMetadata") {
        if let Some(pt) = usage.get("promptTokenCount").and_then(|v| v.as_u64()) {
            *prompt_tokens = Some(pt);
        }
        if let Some(ct) = usage.get("candidatesTokenCount").and_then(|v| v.as_u64()) {
            *eval_tokens = Some(ct);
        }
    }
    if let Some(block_reason) = val
        .pointer("/promptFeedback/blockReason")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
    {
        *finish_reason = Some(block_reason.to_string());
    }
    if let Some(fr) = val
        .pointer("/candidates/0/finishReason")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty() && *s != "FINISH_REASON_UNSPECIFIED")
    {
        *finish_reason = Some(fr.to_string());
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

// ---------------------------------------------------------------------------
// Browser Loopback OAuth PKCE Engine & Console Key Deep-Links (Option A)
// ---------------------------------------------------------------------------

/// Describes the browser authentication capability of an LLM provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrowserAuthKind {
    /// OpenRouter zero-config OAuth PKCE (`https://openrouter.ai/auth` -> `sk-or-v1-...` API key).
    OpenRouterPkce,
    /// Google OAuth 2.0 Desktop PKCE (`accounts.google.com` -> `access_token` + `refresh_token`).
    /// Requires a non-secret `oauth_client_id` configured on the provider profile.
    GoogleOAuth2Pkce,
    /// Provider uses static API keys from its developer console (opens exact key page in browser).
    ConsoleApiKeyOnly {
        console_url: &'static str,
        label: &'static str,
    },
    /// Local/LAN or unrecognized custom endpoint.
    None,
}

/// Returns the browser authentication mode for a provider profile.
pub fn provider_browser_auth_kind(provider: &LlmProviderConfig) -> BrowserAuthKind {
    let url = provider.base_url.to_ascii_lowercase();
    if url.contains("openrouter.ai") {
        return BrowserAuthKind::OpenRouterPkce;
    }
    if provider.protocol == LlmProtocol::Gemini || url.contains("generativelanguage.googleapis.com")
    {
        return BrowserAuthKind::GoogleOAuth2Pkce;
    }
    if url.contains("api.openai.com") {
        return BrowserAuthKind::ConsoleApiKeyOnly {
            console_url: "https://platform.openai.com/api-keys",
            label: "OpenAI API Keys",
        };
    }
    if provider.protocol == LlmProtocol::Anthropic || url.contains("api.anthropic.com") {
        return BrowserAuthKind::ConsoleApiKeyOnly {
            console_url: "https://console.anthropic.com/settings/keys",
            label: "Anthropic Console Keys",
        };
    }
    if url.contains("groq.com") {
        return BrowserAuthKind::ConsoleApiKeyOnly {
            console_url: "https://console.groq.com/keys",
            label: "Groq API Keys",
        };
    }
    if url.contains("mistral.ai") {
        return BrowserAuthKind::ConsoleApiKeyOnly {
            console_url: "https://console.mistral.ai/api-keys/",
            label: "Mistral API Keys",
        };
    }
    if url.contains("deepseek.com") {
        return BrowserAuthKind::ConsoleApiKeyOnly {
            console_url: "https://platform.deepseek.com/api_keys",
            label: "DeepSeek API Keys",
        };
    }
    BrowserAuthKind::None
}

/// Returns the direct developer console API-key URL for well-known cloud providers.
pub fn provider_console_key_url(provider: &LlmProviderConfig) -> Option<&'static str> {
    let url = provider.base_url.to_ascii_lowercase();
    if url.contains("openrouter.ai") {
        Some("https://openrouter.ai/settings/keys")
    } else if provider.protocol == LlmProtocol::Gemini
        || url.contains("generativelanguage.googleapis.com")
    {
        Some("https://aistudio.google.com/apikey")
    } else if url.contains("api.openai.com") {
        Some("https://platform.openai.com/api-keys")
    } else if provider.protocol == LlmProtocol::Anthropic || url.contains("api.anthropic.com") {
        Some("https://console.anthropic.com/settings/keys")
    } else if url.contains("groq.com") {
        Some("https://console.groq.com/keys")
    } else if url.contains("mistral.ai") {
        Some("https://console.mistral.ai/api-keys/")
    } else if url.contains("deepseek.com") {
        Some("https://platform.deepseek.com/api_keys")
    } else {
        None
    }
}

/// Returns the provider's billing / credits dashboard URL when applicable.
pub fn provider_billing_url(provider: &LlmProviderConfig) -> Option<&'static str> {
    let url = provider.base_url.to_ascii_lowercase();
    if url.contains("openrouter.ai") {
        Some("https://openrouter.ai/credits")
    } else if provider.protocol == LlmProtocol::Gemini
        || url.contains("generativelanguage.googleapis.com")
    {
        Some("https://aistudio.google.com/app/plan_information")
    } else if url.contains("api.openai.com") {
        Some("https://platform.openai.com/settings/organization/billing/overview")
    } else if provider.protocol == LlmProtocol::Anthropic || url.contains("api.anthropic.com") {
        Some("https://console.anthropic.com/settings/billing")
    } else if url.contains("groq.com") {
        Some("https://console.groq.com/settings/billing")
    } else if url.contains("mistral.ai") {
        Some("https://console.mistral.ai/billing")
    } else if url.contains("deepseek.com") {
        Some("https://platform.deepseek.com/top_up")
    } else {
        None
    }
}

/// True for well-known cloud providers whose Protocol and Base URL are fixed, so those fields
/// can stay cleanly tucked inside the `Advanced` disclosure in the Providers modal.
pub fn is_standard_cloud_preset(provider: &LlmProviderConfig) -> bool {
    let url = provider.base_url.to_ascii_lowercase();
    provider.protocol == LlmProtocol::Anthropic
        || provider.protocol == LlmProtocol::Gemini
        || url.contains("api.openai.com")
        || url.contains("openrouter.ai")
        || url.contains("groq.com")
        || url.contains("mistral.ai")
        || url.contains("deepseek.com")
}

/// Plain-English 1-line setup guidance tailored to the selected provider (zero backend jargon).
pub fn provider_setup_guide(provider: &LlmProviderConfig) -> &'static str {
    let url = provider.base_url.to_ascii_lowercase();
    let name = provider.name.to_ascii_lowercase();
    if provider.protocol == LlmProtocol::Ollama {
        if provider.is_local() {
            "Ollama (:11434) runs locally or on LAN with no API key. For LAN hosts, set OLLAMA_HOST=0.0.0.0 and click Test."
        } else {
            "Remote Ollama host — requires Global Online ON. Enter Base URL and click Test."
        }
    } else if url.contains("openrouter.ai") {
        "Turn Global Online ON (top-left), then click Sign in with Browser for 1-click setup or paste an OpenRouter key below."
    } else if provider.protocol == LlmProtocol::Gemini
        || url.contains("generativelanguage.googleapis.com")
    {
        "1. Turn Global Online ON (top-left).  2. Click Get Key in Google AI Studio.  3. Paste below and click Test."
    } else if provider.protocol == LlmProtocol::Anthropic || url.contains("api.anthropic.com") {
        "1. Turn Global Online ON (top-left).  2. Click Get Key in Anthropic Console.  3. Paste your sk-ant- key below and click Test."
    } else if url.contains("api.openai.com") {
        "1. Turn Global Online ON (top-left).  2. Click Get Key in OpenAI Platform.  3. Paste below and click Test."
    } else if provider.is_local() {
        if name.contains("llama") || url.contains(":8080") {
            "llama-server / LocalAI / MLX (:8080/v1) — start with `--host 0.0.0.0` for LAN access, no key required."
        } else if name.contains("lm studio") || url.contains(":1234") {
            "LM Studio (:1234/v1) — enable Local Server in LM Studio (toggle 'Serve on Local Network' for LAN)."
        } else if name.contains("vllm") || url.contains(":8000") {
            "vLLM (:8000/v1) — OpenAI-compatible server; no API key required unless `--api-key` is configured."
        } else if name.contains("jan") || url.contains(":1337") {
            "Jan (:1337/v1) — enable Jan's Local API Server in Settings and click Test."
        } else if name.contains("kobold") || url.contains(":5001") {
            "KoboldCpp (:5001/v1) — launch KoboldCpp with your GGUF model and click Test."
        } else if name.contains("sglang") || url.contains(":30000") {
            "SGLang (:30000/v1) — OpenAI-compatible server; start `sglang.launch_server` and click Test."
        } else if name.contains("tabby") || name.contains("oobabooga") || url.contains(":5000") {
            "TabbyAPI / oobabooga (:5000/v1) — start with `--api` enabled and click Test."
        } else {
            "Local OpenAI-compatible server — start the server on localhost or LAN and click Test."
        }
    } else {
        "Paste your API key below and click Test to verify access and load available models."
    }
}

/// Inspects a pasted API key prefix to catch accidental cross-provider pastes (e.g. pasting an
/// Anthropic `sk-ant-...` key into OpenAI). Returns `Some((suggested_preset_id, display_name))`.
pub fn detect_api_key_provider_mismatch(
    provider: &LlmProviderConfig,
    raw_key: &str,
) -> Option<(&'static str, &'static str)> {
    let key = raw_key.trim().trim_matches(['"', '\'']);
    if key.is_empty() || key.starts_with("env:") {
        return None;
    }
    let url = provider.base_url.to_ascii_lowercase();
    if key.starts_with("sk-ant-") {
        if provider.protocol != LlmProtocol::Anthropic && !url.contains("anthropic.com") {
            return Some(("anthropic", "Anthropic"));
        }
    } else if key.starts_with("sk-or-v1-") {
        if !url.contains("openrouter.ai") {
            return Some(("openrouter", "OpenRouter"));
        }
    } else if key.starts_with("AIza") && key.len() >= 20 {
        if provider.protocol != LlmProtocol::Gemini && !url.contains("googleapis.com") {
            return Some(("gemini", "Google Gemini"));
        }
    } else if key.starts_with("gsk_") {
        if !url.contains("groq.com") {
            return Some(("groq", "Groq"));
        }
    } else if key.starts_with("sk-proj-")
        && !url.contains("api.openai.com")
    {
        return Some(("openai", "OpenAI"));
    }
    None
}

/// One step in the structured 4-step Provider Connection Preflight checklist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderPreflightStep {
    pub label: String,
    /// `Some(true)` = passed, `Some(false)` = failed, `None` = not reached yet.
    pub ok: Option<bool>,
    pub detail: String,
}

/// Human-readable 4-step preflight diagnostic rendered in the Providers modal after Test.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderPreflightReport {
    pub steps: Vec<ProviderPreflightStep>,
    pub needs_online_unlock: bool,
    pub console_url: Option<&'static str>,
    pub billing_url: Option<&'static str>,
    pub local_install_hint: Option<&'static str>,
}

/// Builds a clear 4-step preflight checklist (`Network & Privacy`, `Reachability`,
/// `Credentials & Account`, `Models Ready`) from a provider test outcome.
pub fn build_provider_preflight_report(
    provider: &LlmProviderConfig,
    global_online: bool,
    outcome: Result<usize, &str>,
) -> ProviderPreflightReport {
    let is_local = provider.is_local();
    let console_url = provider_console_key_url(provider);
    let billing_url = provider_billing_url(provider);

    match outcome {
        Ok(model_count) => ProviderPreflightReport {
            steps: vec![
                ProviderPreflightStep {
                    label: "Network & Privacy".into(),
                    ok: Some(true),
                    detail: if is_local {
                        "Local / LAN endpoint allowed".into()
                    } else {
                        "Global Online unlocked".into()
                    },
                },
                ProviderPreflightStep {
                    label: "Server Connection".into(),
                    ok: Some(true),
                    detail: format!("Connected to {}", provider.name),
                },
                ProviderPreflightStep {
                    label: "Credentials & Account".into(),
                    ok: Some(true),
                    detail: if provider.protocol == LlmProtocol::Ollama {
                        "No API key required".into()
                    } else {
                        "Accepted".into()
                    },
                },
                ProviderPreflightStep {
                    label: "Models Ready".into(),
                    ok: Some(model_count > 0),
                    detail: if model_count > 0 {
                        format!(
                            "{model_count} {} ready to chat",
                            if model_count == 1 { "model" } else { "models" }
                        )
                    } else if provider.protocol == LlmProtocol::Ollama {
                        "Connected, but no models installed yet — run `ollama pull gemma4`".into()
                    } else {
                        "Connected, but no usable chat models were returned".into()
                    },
                },
            ],
            needs_online_unlock: false,
            console_url,
            billing_url,
            local_install_hint: None,
        },
        Err(raw_err) => {
            let low = raw_err.to_ascii_lowercase();
            let diag = crate::error_ux::diagnose_error(crate::error_ux::ErrorDomain::Llm, raw_err);

            if !is_local
                && (!global_online
                    || matches!(diag.category, crate::error_ux::ErrorCategory::GlobalOnlineLocked))
            {
                return ProviderPreflightReport {
                    steps: vec![
                        ProviderPreflightStep {
                            label: "Network & Privacy".into(),
                            ok: Some(false),
                            detail: "Global Online is OFF — unlock to reach external providers".into(),
                        },
                        ProviderPreflightStep {
                            label: "Server Connection".into(),
                            ok: None,
                            detail: "Waiting for Global Online unlock".into(),
                        },
                        ProviderPreflightStep {
                            label: "Credentials & Account".into(),
                            ok: None,
                            detail: "Not checked yet".into(),
                        },
                        ProviderPreflightStep {
                            label: "Models Ready".into(),
                            ok: None,
                            detail: "Not checked yet".into(),
                        },
                    ],
                    needs_online_unlock: true,
                    console_url,
                    billing_url,
                    local_install_hint: None,
                };
            }

            let is_auth = matches!(diag.category, crate::error_ux::ErrorCategory::AuthRejected);
            let is_quota = matches!(diag.category, crate::error_ux::ErrorCategory::QuotaExhausted)
                || low.contains("billing")
                || low.contains("credit")
                || low.contains("payment");
            let is_unreachable =
                matches!(diag.category, crate::error_ux::ErrorCategory::HostUnreachable)
                    || low.contains("connection refused")
                    || low.contains("dns error")
                    || low.contains("timed out")
                    || low.contains("connect error");

            if is_unreachable {
                let install_hint = if provider.protocol == LlmProtocol::Ollama && is_local {
                    Some("https://ollama.com/download")
                } else {
                    None
                };
                return ProviderPreflightReport {
                    steps: vec![
                        ProviderPreflightStep {
                            label: "Network & Privacy".into(),
                            ok: Some(true),
                            detail: if is_local { "Local / LAN allowed".into() } else { "Global Online ON".into() },
                        },
                        ProviderPreflightStep {
                            label: "Server Connection".into(),
                            ok: Some(false),
                            detail: if provider.protocol == LlmProtocol::Ollama && is_local {
                                "Ollama isn't responding on localhost:11434 — start Ollama or install it".into()
                            } else {
                                format!("Could not reach {} — check the address or internet connection", provider.base_url)
                            },
                        },
                        ProviderPreflightStep {
                            label: "Credentials & Account".into(),
                            ok: None,
                            detail: "Waiting for server connection".into(),
                        },
                        ProviderPreflightStep {
                            label: "Models Ready".into(),
                            ok: None,
                            detail: "Not checked yet".into(),
                        },
                    ],
                    needs_online_unlock: false,
                    console_url,
                    billing_url,
                    local_install_hint: install_hint,
                };
            }

            if is_auth || is_quota {
                let cred_detail = if is_quota {
                    "Key is valid, but this account needs billing credits or a funded tier".into()
                } else {
                    "API key rejected — check for typos or generate a fresh key".into()
                };
                return ProviderPreflightReport {
                    steps: vec![
                        ProviderPreflightStep {
                            label: "Network & Privacy".into(),
                            ok: Some(true),
                            detail: if is_local { "Local / LAN allowed".into() } else { "Global Online ON".into() },
                        },
                        ProviderPreflightStep {
                            label: "Server Connection".into(),
                            ok: Some(true),
                            detail: format!("Reached {}", provider.name),
                        },
                        ProviderPreflightStep {
                            label: "Credentials & Account".into(),
                            ok: Some(false),
                            detail: cred_detail,
                        },
                        ProviderPreflightStep {
                            label: "Models Ready".into(),
                            ok: None,
                            detail: "Waiting for valid credentials".into(),
                        },
                    ],
                    needs_online_unlock: false,
                    console_url,
                    billing_url,
                    local_install_hint: None,
                };
            }

            ProviderPreflightReport {
                steps: vec![
                    ProviderPreflightStep {
                        label: "Network & Privacy".into(),
                        ok: Some(true),
                        detail: if is_local { "Local / LAN allowed".into() } else { "Global Online ON".into() },
                    },
                    ProviderPreflightStep {
                        label: "Server Connection".into(),
                        ok: Some(false),
                        detail: diag.headline,
                    },
                    ProviderPreflightStep {
                        label: "Credentials & Account".into(),
                        ok: None,
                        detail: diag.hint,
                    },
                    ProviderPreflightStep {
                        label: "Models Ready".into(),
                        ok: None,
                        detail: "Not checked yet".into(),
                    },
                ],
                needs_online_unlock: false,
                console_url,
                billing_url,
                local_install_hint: None,
            }
        }
    }
}

/// Information emitted once the temporary `127.0.0.1:<port>` callback server is listening.
#[derive(Debug, Clone)]
pub struct BrowserAuthStart {
    pub auth_url: String,
    pub callback_port: u16,
}

/// Credential produced by a completed browser OAuth PKCE flow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrowserAuthOutcome {
    /// Persistent user API key (e.g. OpenRouter `sk-or-v1-...`).
    ApiKey(String),
    /// OAuth 2.0 access/refresh tokens with Unix expiry timestamp (e.g. Google Gemini).
    OAuthTokens {
        access_token: String,
        refresh_token: Option<String>,
        expires_at_unix: i64,
    },
}

/// RFC 6234 SHA-256 (zero external crate dependency).
pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[4 * i],
                chunk[4 * i + 1],
                chunk[4 * i + 2],
                chunk[4 * i + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// RFC 4648 base64url encoding without `=` padding (required by RFC 7636 PKCE).
pub fn base64url_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity((input.len() * 4).div_ceil(3));
    let mut i = 0;
    while i + 3 <= input.len() {
        let n = ((input[i] as u32) << 16) | ((input[i + 1] as u32) << 8) | (input[i + 2] as u32);
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(TABLE[((n >> 6) & 63) as usize] as char);
        out.push(TABLE[(n & 63) as usize] as char);
        i += 3;
    }
    let rem = input.len() - i;
    if rem == 1 {
        let n = (input[i] as u32) << 16;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
    } else if rem == 2 {
        let n = ((input[i] as u32) << 16) | ((input[i + 1] as u32) << 8);
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(TABLE[((n >> 6) & 63) as usize] as char);
    }
    out
}

/// Computes the RFC 7636 `S256` PKCE challenge for a given `code_verifier`.
pub fn pkce_challenge_s256(verifier: &str) -> String {
    base64url_encode(&sha256_bytes(verifier.as_bytes()))
}

/// Generates a fresh cryptographically random `(code_verifier, code_challenge)` PKCE S256 pair.
pub fn generate_pkce_pair() -> (String, String) {
    let mut raw = [0u8; 32];
    let u1 = uuid::Uuid::new_v4();
    let u2 = uuid::Uuid::new_v4();
    raw[..16].copy_from_slice(u1.as_bytes());
    raw[16..].copy_from_slice(u2.as_bytes());
    let verifier = base64url_encode(&raw);
    let challenge = pkce_challenge_s256(&verifier);
    (verifier, challenge)
}

fn percent_encode_uri(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn percent_decode_uri(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
                && let Ok(v) = u8::from_str_radix(hex, 16)
            {
                out.push(v);
                i += 3;
                continue;
            }
            out.push(bytes[i]);
            i += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_callback_query(target: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let Some((_, q)) = target.split_once('?') else {
        return map;
    };
    for pair in q.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(percent_decode_uri(k), percent_decode_uri(v));
    }
    map
}

fn callback_html_response(ok: bool, headline: &str, detail: &str) -> String {
    let accent = if ok { "#22c55e" } else { "#ef4444" };
    let body = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Jinr.ai Sign-In</title>\
         <style>body{{margin:0;min-height:100vh;display:flex;align-items:center;justify-content:center;\
         background:#0f172a;color:#e2e8f0;font-family:system-ui,-apple-system,sans-serif;}}\
         .card{{max-width:460px;padding:28px 32px;border-radius:12px;background:#1e293b;\
         border:1px solid #334155;box-shadow:0 12px 32px rgba(0,0,0,.35);}}\
         h1{{margin:0 0 8px;font-size:20px;color:{accent};}}p{{margin:0;color:#cbd5e1;line-height:1.5;}}</style>\
         </head><body><div class=\"card\"><h1>{headline}</h1><p>{detail}</p></div></body></html>"
    );
    let status = if ok { "200 OK" } else { "400 Bad Request" };
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// Waits on an already-bound `127.0.0.1:<port>` loopback listener for `/callback?code=...`.
async fn await_loopback_oauth_code(
    listener: tokio::net::TcpListener,
    expected_state: Option<&str>,
    cancel: Arc<AtomicBool>,
    timeout: Duration,
) -> Result<String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let deadline = Instant::now() + timeout;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(anyhow!("Browser sign-in cancelled"));
        }
        let now = Instant::now();
        if now >= deadline {
            return Err(anyhow!(
                "Browser sign-in timed out — please try again"
            ));
        }
        let slice = Duration::from_millis(250).min(deadline - now);
        let accepted = tokio::time::timeout(slice, listener.accept()).await;
        let Ok(Ok((mut stream, _addr))) = accepted else {
            continue;
        };

        let mut buf = [0u8; 8192];
        let n = match tokio::time::timeout(Duration::from_secs(5), stream.read(&mut buf)).await {
            Ok(Ok(n)) if n > 0 => n,
            _ => continue,
        };
        let req_text = String::from_utf8_lossy(&buf[..n]);
        let first_line = req_text.lines().next().unwrap_or("");
        let target = first_line.split_whitespace().nth(1).unwrap_or("/");
        if !target.starts_with("/callback") {
            let not_found =
                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            let _ = stream.write_all(not_found.as_bytes()).await;
            let _ = stream.shutdown().await;
            continue;
        }
        let params = parse_callback_query(target);
        if let Some(err) = params.get("error") {
            let desc = params
                .get("error_description")
                .map(String::as_str)
                .unwrap_or(err.as_str());
            let resp = callback_html_response(
                false,
                "Sign-In Declined",
                "You can close this browser tab and return to Jinr.ai.",
            );
            let _ = stream.write_all(resp.as_bytes()).await;
            let _ = stream.shutdown().await;
            return Err(anyhow!("Provider sign-in failed: {desc}"));
        }
        if let Some(want_state) = expected_state {
            let got_state = params.get("state").map(String::as_str).unwrap_or("");
            if got_state != want_state {
                let resp = callback_html_response(
                    false,
                    "State Mismatch",
                    "Security check failed. Please retry sign-in from Jinr.ai.",
                );
                let _ = stream.write_all(resp.as_bytes()).await;
                let _ = stream.shutdown().await;
                return Err(anyhow!("OAuth state mismatch — aborting sign-in"));
            }
        }
        let Some(code) = params.get("code").filter(|c| !c.trim().is_empty()) else {
            let resp = callback_html_response(
                false,
                "Missing Authorization Code",
                "No authorization code was returned. You can close this tab.",
            );
            let _ = stream.write_all(resp.as_bytes()).await;
            let _ = stream.shutdown().await;
            return Err(anyhow!("OAuth callback missing `code` parameter"));
        };
        let resp = callback_html_response(
            true,
            "Signed In to Jinr.ai",
            "Authentication complete. You can close this browser tab and return to Jinr.ai.",
        );
        let _ = stream.write_all(resp.as_bytes()).await;
        let _ = stream.shutdown().await;
        return Ok(code.trim().to_string());
    }
}

/// Runs a full Browser Loopback OAuth PKCE flow for supported providers (`OpenRouter` or
/// `Google Gemini` with a configured Desktop OAuth Client ID).
/// Enforces `enforce_global_online_gate` before binding or opening the browser.
pub async fn run_browser_oauth_pkce<F>(
    provider: &LlmProviderConfig,
    client_secret: Option<&str>,
    global_online: bool,
    cancel: Arc<AtomicBool>,
    on_ready: F,
) -> Result<BrowserAuthOutcome>
where
    F: FnOnce(BrowserAuthStart) + Send,
{
    enforce_global_online_gate(&provider.base_url, global_online, &provider.name)?;
    let kind = provider_browser_auth_kind(provider);
    let (verifier, challenge) = generate_pkce_pair();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .context("failed to bind local OAuth callback listener on 127.0.0.1")?;
    let port = listener.local_addr()?.port();
    let redirect_uri = format!("http://127.0.0.1:{port}/callback");

    match kind {
        BrowserAuthKind::OpenRouterPkce => {
            let auth_url = format!(
                "https://openrouter.ai/auth?callback_url={}&code_challenge={}&code_challenge_method=S256",
                percent_encode_uri(&redirect_uri),
                percent_encode_uri(&challenge),
            );
            on_ready(BrowserAuthStart {
                auth_url,
                callback_port: port,
            });
            let code =
                await_loopback_oauth_code(listener, None, cancel, Duration::from_secs(300)).await?;
            let resp = build_http_client(30)
                .post("https://openrouter.ai/api/v1/auth/keys")
                .json(&serde_json::json!({
                    "code": code,
                    "code_verifier": verifier,
                    "code_challenge_method": "S256",
                }))
                .send()
                .await
                .context("failed to exchange OpenRouter auth code")?;
            if !resp.status().is_success() {
                let st = resp.status();
                let body = resp.text().await.unwrap_or_default();
                return Err(anyhow!("OpenRouter key exchange HTTP {st}: {}", body.trim()));
            }
            let val: serde_json::Value = resp.json().await?;
            let key = val
                .get("key")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| anyhow!("OpenRouter response missing `key` field"))?;
            Ok(BrowserAuthOutcome::ApiKey(key.to_string()))
        }
        BrowserAuthKind::GoogleOAuth2Pkce => {
            let client_id = provider
                .oauth_client_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    anyhow!(
                        "Google Gemini OAuth requires a Google Cloud Desktop OAuth Client ID (enter one below, or click Get Key ↗ for an instant AI Studio API key)"
                    )
                })?;
            let state = base64url_encode(uuid::Uuid::new_v4().as_bytes());
            let scope = "https://www.googleapis.com/auth/generative-language.retriever https://www.googleapis.com/auth/cloud-platform";
            let auth_url = format!(
                "https://accounts.google.com/o/oauth2/v2/auth?client_id={}&redirect_uri={}&response_type=code&scope={}&code_challenge={}&code_challenge_method=S256&state={}&access_type=offline&prompt=consent",
                percent_encode_uri(client_id),
                percent_encode_uri(&redirect_uri),
                percent_encode_uri(scope),
                percent_encode_uri(&challenge),
                percent_encode_uri(&state),
            );
            on_ready(BrowserAuthStart {
                auth_url,
                callback_port: port,
            });
            let code = await_loopback_oauth_code(
                listener,
                Some(&state),
                cancel,
                Duration::from_secs(300),
            )
            .await?;

            let mut form: Vec<(&str, String)> = vec![
                ("grant_type", "authorization_code".to_string()),
                ("code", code),
                ("code_verifier", verifier),
                ("redirect_uri", redirect_uri),
                ("client_id", client_id.to_string()),
            ];
            if let Some(cs) = client_secret.map(str::trim).filter(|s| !s.is_empty()) {
                form.push(("client_secret", cs.to_string()));
            }
            let resp = build_http_client(30)
                .post("https://oauth2.googleapis.com/token")
                .form(&form)
                .send()
                .await
                .context("failed to exchange Google OAuth code")?;
            if !resp.status().is_success() {
                let st = resp.status();
                let body = resp.text().await.unwrap_or_default();
                return Err(anyhow!("Google OAuth token exchange HTTP {st}: {}", body.trim()));
            }
            let val: serde_json::Value = resp.json().await?;
            let access_token = val
                .get("access_token")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| anyhow!("Google OAuth response missing `access_token`"))?
                .to_string();
            let refresh_token = val
                .get("refresh_token")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let expires_in = val
                .get("expires_in")
                .and_then(|v| v.as_i64())
                .unwrap_or(3600);
            let expires_at_unix = chrono::Utc::now().timestamp() + expires_in;
            Ok(BrowserAuthOutcome::OAuthTokens {
                access_token,
                refresh_token,
                expires_at_unix,
            })
        }
        BrowserAuthKind::ConsoleApiKeyOnly { label, .. } => Err(anyhow!(
            "{label} uses API keys rather than third-party OAuth — click Get Key ↗ to open the console in your browser"
        )),
        BrowserAuthKind::None => Err(anyhow!(
            "Provider `{}` does not support browser OAuth sign-in",
            provider.name
        )),
    }
}

/// Silently refreshes an expiring Google OAuth 2.0 access token using its stored refresh token.
pub async fn refresh_google_oauth_token(
    client_id: &str,
    client_secret: Option<&str>,
    refresh_token: &str,
    global_online: bool,
) -> Result<(String, Option<String>, i64)> {
    enforce_global_online_gate(
        "https://oauth2.googleapis.com/token",
        global_online,
        "Google OAuth Refresh",
    )?;
    let mut form: Vec<(&str, String)> = vec![
        ("grant_type", "refresh_token".to_string()),
        ("client_id", client_id.trim().to_string()),
        ("refresh_token", refresh_token.trim().to_string()),
    ];
    if let Some(cs) = client_secret.map(str::trim).filter(|s| !s.is_empty()) {
        form.push(("client_secret", cs.to_string()));
    }
    let resp = build_http_client(20)
        .post("https://oauth2.googleapis.com/token")
        .form(&form)
        .send()
        .await
        .context("failed to refresh Google OAuth access token")?;
    if !resp.status().is_success() {
        let st = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(anyhow!("Google OAuth refresh HTTP {st}: {}", body.trim()));
    }
    let val: serde_json::Value = resp.json().await?;
    let access_token = val
        .get("access_token")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("Google OAuth refresh response missing `access_token`"))?
        .to_string();
    let new_refresh = val
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let expires_in = val
        .get("expires_in")
        .and_then(|v| v.as_i64())
        .unwrap_or(3600);
    let expires_at_unix = chrono::Utc::now().timestamp() + expires_in;
    Ok((access_token, new_refresh, expires_at_unix))
}

/// Ensures an OAuth-authenticated provider has a fresh access token before issuing API calls,
/// silently refreshing and persisting back to `0600` `secrets.toml` when within 120s of expiry.
pub async fn ensure_fresh_oauth_credential(
    provider: &LlmProviderConfig,
    secrets_path: Option<&Path>,
    secrets: &SecretsStore,
    global_online: bool,
) -> Option<String> {
    // Explicit static API key takes precedence
    if let Some(raw) = secrets.llm.get(&provider.id)
        && let Some(resolved) = resolve_secret_value(raw)
    {
        return Some(resolved);
    }
    if let Some(rec) = secrets.oauth.get(&provider.id) {
        if rec.is_connected() && !rec.is_expiring_soon(120) {
            return Some(format!("oauth:{}", rec.access_token.trim()));
        }
        if !rec.refresh_token.trim().is_empty()
            && let Some(cid) = provider
                .oauth_client_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        {
            let secret_opt = resolve_secret_value(&rec.client_secret);
            if let Ok((new_tok, new_rt, exp)) = refresh_google_oauth_token(
                cid,
                secret_opt.as_deref(),
                &rec.refresh_token,
                global_online,
            )
            .await
            {
                if let Some(path) = secrets_path {
                    let mut updated = SecretsStore::load_or_default(path);
                    updated.set_oauth_tokens(&provider.id, new_tok.clone(), new_rt, exp);
                    let _ = updated.save_to(path);
                }
                return Some(format!("oauth:{new_tok}"));
            }
        }
        if rec.is_connected() {
            return Some(format!("oauth:{}", rec.access_token.trim()));
        }
    }
    secrets.resolve_llm_api_key(provider)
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

    #[test]
    fn pkce_sha256_matches_rfc7636_test_vector() {
        // Official RFC 7636 Appendix B test vector:
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let expected_challenge = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
        assert_eq!(pkce_challenge_s256(verifier), expected_challenge);

        let (v, c) = generate_pkce_pair();
        assert_eq!(v.len(), 43);
        assert_eq!(pkce_challenge_s256(&v), c);
    }

    #[test]
    fn browser_auth_kind_and_console_links_map_all_providers() {
        assert_eq!(
            provider_browser_auth_kind(&LlmProviderConfig::preset_openrouter()),
            BrowserAuthKind::OpenRouterPkce
        );
        assert_eq!(
            provider_browser_auth_kind(&LlmProviderConfig::preset_gemini()),
            BrowserAuthKind::GoogleOAuth2Pkce
        );
        assert!(matches!(
            provider_browser_auth_kind(&LlmProviderConfig::preset_openai()),
            BrowserAuthKind::ConsoleApiKeyOnly { .. }
        ));
        assert!(matches!(
            provider_browser_auth_kind(&LlmProviderConfig::preset_anthropic()),
            BrowserAuthKind::ConsoleApiKeyOnly { .. }
        ));
        assert_eq!(
            provider_browser_auth_kind(&LlmProviderConfig::preset_ollama(DEFAULT_OLLAMA_URL)),
            BrowserAuthKind::None
        );
        assert_eq!(
            provider_console_key_url(&LlmProviderConfig::preset_openai()),
            Some("https://platform.openai.com/api-keys")
        );
        assert_eq!(
            provider_console_key_url(&LlmProviderConfig::preset_anthropic()),
            Some("https://console.anthropic.com/settings/keys")
        );
        assert_eq!(
            provider_console_key_url(&LlmProviderConfig::preset_gemini()),
            Some("https://aistudio.google.com/apikey")
        );
    }

    #[test]
    fn oauth_token_store_roundtrips_with_0600_and_resolves_bearer_prefix() {
        let dir = std::env::temp_dir().join(format!("jinrai_oauth_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("secrets.toml");

        let mut store = SecretsStore::default();
        store.set_oauth_client_secret("gemini", "g-client-secret");
        store.set_oauth_tokens(
            "gemini",
            "ya29.test-access-token".into(),
            Some("1//refresh-tok".into()),
            chrono::Utc::now().timestamp() + 3600,
        );
        store.save_to(&path).unwrap();

        let reloaded = SecretsStore::load_or_default(&path);
        let gemini = LlmProviderConfig::preset_gemini();
        assert_eq!(
            reloaded.resolve_llm_api_key(&gemini).as_deref(),
            Some("oauth:ya29.test-access-token")
        );
        let rec = reloaded.oauth_record("gemini").unwrap();
        assert!(rec.is_connected());
        assert!(!rec.is_expiring_soon(120));
        assert_eq!(rec.refresh_token, "1//refresh-tok");
        assert_eq!(rec.client_secret, "g-client-secret");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn loopback_callback_server_ignores_favicon_and_captures_code() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let cancel = Arc::new(AtomicBool::new(false));
        let server_task = tokio::spawn(await_loopback_oauth_code(
            listener,
            Some("state-xyz"),
            cancel,
            Duration::from_secs(5),
        ));

        // Browser favicon request should be cleanly ignored with 404
        {
            let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .unwrap();
            s.write_all(b"GET /favicon.ico HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
                .await
                .unwrap();
            let mut resp = String::new();
            let _ = s.read_to_string(&mut resp).await;
            assert!(resp.starts_with("HTTP/1.1 404"));
        }

        // Valid OAuth callback should return 200 HTML confirmation & yield the code
        {
            let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .unwrap();
            s.write_all(
                b"GET /callback?code=AUTH_CODE_99&state=state-xyz HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
            )
            .await
            .unwrap();
            let mut resp = String::new();
            let _ = s.read_to_string(&mut resp).await;
            assert!(resp.starts_with("HTTP/1.1 200 OK"));
            assert!(resp.contains("Signed In to Jinr.ai"));
        }

        let captured = server_task.await.unwrap().unwrap();
        assert_eq!(captured, "AUTH_CODE_99");
    }

    #[test]
    fn comfy_presets_and_per_profile_0600_tokens_preserve_local_setup() {
        let legacy = crate::config::ComfyUiConfig {
            url: "http://192.168.1.42:8188".to_string(),
            ..Default::default()
        };
        let mut providers = ProvidersConfig::default();
        providers.comfy.clear();
        providers.normalize_comfy(&legacy);
        assert_eq!(providers.comfy.len(), 1);
        assert_eq!(providers.comfy[0].id, DEFAULT_LOCAL_COMFY_ID);
        assert_eq!(providers.comfy[0].url, "http://192.168.1.42:8188");
        assert!(providers.comfy[0].is_local());

        let remote = ComfyProviderConfig::preset_remote_bearer();
        providers.comfy.push(remote.clone());
        assert!(!providers.find_comfy_by_id("comfy-remote").unwrap().is_local());
        assert_eq!(
            providers.find_comfy_by_id(DEFAULT_LOCAL_COMFY_ID).unwrap().url,
            "http://192.168.1.42:8188"
        );

        let mut secrets = SecretsStore::default();
        secrets.set_comfy_token("comfy-remote", "remote-bearer-tok");
        assert_eq!(
            secrets.resolve_comfy_profile_token("comfy-remote").as_deref(),
            Some("remote-bearer-tok")
        );
        assert_eq!(secrets.resolve_comfy_profile_token(DEFAULT_LOCAL_COMFY_ID), None);
        assert_eq!(
            remote.build_auth_header(secrets.resolve_comfy_profile_token("comfy-remote").as_deref()),
            Some(("Authorization".to_string(), "Bearer remote-bearer-tok".to_string()))
        );
    }

    #[test]
    fn filters_non_chat_models_ranks_gemini_flash_first_and_detects_limit_zero() {
        assert!(is_chat_capable_gemini_model("gemini-2.5-flash", "Fast general model"));
        assert!(!is_chat_capable_gemini_model("gemini-2.5-flash-tts", "TTS"));
        assert!(!is_chat_capable_gemini_model("deep-research-pro-preview-12-2025", "Research"));
        assert!(!is_chat_capable_gemini_model("gemini-2.0-flash-exp", "Experimental"));
        assert!(!is_chat_capable_gemini_model("gemini-2.0-flash", "Retired 2.0"));
        assert!(!is_chat_capable_gemini_model("gemini-2.5-flash-preview-05-20", "Dated preview"));
        assert!(!is_chat_capable_gemini_model("gemini-flash-latest", "Duplicate alias"));
        assert!(!is_chat_capable_gemini_model("gemini-1.0-pro", "Deprecated legacy model"));
        assert!(is_chat_capable_gemini_model("gemini-3-flash-preview", "Next-gen preview"));

        let mut names = vec![
            "gemma-3-27b-it".to_string(),
            "gemini-2.5-pro".to_string(),
            "gemini-3-flash-preview".to_string(),
            "gemini-2.5-flash".to_string(),
            "gemini-2.5-flash-lite".to_string(),
        ];
        names.sort_by_key(|n| gemini_model_sort_key(n));
        assert_eq!(names[0], "gemini-2.5-flash");
        assert_eq!(names[1], "gemini-2.5-flash-lite");
        assert_eq!(names[2], "gemini-2.5-pro");

        assert!(is_chat_capable_openai_model("gpt-4.1"));
        assert!(!is_chat_capable_openai_model("gpt-4o-2024-08-06"));
        assert!(!is_chat_capable_openai_model("gpt-3.5-turbo"));
        assert!(!is_chat_capable_openai_model("whisper-1"));
        assert!(!is_chat_capable_openai_model("text-embedding-3-large"));
        assert!(!is_chat_capable_openai_model("dall-e-3"));

        // Auth errors (401) must never be misclassified as model-level unavailability
        let (_, auth_unavail) = format_provider_http_error(
            "Google Gemini",
            "gemini-2.5-flash",
            401,
            r#"{"error":{"code":401,"message":"API key not valid"}}"#,
        );
        assert!(!auth_unavail);

        // Key fingerprint is stable, 16 hex chars, and distinguishes keys
        let fp1 = api_key_fingerprint(Some("key-free-tier"));
        let fp2 = api_key_fingerprint(Some("key-paid-tier"));
        assert_eq!(fp1.len(), 16);
        assert_ne!(fp1, fp2);
        assert_eq!(api_key_fingerprint(None), "anon");

        let google_429 = r#"{"error":{"code":429,"message":"Quota exceeded for metric: generativelanguage.googleapis.com/generate_content_free_tier_requests, limit: 0","status":"RESOURCE_EXHAUSTED"}}"#;
        let (msg, unavail) = format_provider_http_error("Google Gemini", "gemini-2.5-pro", 429, google_429);
        assert!(unavail);
        assert!(is_unusable_model_error(&msg));
        assert!(msg.contains("limit: 0"));
    }

    #[test]
    fn key_prefix_mismatch_and_4_step_preflight_report_work() {
        let openai = LlmProviderConfig::preset_openai();
        let anthropic = LlmProviderConfig::preset_anthropic();
        let gemini = LlmProviderConfig::preset_gemini();
        let openrouter = LlmProviderConfig::preset_openrouter();
        let ollama = LlmProviderConfig::preset_ollama("http://127.0.0.1:11434");

        assert!(is_standard_cloud_preset(&openai));
        assert!(is_standard_cloud_preset(&anthropic));
        assert!(is_standard_cloud_preset(&gemini));
        assert!(is_standard_cloud_preset(&openrouter));
        assert!(!is_standard_cloud_preset(&ollama));

        // Detect cross-provider key pastes (including surrounding quotes/spaces)
        assert_eq!(
            detect_api_key_provider_mismatch(&openai, "  \"sk-ant-api03-abcdef\" "),
            Some(("anthropic", "Anthropic"))
        );
        assert_eq!(
            detect_api_key_provider_mismatch(&anthropic, "AIzaSyD1234567890abcdefghijk"),
            Some(("gemini", "Google Gemini"))
        );
        assert_eq!(
            detect_api_key_provider_mismatch(&openai, "sk-or-v1-123456"),
            Some(("openrouter", "OpenRouter"))
        );
        assert_eq!(
            detect_api_key_provider_mismatch(&gemini, "sk-proj-123456"),
            Some(("openai", "OpenAI"))
        );
        // Matching keys and env: references produce no warning
        assert_eq!(detect_api_key_provider_mismatch(&anthropic, "sk-ant-api03-ok"), None);
        assert_eq!(detect_api_key_provider_mismatch(&openai, "env:OPENAI_API_KEY"), None);

        // Preflight reports cover Online lock, auth failure, quota, local Ollama down, and success
        let locked = build_provider_preflight_report(&anthropic, false, Err("Global Online is OFF"));
        assert!(locked.needs_online_unlock);
        assert_eq!(locked.steps.len(), 4);
        assert_eq!(locked.steps[0].ok, Some(false));

        let auth_err = build_provider_preflight_report(&anthropic, true, Err("HTTP 401 Unauthorized"));
        assert!(!auth_err.needs_online_unlock);
        assert_eq!(auth_err.steps[2].ok, Some(false));
        assert!(auth_err.console_url.is_some());
        assert!(auth_err.billing_url.is_some());

        let ollama_down = build_provider_preflight_report(
            &ollama,
            false,
            Err("error sending request: connection refused"),
        );
        assert_eq!(ollama_down.steps[1].ok, Some(false));
        assert_eq!(ollama_down.local_install_hint, Some("https://ollama.com/download"));

        let ok = build_provider_preflight_report(&gemini, true, Ok(8));
        assert!(ok.steps.iter().all(|s| s.ok == Some(true)));
    }

    #[test]
    fn provider_reorder_default_pin_presets_url_host_swap_and_fingerprinting_work() {
        let mut cfg = ProvidersConfig::default();
        cfg.llm.clear();
        cfg.comfy.clear();
        cfg.llm.push(LlmProviderConfig::preset_ollama("http://127.0.0.1:11434"));
        cfg.llm.push(LlmProviderConfig::preset_llama_server());
        cfg.llm.push(LlmProviderConfig::preset_lmstudio());
        cfg.default_llm_id = "ollama-local".to_string();

        // Reorder bounds + swap
        assert!(!cfg.move_llm_provider("ollama-local", -1));
        assert!(cfg.move_llm_provider("lmstudio", -1));
        assert_eq!(cfg.llm[1].id, "lmstudio");
        assert!(cfg.move_llm_provider("lmstudio", -1));
        assert_eq!(cfg.llm[0].id, "lmstudio");
        assert!(cfg.set_default_llm_provider("llama-server"));
        assert_eq!(cfg.default_llm_id, "llama-server");
        assert!(!cfg.set_default_llm_provider("nonexistent"));

        // ComfyUI reorder + default
        cfg.comfy.push(ComfyProviderConfig::preset_local("http://127.0.0.1:8188"));
        let mut lan_comfy = ComfyProviderConfig::preset_local("http://192.168.1.50:8188");
        lan_comfy.id = "comfy-lan".to_string();
        lan_comfy.name = "ComfyUI LAN".to_string();
        cfg.comfy.push(lan_comfy);
        assert!(cfg.move_comfy_provider("comfy-lan", -1));
        assert_eq!(cfg.comfy[0].id, "comfy-lan");
        assert!(cfg.set_default_comfy_provider("comfy-lan"));
        assert_eq!(cfg.default_comfy_id, "comfy-lan");

        // Expanded local server preset catalog
        let cat = LlmProviderConfig::preset_catalog("http://127.0.0.1:11434");
        assert!(cat.iter().any(|(_, p)| p.id == "llama-server" && p.base_url == "http://127.0.0.1:8080/v1"));
        assert!(cat.iter().any(|(_, p)| p.id == "lmstudio" && p.base_url == "http://127.0.0.1:1234/v1"));
        assert!(cat.iter().any(|(_, p)| p.id == "vllm" && p.base_url == "http://127.0.0.1:8000/v1"));
        assert!(cat.iter().any(|(_, p)| p.id == "jan" && p.base_url == "http://127.0.0.1:1337/v1"));
        assert!(cat.iter().any(|(_, p)| p.id == "koboldcpp" && p.base_url == "http://127.0.0.1:5001/v1"));
        assert!(cat.iter().any(|(_, p)| p.id == "sglang" && p.base_url == "http://127.0.0.1:30000/v1"));

        // Host swap preserves port and /v1 path
        assert_eq!(
            replace_url_host_preserving_port_path("http://127.0.0.1:8080/v1", "192.168.1."),
            "http://192.168.1.:8080/v1"
        );
        assert_eq!(
            replace_url_host_preserving_port_path("http://192.168.1.50:11434", "127.0.0.1"),
            "http://127.0.0.1:11434"
        );
        assert_eq!(
            replace_url_host_preserving_port_path("http://127.0.0.1:8188", "10.0.0.25"),
            "http://10.0.0.25:8188"
        );

        // LocalSubnetInfo validation (private & Tailscale accepted; public rejected)
        let sub = LocalSubnetInfo::from_ipv4(Ipv4Addr::new(192, 168, 42, 17)).unwrap();
        assert_eq!(sub.prefix, "192.168.42.");
        assert_eq!(sub.cidr, "192.168.42.0/24");
        assert!(LocalSubnetInfo::from_ipv4(Ipv4Addr::new(100, 88, 1, 5)).is_some());
        assert!(LocalSubnetInfo::from_ipv4(Ipv4Addr::new(8, 8, 8, 8)).is_none());

        // Live local HTTP fingerprint for llama-server (`/v1/models` + Server: llama.cpp)
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            use std::io::{Read, Write};
            if let Ok((mut s, _)) = listener.accept() {
                let mut buf = [0u8; 1024];
                let _ = s.read(&mut buf);
                let body = r#"{"object":"list","data":[{"id":"qwen3-32b.gguf"}]}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nServer: llama.cpp\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = s.write_all(resp.as_bytes());
            }
        });
        let rt = tokio::runtime::Runtime::new().unwrap();
        let found = rt
            .block_on(fingerprint_local_server("127.0.0.1", port, DiscoveryTargetKind::Llm))
            .expect("llama.cpp server must be fingerprinted cleanly");
        assert_eq!(found.server_kind, "llama-server");
        assert_eq!(found.protocol, LlmProtocol::OpenAiCompatible);
        assert_eq!(found.base_url, format!("http://127.0.0.1:{port}/v1"));
        assert_eq!(found.model_count, Some(1));
        assert_eq!(found.sample_model.as_deref(), Some("qwen3-32b.gguf"));
    }

    #[test]
    fn stream_gemini_completes_on_keepalive_finish_reason_and_cancels_promptly() {
        // 1. Mock Gemini SSE server that sends `finishReason: "STOP"` and intentionally keeps
        //    the TCP connection open for 15s (simulating keep-alive / macOS proxy behavior).
        //    `stream_gemini` must complete within ~2.5s instead of hanging!
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            use std::io::{Read, Write};
            if let Ok((mut s, _)) = listener.accept() {
                let mut buf = [0u8; 4096];
                let _ = s.read(&mut buf);
                let chunk1 = "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"Thinking...\",\"thought\":true}]}}]}\r\n\r\n";
                let chunk2 = "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"Hello from Gemini!\"}]},\"finishReason\":\"STOP\"}],\"usageMetadata\":{\"promptTokenCount\":12,\"candidatesTokenCount\":4}}\r\n\r\n";
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{}\r\n{:x}\r\n{}\r\n",
                    chunk1.len(),
                    chunk1,
                    chunk2.len(),
                    chunk2
                );
                let _ = s.write_all(resp.as_bytes());
                let _ = s.flush();
                // Intentionally hold socket open without sending `0\r\n\r\n` or FIN!
                std::thread::sleep(Duration::from_secs(10));
            }
        });

        let prov = LlmProviderConfig {
            id: "gemini".to_string(),
            name: "Google Gemini".to_string(),
            protocol: LlmProtocol::Gemini,
            base_url: format!("http://127.0.0.1:{port}"),
            enabled: true,
            oauth_client_id: None,
            timeout_secs: None,
        };
        let rt = tokio::runtime::Runtime::new().unwrap();
        let (tx, mut rx) = mpsc::unbounded_channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let t0 = Instant::now();
        rt.block_on(stream_provider_chat(
            &prov,
            Some("AIzaFakeKey1234567890"),
            true,
            "gemini-2.5-flash".to_string(),
            vec![ChatMessage::text("user", "Hi")],
            Some(true),
            ChatOptions::default(),
            cancel,
            tx,
        ));
        assert!(
            t0.elapsed() < Duration::from_secs(4),
            "stream_gemini must finish promptly after finishReason even when TCP stays open ({:?})",
            t0.elapsed()
        );
        let mut thinking = String::new();
        let mut content = String::new();
        let mut done = false;
        while let Ok(d) = rx.try_recv() {
            match d {
                StreamDelta::Thinking(t) => thinking.push_str(&t),
                StreamDelta::Content(c) => content.push_str(&c),
                StreamDelta::Done { .. } => done = true,
                StreamDelta::Error(e) => panic!("unexpected Gemini error: {e}"),
                StreamDelta::Cancelled => panic!("unexpected cancel"),
            }
        }
        assert!(done);
        assert_eq!(thinking, "Thinking...");
        assert_eq!(content, "Hello from Gemini!");

        // 2. Inline SSE error & cancellation while waiting for first byte
        let mut pt = None;
        let mut et = None;
        let errs = parse_gemini_sse_data(
            r#"{"error":{"code":500,"message":"Internal backend error"}}"#,
            &mut pt,
            &mut et,
        );
        assert!(matches!(errs.first(), Some(StreamDelta::Error(m)) if m.contains("Internal backend error")));

        let stall_listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let stall_port = stall_listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            use std::io::Read;
            if let Ok((mut s, _)) = stall_listener.accept() {
                let mut buf = [0u8; 4096];
                let _ = s.read(&mut buf);
                std::thread::sleep(Duration::from_secs(10));
            }
        });
        let stall_prov = LlmProviderConfig {
            base_url: format!("http://127.0.0.1:{stall_port}"),
            ..prov
        };
        let (tx2, mut rx2) = mpsc::unbounded_channel();
        let cancel2 = Arc::new(AtomicBool::new(false));
        let cancel2_bg = cancel2.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(120));
            cancel2_bg.store(true, Ordering::SeqCst);
        });
        let t1 = Instant::now();
        rt.block_on(stream_provider_chat(
            &stall_prov,
            Some("AIzaFakeKey1234567890"),
            true,
            "gemini-2.5-flash".to_string(),
            vec![ChatMessage::text("user", "Hi")],
            Some(false),
            ChatOptions::default(),
            cancel2,
            tx2,
        ));
        assert!(
            t1.elapsed() < Duration::from_secs(2),
            "cancelling stalled Gemini request must return immediately ({:?})",
            t1.elapsed()
        );
        assert!(matches!(rx2.try_recv(), Ok(StreamDelta::Cancelled)));
    }

    #[test]
    fn per_provider_timeout_parsing_defaults_unlimited_and_toml_roundtrip() {
        // Parsing
        assert_eq!(LlmProviderConfig::parse_timeout_input(""), Ok(None));
        assert_eq!(LlmProviderConfig::parse_timeout_input("auto"), Ok(None));
        assert_eq!(LlmProviderConfig::parse_timeout_input("0"), Ok(Some(0)));
        assert_eq!(LlmProviderConfig::parse_timeout_input("unlimited"), Ok(Some(0)));
        assert_eq!(LlmProviderConfig::parse_timeout_input("300"), Ok(Some(300)));
        assert_eq!(LlmProviderConfig::parse_timeout_input("45s"), Ok(Some(45)));
        assert_eq!(LlmProviderConfig::parse_timeout_input("2"), Ok(Some(5)));
        assert!(LlmProviderConfig::parse_timeout_input("nope").is_err());

        // Local vs Cloud Auto defaults
        let local = LlmProviderConfig::preset_ollama(DEFAULT_OLLAMA_URL);
        assert_eq!(local.effective_timeout_secs(), Some(180));
        assert_eq!(local.stream_chunk_timeout(), Some(Duration::from_secs(180)));
        assert_eq!(local.metadata_timeout(), Some(Duration::from_secs(20)));

        let mut cloud = LlmProviderConfig::preset_gemini();
        assert_eq!(cloud.effective_timeout_secs(), Some(120));
        assert_eq!(cloud.stream_chunk_timeout(), Some(Duration::from_secs(120)));

        // Custom explicit timeout applies to both stream chunks AND metadata calls
        cloud.timeout_secs = Some(420);
        assert_eq!(cloud.effective_timeout_secs(), Some(420));
        assert_eq!(cloud.metadata_timeout(), Some(Duration::from_secs(420)));
        assert_eq!(cloud.connect_timeout(), Duration::from_secs(60));
        assert_eq!(cloud.timeout_display_label(), "420s");

        // Unlimited (0) disables stream and metadata timeouts
        cloud.timeout_secs = Some(0);
        assert_eq!(cloud.effective_timeout_secs(), None);
        assert_eq!(cloud.stream_chunk_timeout(), None);
        assert_eq!(cloud.metadata_timeout(), None);
        assert_eq!(cloud.timeout_display_label(), "unlimited");

        // ComfyUI defaults, custom, and unlimited
        let mut comfy = ComfyProviderConfig::preset_local("http://127.0.0.1:8188");
        assert_eq!(comfy.effective_render_timeout(), Some(Duration::from_secs(600)));
        assert_eq!(ComfyProviderConfig::parse_timeout_input("5"), Ok(Some(10)));
        comfy.timeout_secs = Some(1800);
        assert_eq!(comfy.effective_render_timeout(), Some(Duration::from_secs(1800)));
        comfy.timeout_secs = Some(0);
        assert_eq!(comfy.effective_render_timeout(), None);

        // TOML roundtrip
        let toml_s = toml::to_string(&cloud).unwrap();
        assert!(toml_s.contains("timeout_secs = 0"));
        let decoded: LlmProviderConfig = toml::from_str(&toml_s).unwrap();
        assert_eq!(decoded.timeout_secs, Some(0));

        let auto_toml = toml::to_string(&local).unwrap();
        assert!(!auto_toml.contains("timeout_secs"));
    }
}
