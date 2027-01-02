//! Structured Vision Edit Advisor schemas, prompts, and resilient parsers for Kōbō (工房).
//!
//! Keeps Kōbō Vision fast, concise, and actionable:
//! - **Critique** returns 3–5 concrete findings mapped directly to Kōbō tools (`Inpaint`, `Edit`,
//!   `Erase`, `Tone & Color`, `Detail & Optics`, `Crop`, `Outpaint`) with ready-to-run prompts,
//!   plus an optional Markdown breakdown for the formatted pop-out reader.
//! - **Reverse Prompt** extracts a clean, render-ready prompt (synced straight to Active Directive),
//!   optional negative hints, and concise style notes.

use crate::comfy::{extract_prompt_cards, sanitize_active_comfy_prompt};
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Target Kōbō tool suggested by a Vision Critique fix card.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KoboVisionFixTarget {
    Inpaint,
    Edit,
    Erase,
    ToneColor,
    DetailOptics,
    Crop,
    Outpaint,
}

impl KoboVisionFixTarget {
    /// Parses loose / aliased tool names emitted by diverse Vision LLMs cleanly.
    pub fn from_str_loose(raw: &str) -> Self {
        let low = raw.trim().to_ascii_lowercase().replace(['-', ' '], "_");
        match low.as_str() {
            "inpaint" | "mask" | "mask_inpaint" | "inpaint_mask" | "local_inpaint" => Self::Inpaint,
            "erase" | "remove" | "erase_object" | "object_removal" | "cleanup" | "heal" => {
                Self::Erase
            }
            "tone_color" | "tone" | "color" | "grade" | "color_grade" | "exposure" | "lighting"
            | "wb" | "white_balance" => Self::ToneColor,
            "detail_optics" | "detail" | "optics" | "sharpen" | "denoise" | "dehaze" | "seam"
            | "seam_blend" | "clarity" => Self::DetailOptics,
            "crop" | "frame" | "framing" | "composition" | "reframe" => Self::Crop,
            "outpaint" | "expand" | "extend" | "uncrop" => Self::Outpaint,
            "edit" | "image_edit" | "restyle" | "global_edit" => Self::Edit,
            other => {
                if other.contains("erase") || other.contains("remov") {
                    Self::Erase
                } else if other.contains("inpaint") || other.contains("mask") {
                    Self::Inpaint
                } else if other.contains("outpaint") || other.contains("expand") {
                    Self::Outpaint
                } else if other.contains("crop") || other.contains("frame") {
                    Self::Crop
                } else if other.contains("tone")
                    || other.contains("color")
                    || other.contains("grade")
                    || other.contains("expos")
                    || other.contains("light")
                {
                    Self::ToneColor
                } else if other.contains("detail")
                    || other.contains("sharp")
                    || other.contains("optic")
                    || other.contains("seam")
                    || other.contains("noise")
                {
                    Self::DetailOptics
                } else {
                    Self::Edit
                }
            }
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Inpaint => "Inpaint",
            Self::Edit => "Image Edit",
            Self::Erase => "Erase",
            Self::ToneColor => "Tone & Color",
            Self::DetailOptics => "Detail & Optics",
            Self::Crop => "Crop",
            Self::Outpaint => "Outpaint",
        }
    }

    pub fn short_action_label(self) -> &'static str {
        match self {
            Self::Inpaint => "Inpaint",
            Self::Edit => "Edit",
            Self::Erase => "Erase",
            Self::ToneColor => "Tone",
            Self::DetailOptics => "Detail",
            Self::Crop => "Crop",
            Self::Outpaint => "Outpaint",
        }
    }
}

/// One actionable improvement item surfaced by Kōbō Vision Critique.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KoboVisionFixItem {
    /// Short 2–6 word headline (e.g. "Warm harsh sky cast", "Remove stray lamppost").
    pub title: String,
    /// Concise 1-sentence diagnosis explaining why the fix improves the image.
    pub issue: String,
    /// Exact Kōbō tool that should handle this fix.
    pub target: KoboVisionFixTarget,
    /// Ready-to-run prompt or finishing guidance loaded automatically when clicked.
    pub prompt: String,
    /// Priority tier: `"high"`, `"medium"`, or `"polish"`.
    pub severity: String,
}

/// Structured output of Kōbō Vision Critique.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KoboVisionCritiqueResult {
    /// 1–2 sentence executive read of the image's strongest quality and main flaw.
    pub summary: String,
    /// 3–5 actionable fix cards ordered by visual impact.
    pub fixes: Vec<KoboVisionFixItem>,
    /// Optional fuller formatted Markdown analysis for the pop-out reader.
    pub details_markdown: String,
}

impl KoboVisionCritiqueResult {
    /// Renders a clean, well-structured Markdown document for the formatted pop-out reader
    /// and clipboard copy.
    pub fn to_reader_markdown(&self) -> String {
        let mut md = String::new();
        md.push_str("## Vision Critique\n\n");
        if !self.summary.trim().is_empty() {
            md.push_str(self.summary.trim());
            md.push_str("\n\n");
        }
        if !self.fixes.is_empty() {
            md.push_str("### Actionable Fixes\n\n");
            for (idx, fix) in self.fixes.iter().enumerate() {
                let sev = match fix.severity.as_str() {
                    "high" => "High priority",
                    "polish" => "Polish",
                    _ => "Recommended",
                };
                md.push_str(&format!(
                    "{}. **{}** — `{}` *({})*\n",
                    idx + 1,
                    fix.title.trim(),
                    fix.target.label(),
                    sev
                ));
                if !fix.issue.trim().is_empty() {
                    md.push_str(&format!("   - {}\n", fix.issue.trim()));
                }
                if !fix.prompt.trim().is_empty() {
                    md.push_str(&format!("   - **Suggested direction:** {}\n", fix.prompt.trim()));
                }
                md.push('\n');
            }
        }
        let extra = self.details_markdown.trim();
        if !extra.is_empty() && extra != self.summary.trim() {
            md.push_str("### Notes\n\n");
            md.push_str(extra);
            md.push('\n');
        }
        md.trim_end().to_string()
    }
}

/// Structured output of Kōbō Vision Reverse Prompt.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KoboVisionReverseResult {
    /// Clean, concrete, render-ready prompt (synced straight to Active Directive).
    pub prompt: String,
    /// Optional concise negative prompt hints to avoid unwanted artifacts.
    pub negative: Option<String>,
    /// Concise breakdown of lighting, lens, palette, and framing choices.
    pub style_notes: String,
}

impl KoboVisionReverseResult {
    /// Renders a clean Markdown document for the formatted pop-out reader.
    pub fn to_reader_markdown(&self) -> String {
        let mut md = String::new();
        md.push_str("## Reverse Prompt\n\n");
        md.push_str("```prompt\n");
        md.push_str(self.prompt.trim());
        md.push_str("\n```\n");
        if let Some(neg) = self.negative.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            md.push_str("\n### Avoid\n\n");
            md.push_str(neg);
            md.push('\n');
        }
        if !self.style_notes.trim().is_empty() {
            md.push_str("\n### Lighting & Framing Notes\n\n");
            md.push_str(self.style_notes.trim());
            md.push('\n');
        }
        md.trim_end().to_string()
    }
}

/// Protocol JSON Schema for Kōbō Vision Critique (`format` / `response_format` / `responseSchema`).
pub fn kobo_vision_critique_json_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "summary": { "type": "string" },
            "fixes": {
                "type": "array",
                "minItems": 1,
                "maxItems": 5,
                "items": {
                    "type": "object",
                    "properties": {
                        "title": { "type": "string" },
                        "issue": { "type": "string" },
                        "target": {
                            "type": "string",
                            "enum": [
                                "inpaint",
                                "edit",
                                "erase",
                                "tone_color",
                                "detail_optics",
                                "crop",
                                "outpaint"
                            ]
                        },
                        "prompt": { "type": "string" },
                        "severity": {
                            "type": "string",
                            "enum": ["high", "medium", "polish"]
                        }
                    },
                    "required": ["title", "issue", "target", "prompt", "severity"],
                    "additionalProperties": false
                }
            },
            "details_markdown": { "type": "string" }
        },
        "required": ["summary", "fixes"],
        "additionalProperties": false
    })
}

/// Concise system prompt for fast, actionable Kōbō Vision Critique.
pub fn kobo_vision_critique_system_prompt() -> &'static str {
    "You are a concise photographic and visual finishing director reviewing an image inside an editor.\n\
     Return ONLY a single JSON object identifying the 3 to 5 highest-impact, concrete fixes:\n\
     - summary: 1–2 crisp sentences capturing what works and the top visual weakness.\n\
     - fixes: array of 3–5 items ordered by visual impact, each with:\n\
       - title: short 2–6 word action headline (e.g. \"Warm flat midtones\", \"Remove background pole\")\n\
       - issue: 1 short sentence explaining what is wrong right now\n\
       - target: best tool — one of \"inpaint\", \"edit\", \"erase\", \"tone_color\", \"detail_optics\", \"crop\", \"outpaint\"\n\
       - prompt: short, directly usable instruction for that tool (for inpaint/edit/outpaint: exact natural-language edit prompt; for tone_color: 1-line color/exposure grade direction; for erase/crop/detail_optics: what region or flaw to address)\n\
       - severity: \"high\", \"medium\", or \"polish\"\n\
     - details_markdown: optional brief Markdown bullets on composition, lighting, and edge quality (keep concise).\n\
     Be direct, specific to pixels actually visible in the image, and never output prose or fences outside the JSON object."
}

/// Protocol JSON Schema for Kōbō Vision Reverse Prompt.
pub fn kobo_vision_reverse_json_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "prompt": { "type": "string" },
            "negative": { "type": "string" },
            "style_notes": { "type": "string" }
        },
        "required": ["prompt", "style_notes"],
        "additionalProperties": false
    })
}

/// Concise system prompt for fast, concrete Kōbō Vision Reverse Prompt extraction.
pub fn kobo_vision_reverse_system_prompt() -> &'static str {
    "You are a master visual prompt engineer reverse-engineering an image into a clean, render-ready prompt.\n\
     Return ONLY a single JSON object:\n\
     - prompt: one rich, concrete natural-language paragraph describing the subject, pose/expression, wardrobe or surface materials, environment, camera framing, lens/depth of field, lighting direction, and color palette. No buzzword spam, no markdown fences, no label prefixes.\n\
     - negative: concise comma-separated flaws to avoid (or empty string if unnecessary).\n\
     - style_notes: 2–3 short Markdown bullets summarizing framing, lighting, and color mood.\n\
     Describe only what is genuinely visible in the image. Never output prose outside the JSON object."
}

fn extract_json_object_slice(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    if trimmed.starts_with('{') && trimmed.ends_with('}') {
        return Some(trimmed);
    }
    let start = trimmed.find('{')?;
    let end = trimmed.rfind('}')?;
    if end > start {
        Some(&trimmed[start..=end])
    } else {
        None
    }
}

fn normalize_severity(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "high" | "critical" | "major" | "urgent" => "high".to_string(),
        "polish" | "low" | "minor" | "subtle" => "polish".to_string(),
        _ => "medium".to_string(),
    }
}

fn first_summary_sentence(raw: &str) -> String {
    let cleaned = raw
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("```"))
        .map(|l| l.trim_start_matches('#').trim_start_matches(['-', '*', ' ']))
        .find(|l| !l.is_empty())
        .unwrap_or("Vision analysis complete.");
    let mut s = cleaned.to_string();
    if s.chars().count() > 220 {
        s = s.chars().take(217).collect::<String>();
        s.push('…');
    }
    s
}

/// Resiliently parses a `KoboVisionCritiqueResult` from structured JSON or plain Markdown fallback.
pub fn parse_kobo_vision_critique(raw: &str) -> Result<KoboVisionCritiqueResult> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        bail!("Vision model returned an empty critique");
    }
    if let Some(slice) = extract_json_object_slice(trimmed)
        && let Ok(val) = serde_json::from_str::<Value>(slice)
        && let Some(obj) = val.as_object()
    {
        let summary = obj
            .get("summary")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Key finishing and edit opportunities identified.")
            .to_string();
        let details_markdown = obj
            .get("details_markdown")
            .or_else(|| obj.get("notes"))
            .or_else(|| obj.get("details"))
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("")
            .to_string();

        let mut fixes = Vec::new();
        if let Some(arr) = obj.get("fixes").and_then(Value::as_array) {
            for item in arr.iter().take(6) {
                let Some(fobj) = item.as_object() else {
                    continue;
                };
                let title = fobj
                    .get("title")
                    .or_else(|| fobj.get("headline"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("")
                    .to_string();
                if title.is_empty() {
                    continue;
                }
                let issue = fobj
                    .get("issue")
                    .or_else(|| fobj.get("reason"))
                    .or_else(|| fobj.get("description"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("")
                    .to_string();
                let target_raw = fobj
                    .get("target")
                    .or_else(|| fobj.get("tool"))
                    .and_then(Value::as_str)
                    .unwrap_or("edit");
                let prompt_raw = fobj
                    .get("prompt")
                    .or_else(|| fobj.get("action"))
                    .or_else(|| fobj.get("instruction"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("");
                let prompt = sanitize_active_comfy_prompt(prompt_raw)
                    .unwrap_or_else(|| prompt_raw.to_string());
                let severity = normalize_severity(
                    fobj.get("severity")
                        .or_else(|| fobj.get("priority"))
                        .and_then(Value::as_str)
                        .unwrap_or("medium"),
                );
                fixes.push(KoboVisionFixItem {
                    title,
                    issue,
                    target: KoboVisionFixTarget::from_str_loose(target_raw),
                    prompt,
                    severity,
                });
            }
        }
        return Ok(KoboVisionCritiqueResult {
            summary,
            fixes,
            details_markdown,
        });
    }

    // Graceful fallback: model ignored JSON schema and replied in prose/Markdown.
    Ok(KoboVisionCritiqueResult {
        summary: first_summary_sentence(trimmed),
        fixes: Vec::new(),
        details_markdown: trimmed.to_string(),
    })
}

/// Resiliently parses a `KoboVisionReverseResult` from structured JSON or plain prompt fallback.
pub fn parse_kobo_vision_reverse(raw: &str) -> Result<KoboVisionReverseResult> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        bail!("Vision model returned an empty reverse prompt");
    }
    if let Some(slice) = extract_json_object_slice(trimmed)
        && let Ok(val) = serde_json::from_str::<Value>(slice)
        && let Some(obj) = val.as_object()
        && let Some(prompt_raw) = obj
            .get("prompt")
            .or_else(|| obj.get("positive"))
            .or_else(|| obj.get("description"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    {
        let prompt = sanitize_active_comfy_prompt(prompt_raw)
            .unwrap_or_else(|| prompt_raw.to_string());
        let negative = obj
            .get("negative")
            .or_else(|| obj.get("negative_prompt"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let style_notes = obj
            .get("style_notes")
            .or_else(|| obj.get("notes"))
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        return Ok(KoboVisionReverseResult {
            prompt,
            negative,
            style_notes,
        });
    }

    // Graceful fallback: extract fenced ```prompt card or sanitized plain text.
    let extracted = extract_prompt_cards(trimmed)
        .into_iter()
        .next()
        .or_else(|| sanitize_active_comfy_prompt(trimmed))
        .unwrap_or_else(|| trimmed.to_string());
    if extracted.trim().is_empty() {
        bail!("Could not extract a prompt from Vision reply");
    }
    Ok(KoboVisionReverseResult {
        prompt: extracted.trim().to_string(),
        negative: None,
        style_notes: String::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_critique_structured_and_loose_aliases() {
        let raw = r#"```json
        {
          "summary": "Crisp subject expression, but the sky outpaint edge shows a brightness step.",
          "fixes": [
            {
              "title": "Blend sky seam",
              "issue": "Visible vertical brightness edge left of the subject.",
              "target": "seam_blend",
              "prompt": "Feather the sky exposure step cleanly across the left margin.",
              "severity": "high"
            },
            {
              "title": "Warm flat midtones",
              "issue": "Slightly cool cast on grass and skin.",
              "target": "color",
              "prompt": "Warm golden sunlight, gentle S-curve contrast, subtle vibrance lift",
              "severity": "medium"
            },
            {
              "title": "Remove stray golf marker",
              "issue": "Bright white dot on the left fairway draws the eye.",
              "target": "remove",
              "prompt": "Remove the small white fairway marker on the left grass",
              "severity": "polish"
            }
          ],
          "details_markdown": "- Strong dynamic pose.\n- Horizon is level."
        }
        ```"#;
        let parsed = parse_kobo_vision_critique(raw).expect("critique parse");
        assert!(parsed.summary.contains("brightness step"));
        assert_eq!(parsed.fixes.len(), 3);
        assert_eq!(parsed.fixes[0].target, KoboVisionFixTarget::DetailOptics);
        assert_eq!(parsed.fixes[0].severity, "high");
        assert_eq!(parsed.fixes[1].target, KoboVisionFixTarget::ToneColor);
        assert_eq!(parsed.fixes[2].target, KoboVisionFixTarget::Erase);
        assert_eq!(parsed.fixes[2].severity, "polish");
        let md = parsed.to_reader_markdown();
        assert!(md.contains("## Vision Critique"));
        assert!(md.contains("**Blend sky seam**"));
        assert!(md.contains("Detail & Optics"));
    }

    #[test]
    fn parse_critique_falls_back_cleanly_on_plain_markdown() {
        let raw = "## Critique\nGreat lighting overall.\n- Try warming the shadows.";
        let parsed = parse_kobo_vision_critique(raw).expect("fallback parse");
        assert_eq!(parsed.summary, "Critique");
        assert!(parsed.fixes.is_empty());
        assert!(parsed.details_markdown.contains("Try warming the shadows"));
    }

    #[test]
    fn parse_reverse_prompt_structured_and_plain_fallback() {
        let raw = r#"{
            "prompt": "Sunlit coastal golf course at golden hour, athletic woman mid-swing in a white sleeveless top and khaki trousers, crisp ocean horizon behind low dunes, 50mm natural light photography.",
            "negative": "seam, vignette, overprocessed HDR",
            "style_notes": "- Medium-wide eye-level framing\n- Clean late-afternoon directional sun"
        }"#;
        let parsed = parse_kobo_vision_reverse(raw).expect("reverse json parse");
        assert!(parsed.prompt.starts_with("Sunlit coastal golf course"));
        assert_eq!(
            parsed.negative.as_deref(),
            Some("seam, vignette, overprocessed HDR")
        );
        assert!(parsed.to_reader_markdown().contains("```prompt"));

        let fallback = "```prompt\nAtmospheric stone lighthouse at twilight, misty sea spray.\n```";
        let parsed2 = parse_kobo_vision_reverse(fallback).expect("reverse fence fallback");
        assert_eq!(
            parsed2.prompt,
            "Atmospheric stone lighthouse at twilight, misty sea spray."
        );
    }
}
