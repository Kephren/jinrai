//! Phase 1.1B: Shared Multi-Protocol Semantic Embeddings Engine.
//!
//! Powers both:
//! - **Reverse Dictionary Tier 3** (`lexicon.db` curated headword gloss embeddings)
//! - **Opt-In Workspace Concept Search** (`jinrai.db` workspace chunk embeddings)
//!
//! Supports local **Ollama** (`/api/embed` with `/api/embeddings` fallback), **OpenAI-Compatible**
//! (`/v1/embeddings`), and **Google Gemini** (`:batchEmbedContents`), strictly enforcing Jinr.ai's
//! `Global Online` privacy gate for all non-local/non-LAN endpoints.

use anyhow::{Context, Result, anyhow};
use serde::{Deserialize, Serialize};
use std::time::Duration;

use crate::providers::{LlmProtocol, LlmProviderConfig, enforce_global_online_gate};

/// Recommended embedding model presets per protocol (shown in Settings/Providers UI).
pub const OLLAMA_EMBED_PRESETS: &[&str] = &[
    "nomic-embed-text",
    "embeddinggemma",
    "mxbai-embed-large",
    "bge-m3",
    "all-minilm",
    "snowflake-arctic-embed",
];

pub const OPENAI_EMBED_PRESETS: &[&str] = &[
    "text-embedding-3-small",
    "text-embedding-3-large",
];

pub const GEMINI_EMBED_PRESETS: &[&str] = &[
    "gemini-embedding-001",
];

/// Persistent `[embeddings]` configuration stored in `config.toml`.
/// Strictly opt-in (`enabled = false` by default) so idle RAM/VRAM/network stays 0.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct EmbeddingsConfig {
    /// Master opt-in switch for Semantic Search (Lexicon Tier 3 + Workspace Concept Search).
    pub enabled: bool,
    /// Optional provider profile ID from `[providers]`. Empty = auto-pick local Ollama or active LLM provider.
    pub provider_id: String,
    /// Optional embedding model name. Empty = auto-pick protocol default (e.g. `nomic-embed-text`).
    pub model: String,
    /// Enable meaning-based Workspace Concept Search inside `Ctrl+Shift+F` Global Search.
    pub workspace_search_enabled: bool,
    /// Enable meaning-based Reverse Dictionary Tier 3 inside `Alt+L` Lexicon.
    pub lexicon_semantic_enabled: bool,
}

impl Default for EmbeddingsConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            provider_id: String::new(),
            model: String::new(),
            workspace_search_enabled: true,
            lexicon_semantic_enabled: true,
        }
    }
}

/// Returns the default embedding model name for a supported protocol.
pub fn default_embedding_model_for_protocol(protocol: LlmProtocol) -> &'static str {
    match protocol {
        LlmProtocol::Ollama => "nomic-embed-text",
        LlmProtocol::OpenAiCompatible => "text-embedding-3-small",
        LlmProtocol::Gemini => "gemini-embedding-001",
        LlmProtocol::Anthropic => "",
    }
}

/// Returns recommended preset models for a given protocol.
pub fn embedding_presets_for_protocol(protocol: LlmProtocol) -> &'static [&'static str] {
    match protocol {
        LlmProtocol::Ollama => OLLAMA_EMBED_PRESETS,
        LlmProtocol::OpenAiCompatible => OPENAI_EMBED_PRESETS,
        LlmProtocol::Gemini => GEMINI_EMBED_PRESETS,
        LlmProtocol::Anthropic => &[],
    }
}

/// Returns true if a model identifier looks like a dedicated embedding model.
pub fn is_known_embedding_model(name: &str) -> bool {
    let low = name.trim().to_ascii_lowercase();
    if low.is_empty() {
        return false;
    }
    low.contains("embed")
        || low.starts_with("bge-")
        || low.starts_with("all-minilm")
        || low.starts_with("e5-")
        || low.starts_with("gte-")
        || low.contains("nomic-embed")
        || low.contains("mxbai-embed")
        || low.contains("arctic-embed")
}

/// Builds a stable cache key separating embeddings across different protocols/models.
/// Normalizes trailing `:latest` so `nomic-embed-text` and `nomic-embed-text:latest` share one cache.
pub fn embedding_model_key(protocol: LlmProtocol, model: &str) -> String {
    let proto = match protocol {
        LlmProtocol::Ollama => "ollama",
        LlmProtocol::OpenAiCompatible => "openai",
        LlmProtocol::Gemini => "gemini",
        LlmProtocol::Anthropic => "anthropic",
    };
    let low = model.trim().to_ascii_lowercase();
    let clean = low.strip_suffix(":latest").unwrap_or(&low);
    format!("{proto}:{clean}")
}

/// Resolves the effective `(LlmProviderConfig, model_name)` for embeddings given user config,
/// configured providers, and optionally installed local model names.
pub fn resolve_embedding_target(
    cfg: &EmbeddingsConfig,
    providers: &[LlmProviderConfig],
    active_provider_id: &str,
    installed_ollama_models: &[String],
) -> Option<(LlmProviderConfig, String)> {
    // 1. Explicit provider_id from `[embeddings]`
    let provider = if !cfg.provider_id.trim().is_empty() {
        providers
            .iter()
            .find(|p| p.id == cfg.provider_id && p.enabled && p.protocol != LlmProtocol::Anthropic)
            .cloned()
    } else {
        // 2. Auto: prefer stable local Ollama FIRST so switching Chat providers in the top bar
        //    (e.g. Ollama -> Gemini -> Claude) never invalidates your cached local index!
        providers
            .iter()
            .find(|p| p.enabled && p.protocol == LlmProtocol::Ollama)
            .or_else(|| {
                providers
                    .iter()
                    .find(|p| p.id == active_provider_id && p.enabled && p.protocol != LlmProtocol::Anthropic)
            })
            .or_else(|| {
                providers
                    .iter()
                    .find(|p| p.enabled && p.protocol != LlmProtocol::Anthropic)
            })
            .cloned()
    }?;

    // Determine model name
    let model = if !cfg.model.trim().is_empty() {
        cfg.model.trim().to_string()
    } else if provider.protocol == LlmProtocol::Ollama {
        // Auto-detect an installed embedding model in Ollama if present
        installed_ollama_models
            .iter()
            .find(|m| is_known_embedding_model(m))
            .cloned()
            .unwrap_or_else(|| default_embedding_model_for_protocol(LlmProtocol::Ollama).to_string())
    } else {
        default_embedding_model_for_protocol(provider.protocol).to_string()
    };

    if model.is_empty() {
        return None;
    }
    Some((provider, model))
}

/// L2-normalizes a float embedding and scalar-quantizes each dimension to signed `i8` stored as
/// `u8` bytes (`-127..=127` in two's complement).
///
/// Storage is 4x smaller than `f32` (768 dims = 768 bytes) with >99.3% cosine fidelity, and
/// cosine similarity reduces to a pure integer dot product.
pub fn quantize_l2_normalized(vec: &[f32]) -> Option<Vec<u8>> {
    if vec.is_empty() {
        return None;
    }
    let norm_sq: f64 = vec
        .iter()
        .map(|&v| {
            let f = if v.is_finite() { v as f64 } else { 0.0 };
            f * f
        })
        .sum();
    if norm_sq <= 1e-18 {
        return None;
    }
    let inv_norm = 127.0 / norm_sq.sqrt();
    let mut out = Vec::with_capacity(vec.len());
    for &v in vec {
        let f = if v.is_finite() { v as f64 } else { 0.0 };
        let q = (f * inv_norm).round().clamp(-127.0, 127.0) as i8;
        out.push(q as u8);
    }
    Some(out)
}

/// Computes fast cosine similarity in `[-1.0, 1.0]` between two L2-normalized `q8` vectors.
/// Returns `0.0` safely on empty or mismatched dimensions.
#[inline]
pub fn cosine_similarity_q8(a: &[u8], b: &[u8]) -> f32 {
    if a.is_empty() || a.len() != b.len() {
        return 0.0;
    }
    let mut dot: i64 = 0;
    let mut na: i64 = 0;
    let mut nb: i64 = 0;
    for (&xa, &xb) in a.iter().zip(b.iter()) {
        let ia = xa as i8 as i64;
        let ib = xb as i8 as i64;
        dot += ia * ib;
        na += ia * ia;
        nb += ib * ib;
    }
    if na == 0 || nb == 0 {
        return 0.0;
    }
    let denom = (na as f64).sqrt() * (nb as f64).sqrt();
    if denom <= 0.0 {
        return 0.0;
    }
    (dot as f64 / denom).clamp(-1.0, 1.0) as f32
}

/// Computes exact cosine similarity between two `f32` vectors.
pub fn cosine_similarity_f32(a: &[f32], b: &[f32]) -> f32 {
    if a.is_empty() || a.len() != b.len() {
        return 0.0;
    }
    let mut dot = 0.0_f64;
    let mut na = 0.0_f64;
    let mut nb = 0.0_f64;
    for (&xa, &xb) in a.iter().zip(b.iter()) {
        let fa = if xa.is_finite() { xa as f64 } else { 0.0 };
        let fb = if xb.is_finite() { xb as f64 } else { 0.0 };
        dot += fa * fb;
        na += fa * fa;
        nb += fb * fb;
    }
    let denom = na.sqrt() * nb.sqrt();
    if denom <= 1e-18 {
        0.0
    } else {
        (dot / denom).clamp(-1.0, 1.0) as f32
    }
}

/// Requests embeddings for a batch of input texts from any supported provider protocol
/// (Ollama, OpenAI-Compatible, or Google Gemini), enforcing the `Global Online` gate.
pub async fn embed_texts(
    provider: &LlmProviderConfig,
    api_key: Option<&str>,
    model: &str,
    texts: &[String],
    global_online: bool,
) -> Result<Vec<Vec<f32>>> {
    if texts.is_empty() {
        return Ok(Vec::new());
    }
    let model = model.trim();
    if model.is_empty() {
        return Err(anyhow!("No embedding model configured"));
    }
    if provider.protocol == LlmProtocol::Anthropic {
        return Err(anyhow!(
            "Anthropic does not provide an embeddings API — pick Ollama (local), OpenAI-Compatible, or Google Gemini"
        ));
    }
    enforce_global_online_gate(&provider.base_url, global_online, &provider.name)?;

    let timeout_secs = match provider.timeout_secs {
        Some(0) => 300,
        Some(s) => s.clamp(10, 300),
        None => 60,
    };
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .context("failed to initialize HTTP client for embeddings")?;

    match provider.protocol {
        LlmProtocol::Ollama => embed_ollama(&client, &provider.base_url, api_key, model, texts).await,
        LlmProtocol::OpenAiCompatible => {
            embed_openai_compatible(&client, &provider.base_url, api_key, model, texts).await
        }
        LlmProtocol::Gemini => embed_gemini(&client, &provider.base_url, api_key, model, texts).await,
        LlmProtocol::Anthropic => unreachable!(),
    }
}

async fn embed_ollama(
    client: &reqwest::Client,
    base_url: &str,
    api_key: Option<&str>,
    model: &str,
    texts: &[String],
) -> Result<Vec<Vec<f32>>> {
    let base = base_url.trim_end_matches('/');
    let url = format!("{base}/api/embed");
    let mut req = client.post(&url).json(&serde_json::json!({
        "model": model,
        "input": texts,
    }));
    if let Some(k) = api_key.map(str::trim).filter(|k| !k.is_empty()) {
        req = req.bearer_auth(k);
    }
    let resp = req
        .send()
        .await
        .with_context(|| format!("failed to reach Ollama embeddings at {url}"))?;

    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        let body_low = body.to_ascii_lowercase();
        let is_missing_model = body_low.contains("model") && body_low.contains("not found");

        // Only fall back to legacy `/api/embeddings` when `/api/embed` route itself returned 404
        // (older Ollama servers), NEVER when the 404 is simply "model X not found"!
        if status.as_u16() == 404 && !is_missing_model {
            let mut out = Vec::with_capacity(texts.len());
            let legacy_url = format!("{base}/api/embeddings");
            for text in texts {
                let mut lreq = client.post(&legacy_url).json(&serde_json::json!({
                    "model": model,
                    "prompt": text,
                }));
                if let Some(k) = api_key.map(str::trim).filter(|k| !k.is_empty()) {
                    lreq = lreq.bearer_auth(k);
                }
                let lresp = lreq.send().await.with_context(|| {
                    format!("failed to reach Ollama legacy embeddings at {legacy_url}")
                })?;
                if !lresp.status().is_success() {
                    let lst = lresp.status();
                    let lbody = lresp.text().await.unwrap_or_default();
                    let llow = lbody.to_ascii_lowercase();
                    if lst.as_u16() == 404 && llow.contains("model") && llow.contains("not found") {
                        return Err(anyhow!(
                            "Model `{model}` is not installed in Ollama — click Pull Model or run `ollama pull {model}`"
                        ));
                    }
                    return Err(anyhow!(
                        "Ollama embedding error (HTTP {lst}) for `{model}`: {}",
                        extract_http_error_summary(&lbody)
                    ));
                }
                let val: serde_json::Value = lresp
                    .json()
                    .await
                    .context("invalid Ollama legacy embedding JSON")?;
                let vec = parse_f32_array(val.get("embedding"))
                    .ok_or_else(|| anyhow!("Ollama legacy response missing `embedding` array"))?;
                out.push(vec);
            }
            return Ok(out);
        }

        let hint = if is_missing_model {
            format!(
                "Model `{model}` is not installed in Ollama — click Pull Model or run `ollama pull {model}`"
            )
        } else {
            format!(
                "Ollama embedding error (HTTP {status}) for `{model}`: {}",
                extract_http_error_summary(&body)
            )
        };
        return Err(anyhow!("{hint}"));
    }

    let val: serde_json::Value = resp.json().await.context("invalid Ollama /api/embed JSON")?;
    let arr = val
        .get("embeddings")
        .and_then(|v| v.as_array())
        .ok_or_else(|| anyhow!("Ollama /api/embed response missing `embeddings` array"))?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let vec = parse_f32_array(Some(item))
            .ok_or_else(|| anyhow!("Ollama /api/embed returned non-numeric embedding vector"))?;
        out.push(vec);
    }
    if out.len() != texts.len() {
        return Err(anyhow!(
            "Ollama returned {} embeddings for {} inputs",
            out.len(),
            texts.len()
        ));
    }
    Ok(out)
}

async fn embed_openai_compatible(
    client: &reqwest::Client,
    base_url: &str,
    api_key: Option<&str>,
    model: &str,
    texts: &[String],
) -> Result<Vec<Vec<f32>>> {
    let base = base_url.trim_end_matches('/');
    let url = if base.ends_with("/v1") || base.contains("/v1/") {
        format!("{base}/embeddings")
    } else {
        format!("{base}/v1/embeddings")
    };
    let mut req = client.post(&url).json(&serde_json::json!({
        "model": model,
        "input": texts,
    }));
    if let Some(k) = api_key.map(str::trim).filter(|k| !k.is_empty()) {
        req = req.bearer_auth(k);
    }
    let resp = req
        .send()
        .await
        .with_context(|| format!("failed to reach OpenAI-compatible embeddings at {url}"))?;
    if !resp.status().is_success() {
        let st = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(anyhow!(
            "Embeddings API error (HTTP {st}) for `{model}`: {}",
            extract_http_error_summary(&body)
        ));
    }
    let val: serde_json::Value = resp.json().await.context("invalid OpenAI embeddings JSON")?;
    let data = val
        .get("data")
        .and_then(|v| v.as_array())
        .ok_or_else(|| anyhow!("Embeddings response missing `data` array"))?;
    let mut indexed: Vec<(usize, Vec<f32>)> = Vec::with_capacity(data.len());
    for (fallback_idx, item) in data.iter().enumerate() {
        let idx = item
            .get("index")
            .and_then(|v| v.as_u64())
            .map(|n| n as usize)
            .unwrap_or(fallback_idx);
        let vec = parse_f32_array(item.get("embedding"))
            .ok_or_else(|| anyhow!("Embeddings response item missing `embedding` array"))?;
        indexed.push((idx, vec));
    }
    indexed.sort_by_key(|(idx, _)| *idx);
    let out: Vec<Vec<f32>> = indexed.into_iter().map(|(_, v)| v).collect();
    if out.len() != texts.len() {
        return Err(anyhow!(
            "Embeddings API returned {} vectors for {} inputs",
            out.len(),
            texts.len()
        ));
    }
    Ok(out)
}

async fn embed_gemini(
    client: &reqwest::Client,
    base_url: &str,
    api_key: Option<&str>,
    model: &str,
    texts: &[String],
) -> Result<Vec<Vec<f32>>> {
    let base = base_url.trim_end_matches('/');
    let clean_model = model.trim_start_matches("models/");
    let url = format!("{base}/v1beta/models/{clean_model}:batchEmbedContents");
    let requests: Vec<serde_json::Value> = texts
        .iter()
        .map(|t| {
            serde_json::json!({
                "model": format!("models/{clean_model}"),
                "content": { "parts": [{ "text": t }] }
            })
        })
        .collect();
    let mut req = client.post(&url).json(&serde_json::json!({
        "requests": requests,
    }));
    if let Some(k) = api_key.map(str::trim).filter(|k| !k.is_empty()) {
        if let Some(tok) = k.strip_prefix("Bearer ").or_else(|| k.strip_prefix("bearer ")) {
            req = req.bearer_auth(tok.trim());
        } else {
            req = req.header("x-goog-api-key", k);
        }
    }
    let resp = req
        .send()
        .await
        .with_context(|| format!("failed to reach Gemini embeddings at {url}"))?;
    if !resp.status().is_success() {
        let st = resp.status();
        let body = resp.text().await.unwrap_or_default();
        // Fallback to single-item `:embedContent` if a Gemini-compatible proxy doesn't expose `:batchEmbedContents`
        if st.as_u16() == 404 {
            let single_url = format!("{base}/v1beta/models/{clean_model}:embedContent");
            let mut out = Vec::with_capacity(texts.len());
            let mut single_ok = true;
            for text in texts {
                let mut sreq = client.post(&single_url).json(&serde_json::json!({
                    "model": format!("models/{clean_model}"),
                    "content": { "parts": [{ "text": text }] }
                }));
                if let Some(k) = api_key.map(str::trim).filter(|k| !k.is_empty()) {
                    if let Some(tok) = k.strip_prefix("Bearer ").or_else(|| k.strip_prefix("bearer ")) {
                        sreq = sreq.bearer_auth(tok.trim());
                    } else {
                        sreq = sreq.header("x-goog-api-key", k);
                    }
                }
                let sresp = sreq.send().await;
                let Ok(sresp) = sresp else {
                    single_ok = false;
                    break;
                };
                if !sresp.status().is_success() {
                    single_ok = false;
                    break;
                }
                let Ok(sval) = sresp.json::<serde_json::Value>().await else {
                    single_ok = false;
                    break;
                };
                let Some(vec) = parse_f32_array(sval.get("embedding").and_then(|e| e.get("values")))
                else {
                    single_ok = false;
                    break;
                };
                out.push(vec);
            }
            if single_ok && out.len() == texts.len() {
                return Ok(out);
            }
            return Err(anyhow!(
                "Embeddings endpoint not found at {base} for `{clean_model}` (HTTP 404). If using a local proxy, switch Semantic Search to Ollama (Local) or the official Google Gemini API."
            ));
        }
        return Err(anyhow!(
            "Gemini embeddings error (HTTP {st}) for `{clean_model}`: {}",
            extract_http_error_summary(&body)
        ));
    }
    let val: serde_json::Value = resp.json().await.context("invalid Gemini batchEmbedContents JSON")?;
    let arr = val
        .get("embeddings")
        .and_then(|v| v.as_array())
        .ok_or_else(|| anyhow!("Gemini response missing `embeddings` array"))?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let vec = parse_f32_array(item.get("values"))
            .ok_or_else(|| anyhow!("Gemini embedding entry missing `values` array"))?;
        out.push(vec);
    }
    if out.len() != texts.len() {
        return Err(anyhow!(
            "Gemini returned {} embeddings for {} inputs",
            out.len(),
            texts.len()
        ));
    }
    Ok(out)
}

fn parse_f32_array(val: Option<&serde_json::Value>) -> Option<Vec<f32>> {
    let arr = val?.as_array()?;
    let mut out = Vec::with_capacity(arr.len());
    for v in arr {
        out.push(v.as_f64()? as f32);
    }
    Some(out)
}

fn extract_http_error_summary(body: &str) -> String {
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(body)
        && let Some(msg) = v
            .get("error")
            .and_then(|e| e.get("message").or(Some(e)))
            .and_then(|m| m.as_str())
    {
        return msg.chars().take(180).collect();
    }
    body.trim().chars().take(180).collect()
}

/// Pulls an Ollama model via `POST {base_url}/api/pull` (streaming NDJSON progress).
pub async fn pull_ollama_model(
    base_url: &str,
    api_key: Option<&str>,
    model: &str,
    global_online: bool,
) -> Result<()> {
    let model = model.trim();
    if model.is_empty() {
        return Err(anyhow!("No Ollama model name specified to pull"));
    }
    enforce_global_online_gate(base_url, global_online, "Ollama")?;
    let base = base_url.trim_end_matches('/');
    let url = format!("{base}/api/pull");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(600))
        .build()
        .context("failed to initialize HTTP client for ollama pull")?;
    let mut req = client.post(&url).json(&serde_json::json!({
        "model": model,
        "stream": false,
    }));
    if let Some(k) = api_key.map(str::trim).filter(|k| !k.is_empty()) {
        req = req.bearer_auth(k);
    }
    let resp = req
        .send()
        .await
        .with_context(|| format!("failed to reach Ollama pull endpoint at {url}"))?;
    if !resp.status().is_success() {
        let st = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(anyhow!(
            "Failed to pull `{model}` (HTTP {st}): {}",
            extract_http_error_summary(&body)
        ));
    }
    let body = resp.text().await.unwrap_or_default();
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body)
        && let Some(err) = v.get("error").and_then(|e| e.as_str())
    {
        return Err(anyhow!("Ollama pull error for `{model}`: {err}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn q8_quantization_preserves_cosine_ranking_and_handles_mismatches() {
        let a = vec![0.8_f32, 0.2, 0.1, -0.4, 0.5, 0.9, -0.1, 0.3];
        let b_close = vec![0.78_f32, 0.22, 0.08, -0.38, 0.52, 0.88, -0.12, 0.29];
        let c_orth = vec![-0.4_f32, 0.9, -0.6, 0.1, -0.7, 0.2, 0.8, -0.5];

        let qa = quantize_l2_normalized(&a).unwrap();
        let qb = quantize_l2_normalized(&b_close).unwrap();
        let qc = quantize_l2_normalized(&c_orth).unwrap();

        let sim_close_f32 = cosine_similarity_f32(&a, &b_close);
        let sim_close_q8 = cosine_similarity_q8(&qa, &qb);
        assert!(
            (sim_close_f32 - sim_close_q8).abs() < 0.02,
            "q8 cosine {sim_close_q8} drifted from f32 {sim_close_f32}"
        );
        assert!(sim_close_q8 > 0.98);
        assert!(cosine_similarity_q8(&qa, &qc) < 0.2);

        // Zero vector and dimension mismatch are safe
        assert!(quantize_l2_normalized(&[0.0, 0.0, 0.0]).is_none());
        assert_eq!(cosine_similarity_q8(&qa, &qb[..4]), 0.0);
    }

    #[test]
    fn resolve_embedding_target_respects_override_and_detects_ollama_models() {
        let ollama = LlmProviderConfig::preset_ollama("http://127.0.0.1:11434");
        let openai = LlmProviderConfig {
            id: "openai".into(),
            name: "OpenAI".into(),
            protocol: LlmProtocol::OpenAiCompatible,
            base_url: "https://api.openai.com/v1".into(),
            enabled: true,
            oauth_client_id: None,
            timeout_secs: None,
        };
        let anthropic = LlmProviderConfig {
            id: "claude".into(),
            name: "Claude".into(),
            protocol: LlmProtocol::Anthropic,
            base_url: "https://api.anthropic.com".into(),
            enabled: true,
            oauth_client_id: None,
            timeout_secs: None,
        };
        let providers = vec![ollama.clone(), openai.clone(), anthropic];

        // Auto stays pinned to stable local Ollama even when user switches active chat provider to OpenAI/Claude!
        let cfg = EmbeddingsConfig::default();
        let (p, m) = resolve_embedding_target(
            &cfg,
            &providers,
            "openai",
            &["gemma4:26b".into(), "embeddinggemma:latest".into()],
        )
        .unwrap();
        assert_eq!(p.id, ollama.id);
        assert_eq!(m, "embeddinggemma:latest");
        assert_eq!(
            embedding_model_key(LlmProtocol::Ollama, "nomic-embed-text:latest"),
            embedding_model_key(LlmProtocol::Ollama, "nomic-embed-text")
        );

        // Explicit OpenAI provider picks default OpenAI embedding model
        let cfg_oai = EmbeddingsConfig {
            enabled: true,
            provider_id: "openai".into(),
            model: String::new(),
            ..Default::default()
        };
        let (p2, m2) = resolve_embedding_target(&cfg_oai, &providers, "ollama-local", &[]).unwrap();
        assert_eq!(p2.id, "openai");
        assert_eq!(m2, "text-embedding-3-small");
    }

    #[tokio::test]
    async fn embed_texts_supports_ollama_openai_and_gemini_and_enforces_online_gate() {
        // 1. Offline gate blocks cloud provider when global_online == false
        let cloud = LlmProviderConfig {
            id: "openai".into(),
            name: "OpenAI".into(),
            protocol: LlmProtocol::OpenAiCompatible,
            base_url: "https://api.openai.com/v1".into(),
            enabled: true,
            oauth_client_id: None,
            timeout_secs: Some(10),
        };
        let err = embed_texts(&cloud, Some("sk-test"), "text-embedding-3-small", &["hi".into()], false)
            .await
            .unwrap_err();
        assert!(
            err.to_string().to_ascii_lowercase().contains("online"),
            "expected online gate error, got: {err}"
        );

        // 2. Local mock server testing all 3 protocols end-to-end
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let srv = tokio::spawn(async move {
            for _ in 0..3 {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = vec![0u8; 8192];
                let n = sock.read(&mut buf).await.unwrap();
                let req = String::from_utf8_lossy(&buf[..n]);
                let body = if req.contains("POST /api/embed ") {
                    r#"{"embeddings":[[0.6,0.8],[0.1,0.9]]}"#
                } else if req.contains("POST /v1/embeddings ") {
                    r#"{"data":[{"index":1,"embedding":[0.2,0.7]},{"index":0,"embedding":[0.9,0.1]}]}"#
                } else if req.contains(":batchEmbedContents ") {
                    r#"{"embeddings":[{"values":[0.3,0.4]},{"values":[0.5,0.6]}]}"#
                } else {
                    r#"{"error":"unexpected path"}"#
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                sock.write_all(resp.as_bytes()).await.unwrap();
            }
        });

        let base = format!("http://127.0.0.1:{port}");
        let inputs = vec!["alpha".to_string(), "beta".to_string()];

        // Ollama
        let p_ol = LlmProviderConfig::preset_ollama(&base);
        let v_ol = embed_texts(&p_ol, None, "nomic-embed-text", &inputs, false)
            .await
            .unwrap();
        assert_eq!(v_ol.len(), 2);
        assert!((v_ol[0][0] - 0.6).abs() < 1e-5);

        // OpenAI-Compatible (out-of-order `index` sorted properly!)
        let p_oai = LlmProviderConfig {
            id: "oai".into(),
            name: "OAI".into(),
            protocol: LlmProtocol::OpenAiCompatible,
            base_url: format!("{base}/v1"),
            enabled: true,
            oauth_client_id: None,
            timeout_secs: Some(10),
        };
        let v_oai = embed_texts(&p_oai, Some("sk-123"), "text-embedding-3-small", &inputs, false)
            .await
            .unwrap();
        assert_eq!(v_oai.len(), 2);
        assert!((v_oai[0][0] - 0.9).abs() < 1e-5);
        assert!((v_oai[1][0] - 0.2).abs() < 1e-5);

        // Gemini
        let p_gem = LlmProviderConfig {
            id: "gem".into(),
            name: "Gemini".into(),
            protocol: LlmProtocol::Gemini,
            base_url: base,
            enabled: true,
            oauth_client_id: None,
            timeout_secs: Some(10),
        };
        let v_gem = embed_texts(&p_gem, Some("AIza-test"), "gemini-embedding-001", &inputs, false)
            .await
            .unwrap();
        assert_eq!(v_gem.len(), 2);
        assert!((v_gem[1][1] - 0.6).abs() < 1e-5);

        srv.await.unwrap();
    }
}
