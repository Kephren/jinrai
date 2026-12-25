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
            oauth_client_id: None,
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
        }
    }

    pub fn preset_vllm() -> Self {
        Self {
            id: "vllm".to_string(),
            name: "vLLM / llama.cpp".to_string(),
            protocol: LlmProtocol::OpenAiCompatible,
            base_url: "http://127.0.0.1:8000/v1".to_string(),
            enabled: true,
            oauth_client_id: None,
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
}

impl Default for ComfyProviderConfig {
    fn default() -> Self {
        Self::preset_local("http://127.0.0.1:8188")
    }
}

impl ComfyProviderConfig {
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
    /// Completely independent from per-session `Search` (`/web`, `/pic`).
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
    let client = build_http_client(12);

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
            let client = OllamaClient::new(provider.base_url.clone())?;
            client.list_models().await
        }
        LlmProtocol::OpenAiCompatible => {
            let base = normalized_openai_v1_base(&provider.base_url);
            let url = format!("{base}/models");
            let mut req = build_http_client(20).get(&url);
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
                        .filter_map(|m| m.get("id").and_then(|id| id.as_str()))
                        .filter(|id| !is_official_openai || is_chat_capable_openai_model(id))
                        .map(|id| OllamaModelInfo {
                            name: id.to_string(),
                            size_bytes: 0,
                            parameter_size: None,
                            quantization_level: None,
                            is_cloud: !provider.is_local(),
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
                            is_cloud: true,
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
            let mut req = build_http_client(20).get(&url);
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

    let mut req = build_http_client(300).post(&url).json(&payload);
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
    let payload = crate::provider_adapters::AnthropicAdapter::build_messages_payload(
        &model,
        &messages,
        think,
        &options,
    );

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
    let mut req = build_http_client(300).post(&url).json(&payload);
    if let Some(bearer) = key.strip_prefix("oauth:") {
        req = req.bearer_auth(bearer);
    } else {
        req = req.header("x-goog-api-key", key);
    }
    let resp = match req.send().await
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
}
