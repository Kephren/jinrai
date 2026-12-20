use std::sync::OnceLock;

use regex::Regex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorDomain {
    Llm,
    ComfyUi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCategory {
    GlobalOnlineLocked,
    AuthRejected,
    RateLimited,
    QuotaExhausted,
    ModelUnavailable,
    HostUnreachable,
    ColdStartTimeout,
    OutOfVram,
    MissingAssetOrNode,
    StreamGuard,
    Cancelled,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FriendlyError {
    pub domain: ErrorDomain,
    pub category: ErrorCategory,
    pub headline: String,
    pub hint: String,
    pub retry_after_secs: Option<u64>,
    pub raw_details: String,
}

/// Extracts a `Retry-After` / `"retry in Ns"` hint (in whole seconds) when present in an error body.
pub fn extract_retry_after_secs(raw: &str) -> Option<u64> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(
            r"(?i)(?:retry(?:\s+after|\s+in)?|try\s+again\s+in|wait(?:\s+about)?)\s*:?\s*(\d+)(?:\.\d+)?\s*(?:s|sec|secs|seconds)?\b",
        )
        .unwrap()
    });
    re.captures(raw)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<u64>().ok())
        .filter(|&s| s > 0 && s <= 3600)
}

/// Classifies a raw LLM or ComfyUI error into a crisp plain-English headline, 1-line next-step
/// hint, optional retry countdown, and preserved technical details for collapsible `[+ Details]`.
pub fn diagnose_error(domain: ErrorDomain, raw_error: &str) -> FriendlyError {
    let raw = raw_error.trim().to_string();
    let low = raw.to_ascii_lowercase();
    let retry_after_secs = extract_retry_after_secs(&raw);

    let (category, headline, hint) =
        if low.contains("stream guard stopped") {
            let headline = if low.contains("thinking") && low.contains("limit") {
                "Stopped runaway thinking (16k token ceiling)".to_string()
            } else {
                "Stopped runaway repetition loop".to_string()
            };
            (
                ErrorCategory::StreamGuard,
                headline,
                "Try retrying with Thinking OFF or Repeat Penalty 1.0 (Gemma 4 / reasoning models)."
                    .to_string(),
            )
        } else if low.contains("global online is off") || low.contains("blocked by local-only") {
            (
                ErrorCategory::GlobalOnlineLocked,
                "External host locked (Global Online is OFF)".to_string(),
                "Unlock Global Online (top-left) or switch to a Local/LAN server.".to_string(),
            )
        } else if low.contains("cancelled") || low.contains("interrupted by user") {
            (
                ErrorCategory::Cancelled,
                match domain {
                    ErrorDomain::Llm => "Prompt cancelled".to_string(),
                    ErrorDomain::ComfyUi => "ComfyUI render cancelled".to_string(),
                },
                "Click Retry whenever you're ready to run it again.".to_string(),
            )
        } else if domain == ErrorDomain::ComfyUi
            && (low.contains("out of memory")
                || low.contains("cuda out of memory")
                || low.contains("mps backend out of memory")
                || low.contains("allocation on device")
                || low.contains("oom"))
        {
            (
                ErrorCategory::OutOfVram,
                "ComfyUI ran out of GPU VRAM".to_string(),
                "Try retrying at 1mp or lowering batch size (×1).".to_string(),
            )
        } else if domain == ErrorDomain::ComfyUi
            && (low.contains("value not in list")
                || low.contains("ckpt_name")
                || low.contains("unet_name")
                || low.contains("clip_name")
                || low.contains("missing node")
                || low.contains("node is missing")
                || low.contains("invalid_prompt")
                || low.contains("no comfyui workflow"))
        {
            (
                ErrorCategory::MissingAssetOrNode,
                "ComfyUI workflow or model mismatch".to_string(),
                "Check that this server has the checkpoints/custom nodes required by the selected workflow.".to_string(),
            )
        } else if low.contains("401")
            || low.contains("unauthorized")
            || low.contains("invalid api key")
            || low.contains("api_key_invalid")
            || low.contains("api key not valid")
            || low.contains("proxy authorization")
            || low.contains("invalid credentials")
            || low.contains("requires an api key")
            || (low.contains("403")
                && (low.contains("auth")
                    || low.contains("token")
                    || low.contains("proxy")
                    || low.contains("forbidden")))
        {
            (
                ErrorCategory::AuthRejected,
                match domain {
                    ErrorDomain::Llm => "Provider rejected credentials".to_string(),
                    ErrorDomain::ComfyUi => "ComfyUI rejected credentials / proxy token".to_string(),
                },
                match domain {
                    ErrorDomain::Llm => {
                        "Verify your API key or browser OAuth sign-in in Providers (Alt+A)."
                            .to_string()
                    }
                    ErrorDomain::ComfyUi => {
                        "Verify your ComfyUI auth header/token (and Modal environment allowance) in Providers (Alt+G)."
                            .to_string()
                    }
                },
            )
        } else if low.contains("limit: 0")
            || low.contains("quota limit: 0")
            || low.contains("insufficient_quota")
            || low.contains("credit balance")
        {
            (
                ErrorCategory::QuotaExhausted,
                "Model quota is 0 on your current API tier".to_string(),
                "Retry with the next available model, switch to Local, or check billing in your provider console.".to_string(),
            )
        } else if low.contains("not available for this account")
            || low.contains("hidden from dropdown")
            || low.contains("model_not_found")
            || low.contains("has been retired")
            || low.contains("no longer available")
            || (domain == ErrorDomain::Llm && (low.contains("http 404") || low.contains("http 410")))
        {
            (
                ErrorCategory::ModelUnavailable,
                "Model is unavailable or retired".to_string(),
                "Jinrai hid this model for your key — click Retry to re-run with the active model."
                    .to_string(),
            )
        } else if low.contains("429")
            || low.contains("too many requests")
            || low.contains("rate limit")
            || low.contains("resource_exhausted")
        {
            let headline = match retry_after_secs {
                Some(s) => format!("Rate limit hit — wait ~{s}s before retrying"),
                None => "Provider rate limit hit".to_string(),
            };
            (
                ErrorCategory::RateLimited,
                headline,
                "Wait a moment and click Retry, or fall back to a Local/LAN model.".to_string(),
            )
        } else if low.contains("timed out")
            || low.contains("timeout")
            || low.contains("deadline")
            || low.contains("502")
            || low.contains("503")
            || low.contains("504")
            || low.contains("overloaded")
            || low.contains("cold start")
        {
            (
                ErrorCategory::ColdStartTimeout,
                match domain {
                    ErrorDomain::ComfyUi => {
                        "ComfyUI timed out (remote GPU container may be waking up)".to_string()
                    }
                    ErrorDomain::Llm => "Provider timed out or temporarily overloaded".to_string(),
                },
                match domain {
                    ErrorDomain::ComfyUi => {
                        "Remote ComfyUI containers can take 15–45s to wake — click Retry Render now that it's warm."
                            .to_string()
                    }
                    ErrorDomain::Llm => {
                        "Click Retry in a few seconds, or fall back to a Local/LAN model."
                            .to_string()
                    }
                },
            )
        } else if low.contains("connection refused")
            || low.contains("error sending request")
            || low.contains("failed to connect")
            || low.contains("dns error")
            || low.contains("network is unreachable")
            || low.contains("no route to host")
            || low.contains("failed to reach")
            || low.contains("offline")
        {
            (
                ErrorCategory::HostUnreachable,
                match domain {
                    ErrorDomain::ComfyUi => "Can't reach ComfyUI server".to_string(),
                    ErrorDomain::Llm => "Can't reach LLM provider".to_string(),
                },
                match domain {
                    ErrorDomain::ComfyUi => {
                        "Make sure ComfyUI is running and check the server URL in Providers (Alt+G)."
                            .to_string()
                    }
                    ErrorDomain::Llm => {
                        "Verify the host is awake and check its URL in Providers (Alt+A)."
                            .to_string()
                    }
                },
            )
        } else {
            (
                ErrorCategory::Unknown,
                match domain {
                    ErrorDomain::ComfyUi => "ComfyUI render failed".to_string(),
                    ErrorDomain::Llm => "Prompt unavailable / failed".to_string(),
                },
                "Expand Details below for the raw error, or click Retry.".to_string(),
            )
        };

    FriendlyError {
        domain,
        category,
        headline,
        hint,
        retry_after_secs,
        raw_details: raw,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnoses_llm_and_comfy_errors_with_retry_after_and_categories() {
        let rl = diagnose_error(
            ErrorDomain::Llm,
            "Google Gemini HTTP 429: Resource exhausted. Please retry in 18.4s.",
        );
        assert_eq!(rl.category, ErrorCategory::RateLimited);
        assert_eq!(rl.retry_after_secs, Some(18));
        assert!(rl.headline.contains("18s"));

        let quota = diagnose_error(
            ErrorDomain::Llm,
            "Google Gemini model 'gemini-2.5-pro' has quota limit: 0 on your current API tier",
        );
        assert_eq!(quota.category, ErrorCategory::QuotaExhausted);

        let oom = diagnose_error(
            ErrorDomain::ComfyUi,
            "ComfyUI node 14 (KSampler): CUDA out of memory. Tried to allocate 2.10 GiB",
        );
        assert_eq!(oom.category, ErrorCategory::OutOfVram);
        assert!(oom.hint.contains("1mp"));

        let proxy = diagnose_error(
            ErrorDomain::ComfyUi,
            "HTTP 401 Unauthorized: modal-http: invalid credentials for proxy authorization",
        );
        assert_eq!(proxy.category, ErrorCategory::AuthRejected);

        let locked = diagnose_error(
            ErrorDomain::Llm,
            "Global Online is OFF — toggle Online ON (top-left) to use external host",
        );
        assert_eq!(locked.category, ErrorCategory::GlobalOnlineLocked);

        let timeout = diagnose_error(
            ErrorDomain::ComfyUi,
            "request timed out while waiting for ComfyUI server",
        );
        assert_eq!(timeout.category, ErrorCategory::ColdStartTimeout);
        assert!(timeout.hint.contains("warm"));
    }
}
