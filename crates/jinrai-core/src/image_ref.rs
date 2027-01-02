//! Natural-language image descriptor index, auto-derived human slugs, and Layer 3 resolver.
//!
//! Keeps disk filenames untouched (timestamped ComfyUI outputs & imported filenames) while giving
//! every session image a short human-readable slug (`sunflower-field`, `cavill-barbell`,
//! `henry-cavill-2`) and deterministic + fuzzy natural-language resolution over:
//! 1. Exact filenames / stems (`moss-turbo_20261230_222600_01.png`, `henry cavill 2.jpg`)
//! 2. Explicit slots (`active image`, `image A`, `image B`, `compare A and B`, `favorite`)
//! 3. Exact timestamps (`22:26`, `23:15`) and workflow/role + recency (`last moss image`, `latest pose`)
//! 4. Prompt-text / slug lexical overlap + optional local CPU semantic similarity (`Model2Vec`)
//!    with a strict confidence margin so close ties surface as `Ambiguous` instead of silently
//!    guessing the wrong image.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::OnceLock;

use chrono::{Local, TimeZone};
use regex::Regex;

/// Rich, pure-Rust descriptor for one image in the current session gallery / turns.
/// Built off the UI hot path so `route_turn()` performs zero disk IO during `render()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionImageDescriptor {
    /// Absolute path on disk.
    pub path: String,
    /// Basename on disk (e.g. `moss-turbo_20261230_222600_01.png` or `henry cavill 2.jpg`).
    pub filename: String,
    /// Short 2–3 word human-readable slug (e.g. `sunflower-field`, `henry-cavill-2`).
    pub slug: String,
    /// Original ComfyUI prompt or Vision caption (if available).
    pub prompt_text: String,
    /// Workflow stem (e.g. `moss-turbo`, `qwen-pose-turbo`, `qwen-edit-turbo`, `import`).
    pub workflow: String,
    /// Normalized workflow role (`"create"`, `"pose"`, `"edit"`, `"upscale"`, `"import"`).
    pub role: String,
    /// Local `HH:MM` timestamp derived from Comfy filename or file mtime (e.g. `"22:26"`).
    pub time_hhmm: Option<String>,
    /// File modification / creation time (unix seconds) for recency ordering.
    pub mtime_secs: u64,
    /// Whether this image is currently pinned as `Active Image`.
    pub is_active: bool,
    /// Whether this image is assigned to Compare slot `A`.
    pub is_compare_a: bool,
    /// Whether this image is assigned to Compare slot `B`.
    pub is_compare_b: bool,
    /// Whether this image is starred in Favorites.
    pub is_favorite: bool,
}

/// Action requested on the resolved image(s).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageRefAction {
    /// Inspect/describe/analyze/compare image(s) via Vision LLM.
    Inspect,
    /// Pin the resolved image as `Active Image` (0 LLM tokens).
    PinOnly,
    /// Pin the resolved image and dispatch a ComfyUI Pose turn using it as subject anchor.
    PoseWithImage { use_active_prompt: bool },
    /// Pin the resolved image and dispatch a ComfyUI Edit turn targeting it.
    EditWithImage,
    /// Pin the resolved image and run a direct ComfyUI Upscale (0 LLM tokens).
    UpscaleWithImage,
}

/// Single resolved image target with human slug and trace reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedImageMatch {
    pub path: String,
    pub filename: String,
    pub slug: String,
    pub reason: String,
}

/// Outcome of Layer 3 natural-language image resolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageResolution {
    /// Prompt does not target a session image.
    None,
    /// Clear, unambiguous target image(s).
    Matched {
        action: ImageRefAction,
        targets: Vec<ResolvedImageMatch>,
    },
    /// Top matches are too close to guess silently; surface candidates for explicit disambiguation.
    Ambiguous {
        action: ImageRefAction,
        candidates: Vec<ResolvedImageMatch>,
    },
}

const SLUG_STOP_WORDS: &[&str] = &[
    "a", "an", "the", "of", "in", "on", "at", "with", "and", "or", "to", "for", "from", "by",
    "into", "onto", "over", "under", "near", "around", "through", "across", "against", "beyond",
    "while", "as", "is", "are", "was", "were", "be", "being", "been", "that", "this", "these",
    "those", "their", "his", "her", "its", "my", "our", "your", "subject", "photo", "photograph",
    "image", "picture", "render", "cinematic", "photorealistic", "realistic", "hyperrealistic",
    "ultra", "highly", "detailed", "masterpiece", "high", "quality", "resolution", "8k", "4k",
    "shot", "scene", "view", "style", "performing", "wearing", "standing", "sitting", "looking",
    "showing", "featuring", "depicting", "intense", "focus", "modern", "dramatic", "lighting",
    "soft", "natural", "beautiful", "stunning", "vibrant", "close", "wide", "angle", "full",
    "body", "lighting", "shadows", "texture", "creating", "reveals", "reveal", "interior",
    "exterior", "background", "backdrop", "tight", "fitting", "large", "small", "very", "just",
];

/// Normalizes a workflow stem into a concise role label (`create`, `pose`, `edit`, `upscale`, `import`).
pub fn infer_image_role(workflow: &str, filename: &str) -> String {
    let wf = workflow.trim().to_ascii_lowercase();
    let fn_low = filename.trim().to_ascii_lowercase();
    let combined = if wf.is_empty() {
        fn_low.as_str()
    } else {
        wf.as_str()
    };
    if combined.contains("pose") {
        "pose".to_string()
    } else if combined.contains("edit") {
        "edit".to_string()
    } else if combined.contains("upscal") || combined.contains("seedvr") {
        "upscale".to_string()
    } else if combined.contains("moss")
        || combined.contains("qwen")
        || combined.contains("flux")
        || combined.contains("sdxl")
        || combined.contains("turbo")
        || combined.contains("quality")
        || !wf.is_empty()
    {
        "create".to_string()
    } else {
        "import".to_string()
    }
}

/// Extracts `HH:MM` from a ComfyUI timestamped filename (`*_YYYYMMDD_HHMMSS_NN.png`) or unix `mtime_secs`.
pub fn extract_image_time_hhmm(filename: &str, mtime_secs: u64) -> Option<String> {
    static TS_RE: OnceLock<Regex> = OnceLock::new();
    let re = TS_RE.get_or_init(|| Regex::new(r"_(\d{8})_(\d{2})(\d{2})\d{2}(?:_|\.)").unwrap());
    if let Some(caps) = re.captures(filename) {
        let hh = caps.get(2)?.as_str();
        let mm = caps.get(3)?.as_str();
        return Some(format!("{hh}:{mm}"));
    }
    if mtime_secs > 0
        && let Some(dt) = Local.timestamp_opt(mtime_secs as i64, 0).single()
    {
        return Some(dt.format("%H:%M").to_string());
    }
    None
}

/// Extracts a workflow stem hint from a ComfyUI filename (`moss-turbo_20261230_222600_01.png` -> `moss-turbo`).
pub fn extract_workflow_from_filename(filename: &str) -> String {
    static WF_RE: OnceLock<Regex> = OnceLock::new();
    let re = WF_RE.get_or_init(|| Regex::new(r"^([A-Za-z0-9][A-Za-z0-9_-]*)_\d{8}_\d{6}").unwrap());
    if let Some(caps) = re.captures(filename)
        && let Some(m) = caps.get(1)
    {
        return m.as_str().to_string();
    }
    String::new()
}

/// Derives a short 2–3 word human-readable slug from prompt text or filename, deduplicating against `used`.
pub fn derive_image_slug(
    prompt_text: &str,
    filename: &str,
    workflow: &str,
    time_hhmm: Option<&str>,
    used: &mut HashSet<String>,
) -> String {
    let base = derive_base_slug(prompt_text, filename, workflow, time_hhmm);
    if used.insert(base.clone()) {
        return base;
    }
    for n in 2..=999 {
        let cand = format!("{base}-{n}");
        if used.insert(cand.clone()) {
            return cand;
        }
    }
    base
}

fn derive_base_slug(
    prompt_text: &str,
    filename: &str,
    workflow: &str,
    time_hhmm: Option<&str>,
) -> String {
    // 1. Prefer meaningful tokens from the original prompt (skipping directive header lines)
    let cleaned_prompt = prompt_text
        .lines()
        .filter(|l| {
            let t = l.trim();
            !t.is_empty()
                && !t.starts_with("```")
                && !t.starts_with("~~~")
                && !t.starts_with("workflow:")
                && !t.starts_with("aspect_ratio:")
                && !t.starts_with("megapixels:")
                && !t.starts_with("count:")
                && !t.starts_with("seed:")
                && !t.starts_with("steps:")
                && !t.starts_with("cfg:")
                && !t.starts_with("negative:")
        })
        .collect::<Vec<_>>()
        .join(" ")
        .replace("{SUBJECT}", " ");

    let mut tokens: Vec<String> = Vec::new();
    for raw in cleaned_prompt.split(|c: char| !c.is_ascii_alphanumeric() && c != '\'') {
        let w = raw.trim_matches('\'').to_ascii_lowercase();
        if w.len() < 2 || w.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if SLUG_STOP_WORDS.contains(&w.as_str()) {
            continue;
        }
        if !tokens.contains(&w) {
            tokens.push(w);
        }
        if tokens.len() >= 3 {
            break;
        }
    }
    if !tokens.is_empty() {
        let mut slug = tokens.join("-");
        if slug.len() > 26 {
            slug = tokens.into_iter().take(2).collect::<Vec<_>>().join("-");
        }
        if !slug.is_empty() {
            return slug;
        }
    }

    // 2. Imported / non-Comfy filename -> clean human stem (`henry cavill 2.jpg` -> `henry-cavill-2`)
    let wf_from_name = extract_workflow_from_filename(filename);
    if wf_from_name.is_empty() {
        let stem = Path::new(filename)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(filename);
        let parts: Vec<String> = stem
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|p| !p.is_empty())
            .map(|p| p.to_ascii_lowercase())
            .take(4)
            .collect();
        if !parts.is_empty() {
            let mut joined = parts.join("-");
            if joined.len() > 26 {
                joined.truncate(26);
                joined = joined.trim_end_matches('-').to_string();
            }
            if !joined.is_empty() {
                return joined;
            }
        }
    }

    // 3. Fallback for Comfy render without embedded prompt text: `<workflow>-<HHMM>`
    let wf_tag = if !workflow.trim().is_empty() {
        workflow.trim().to_ascii_lowercase()
    } else if !wf_from_name.is_empty() {
        wf_from_name.to_ascii_lowercase()
    } else {
        "image".to_string()
    };
    if let Some(hhmm) = time_hhmm {
        format!("{}-{}", wf_tag.replace('_', "-"), hhmm.replace(':', ""))
    } else {
        wf_tag.replace('_', "-")
    }
}

/// Resolves an explicit filename, stem, or slug hint (e.g. from `/pose-image (henry cavill 2.jpg)`)
/// against the session image descriptors.
pub fn find_session_image_by_hint<'a>(
    hint: &str,
    images: &'a [SessionImageDescriptor],
) -> Option<&'a SessionImageDescriptor> {
    let needle = hint
        .trim()
        .trim_matches(|c| matches!(c, '(' | ')' | '"' | '\'' | '`'))
        .trim()
        .to_ascii_lowercase();
    if needle.is_empty() {
        return None;
    }
    // Strip trailing ` +2` count suffix from stored multi-image pose headers like `(file.jpg +1)`
    let needle_clean = needle
        .split(" +")
        .next()
        .unwrap_or(&needle)
        .trim()
        .to_string();

    // 1. Exact filename or slug match
    if let Some(found) = images.iter().find(|img| {
        img.filename.to_ascii_lowercase() == needle_clean
            || img.slug.to_ascii_lowercase() == needle_clean
    }) {
        return Some(found);
    }
    // 2. Exact stem match (ignoring extension)
    let needle_stem = Path::new(&needle_clean)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(&needle_clean);
    if let Some(found) = images.iter().find(|img| {
        Path::new(&img.filename)
            .file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|st| st.eq_ignore_ascii_case(needle_stem))
    }) {
        return Some(found);
    }
    // 3. Unique substring match (for shortened labels)
    let matches: Vec<&SessionImageDescriptor> = images
        .iter()
        .filter(|img| {
            img.filename.to_ascii_lowercase().contains(&needle_clean)
                || img.slug.to_ascii_lowercase().contains(&needle_clean)
        })
        .collect();
    if matches.len() == 1 {
        return Some(matches[0]);
    }
    None
}

fn to_match(img: &SessionImageDescriptor, reason: impl Into<String>) -> ResolvedImageMatch {
    ResolvedImageMatch {
        path: img.path.clone(),
        filename: img.filename.clone(),
        slug: img.slug.clone(),
        reason: reason.into(),
    }
}

/// Returns `true` when the user is asking the LLM to write, craft, rewrite, revise, refine,
/// expand, or update a **prompt** (not inspect/describe an existing image's pixels).
/// Excludes `reverse-prompt`, which genuinely inspects an image to extract a prompt.
pub fn is_prompt_drafting_or_rewrite_request(low: &str) -> bool {
    static PROMPT_CRAFT_RE: OnceLock<Regex> = OnceLock::new();
    if low.contains("reverse-prompt") || low.contains("reverse prompt") {
        return false;
    }
    if !low.contains("prompt") {
        return false;
    }
    let re = PROMPT_CRAFT_RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b(?:rewrite|re-write|revise|refine|improve|expand|update|fix|tweak|rework|adjust|change|modify|craft|write|draft|build|create|make|give|generate|turn|convert|add|include|enrich|flesh\s+out|redo|rephrase)\b",
        )
        .unwrap()
    });
    re.is_match(low)
}

fn has_image_inspection_verb(low: &str) -> bool {
    static INSPECT_VERB_RE: OnceLock<Regex> = OnceLock::new();
    let re = INSPECT_VERB_RE.get_or_init(|| {
        Regex::new(
            r"(?i)(?:\?|\b(?:describe|critique|analyze|analyse|inspect|examine|review|explain|identify|read|transcribe|ocr|extract|caption|summarize|summarise|compare|diff|reverse[- ]prompt|what(?:'s|\s+is|\s+are)|who(?:'s|\s+is)|where(?:'s|\s+is)|how\s+many|tell\s+me|look\s+at|check|see|count|list|find|spot|notice|wrong\s+with|text\s+in)\b)",
        )
        .unwrap()
    });
    re.is_match(low)
}

fn has_generation_lead_verb(low: &str) -> bool {
    static GEN_LEAD_RE: OnceLock<Regex> = OnceLock::new();
    let re = GEN_LEAD_RE.get_or_init(|| {
        Regex::new(
            r"(?i)^(?:please\s+|could\s+you\s+|can\s+you\s+)?(?:draw|paint|sketch|generate|create|make|render|illustrate|design)\s+(?:a|an|me|some|\d+)\b",
        )
        .unwrap()
    });
    re.is_match(low.trim())
}

fn detect_requested_action(trimmed: &str, low: &str, diffusion_enabled: bool) -> Option<ImageRefAction> {
    static POSE_ACT_RE: OnceLock<Regex> = OnceLock::new();
    static EDIT_ACT_RE: OnceLock<Regex> = OnceLock::new();
    static UPSCALE_ACT_RE: OnceLock<Regex> = OnceLock::new();
    static PIN_ACT_RE: OnceLock<Regex> = OnceLock::new();

    let pose_re = POSE_ACT_RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b(?:re-?pose|pose\s+(?:image|subject|it|this|that|the)|anchor\s+for\s+pose|for\s+pose\s+image|as\s+(?:the\s+)?pose\s+(?:anchor|subject|ref(?:erence)?)|use\s+(?:that|this|it)\s+as\s+(?:the\s+)?(?:anchor|subject)\s+for\s+pose)\b",
        )
        .unwrap()
    });
    let edit_re = EDIT_ACT_RE.get_or_init(|| {
        Regex::new(r"(?i)\b(?:edit\s+(?:the\s+)?(?:image|photo|picture|render)|inpaint)\b").unwrap()
    });
    let upscale_re = UPSCALE_ACT_RE.get_or_init(|| {
        Regex::new(r"(?i)\b(?:upscale|enlarge|super[- ]?res)\b").unwrap()
    });
    let pin_re = PIN_ACT_RE.get_or_init(|| {
        Regex::new(
            r"(?i)^(?:please\s+|could\s+you\s+|can\s+you\s+)?(?:pin|set\s+(?:as\s+)?active|select|activate|make\s+active)\b",
        )
        .unwrap()
    });

    if diffusion_enabled && pose_re.is_match(trimmed) {
        let use_active_prompt = low.contains("active prompt")
            || low.contains("active directive")
            || low.contains("current prompt")
            || low.contains("same prompt");
        return Some(ImageRefAction::PoseWithImage { use_active_prompt });
    }
    if diffusion_enabled && upscale_re.is_match(trimmed) {
        return Some(ImageRefAction::UpscaleWithImage);
    }
    if diffusion_enabled && edit_re.is_match(trimmed) && !has_image_inspection_verb(low) {
        return Some(ImageRefAction::EditWithImage);
    }
    if has_image_inspection_verb(low) {
        return Some(ImageRefAction::Inspect);
    }
    if pin_re.is_match(trimmed) {
        return Some(ImageRefAction::PinOnly);
    }
    None
}

fn has_image_noun_frame(low: &str) -> bool {
    static IMG_FRAME_RE: OnceLock<Regex> = OnceLock::new();
    let re = IMG_FRAME_RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b(?:image|photo|picture|render|pic|shot|portrait|pose|edit|upscale|moss|qwen|flux|sdxl|thumbnail|one)\b",
        )
        .unwrap()
    });
    re.is_match(low)
}

/// Checks if the prompt mentions an explicit `filename` or `stem` of any session image.
fn find_exact_filename_mentions<'a>(
    low: &str,
    images: &'a [SessionImageDescriptor],
) -> Vec<&'a SessionImageDescriptor> {
    let mut hits: Vec<(&SessionImageDescriptor, usize)> = Vec::new();
    for img in images {
        let fn_low = img.filename.to_ascii_lowercase();
        if !fn_low.is_empty() && low.contains(&fn_low) {
            hits.push((img, fn_low.len() + 100));
            continue;
        }
        // Also match clean non-generic stems (e.g. `henry cavill 2` without `.jpg`, or `sunflower-field` slug)
        let stem = Path::new(&fn_low)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        if stem.len() >= 5 && contains_bounded_phrase(low, stem) {
            hits.push((img, stem.len() + 50));
            continue;
        }
        let slug_low = img.slug.to_ascii_lowercase();
        if slug_low.len() >= 5
            && (contains_bounded_phrase(low, &slug_low)
                || contains_bounded_phrase(low, &slug_low.replace('-', " ")))
        {
            hits.push((img, slug_low.len() + 25));
        }
    }
    // Prefer longest matches first, deduplicate by path
    hits.sort_by(|a, b| b.1.cmp(&a.1));
    let mut seen: HashSet<&str> = HashSet::new();
    let mut out = Vec::new();
    for (img, _) in hits {
        if seen.insert(img.path.as_str()) {
            out.push(img);
        }
    }
    out
}

fn contains_bounded_phrase(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    let bytes = haystack.as_bytes();
    let mut start = 0;
    while let Some(pos) = haystack[start..].find(needle) {
        let abs = start + pos;
        let end = abs + needle.len();
        let left_ok = abs == 0 || !bytes[abs - 1].is_ascii_alphanumeric();
        let right_ok = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
        if left_ok && right_ok {
            return true;
        }
        start = abs + 1;
    }
    false
}

/// Resolves natural-language image references (Layer 3) without any `@`/`#` sigils.
///
/// `semantic_scores` is an optional precomputed map `path -> cosine_similarity` (e.g. from local
/// CPU `Model2Vec`) so callers can boost conceptual matches (`"the yellow flower photo"` ->
/// `"sunflower field"`) with `< 1 ms` CPU latency and zero VRAM.
pub fn resolve_image_reference(
    prompt: &str,
    images: &[SessionImageDescriptor],
    diffusion_enabled: bool,
    semantic_scores: Option<&HashMap<String, f32>>,
) -> ImageResolution {
    let trimmed = prompt.trim();
    if trimmed.is_empty() || trimmed.starts_with('/') || images.is_empty() {
        return ImageResolution::None;
    }
    let low = trimmed.to_ascii_lowercase();

    let Some(action) = detect_requested_action(trimmed, &low, diffusion_enabled) else {
        return ImageResolution::None;
    };

    // ── Stage A1: Explicit filename / stem / slug mention (highest confidence) ───────────────
    let exact_hits = find_exact_filename_mentions(&low, images);
    if !exact_hits.is_empty() {
        let max_take = if matches!(action, ImageRefAction::Inspect) && low.contains("compare") {
            2
        } else {
            1
        };
        let targets: Vec<ResolvedImageMatch> = exact_hits
            .into_iter()
            .take(max_take)
            .map(|img| to_match(img, format!("exact match `{}`", img.filename)))
            .collect();
        return ImageResolution::Matched { action, targets };
    }

    // Never hijack fresh image generation prompts ("Draw a sunflower field") or prompt
    // drafting/rewriting turns ("rewrite the prompt with better lighting and details") into
    // Vision inspection of some unrelated or overwritten gallery image when no exact filename
    // was explicitly named!
    if (has_generation_lead_verb(&low) || is_prompt_drafting_or_rewrite_request(&low))
        && matches!(action, ImageRefAction::Inspect)
    {
        return ImageResolution::None;
    }

    // ── Stage A2: Explicit slots (`compare A and B`, `image A`, `image B`, `active image`) ───
    static COMPARE_AB_RE: OnceLock<Regex> = OnceLock::new();
    static SLOT_A_RE: OnceLock<Regex> = OnceLock::new();
    static SLOT_B_RE: OnceLock<Regex> = OnceLock::new();
    static ACTIVE_REF_RE: OnceLock<Regex> = OnceLock::new();
    static FAV_REF_RE: OnceLock<Regex> = OnceLock::new();

    let compare_ab = COMPARE_AB_RE.get_or_init(|| {
        Regex::new(r"(?i)\bcompare\s+(?:image\s+)?a\s+(?:and|vs\.?|with|to)\s+(?:image\s+)?b\b")
            .unwrap()
    });
    if compare_ab.is_match(trimmed)
        && let (Some(a), Some(b)) = (
            images.iter().find(|i| i.is_compare_a),
            images.iter().find(|i| i.is_compare_b),
        )
    {
        return ImageResolution::Matched {
            action: ImageRefAction::Inspect,
            targets: vec![
                to_match(a, "Compare slot A"),
                to_match(b, "Compare slot B"),
            ],
        };
    }

    let slot_a = SLOT_A_RE.get_or_init(|| {
        Regex::new(r"(?i)\b(?:image|photo|picture|render|slot)\s+a\b").unwrap()
    });
    if slot_a.is_match(trimmed)
        && let Some(a) = images.iter().find(|i| i.is_compare_a)
    {
        return ImageResolution::Matched {
            action,
            targets: vec![to_match(a, "Compare slot A")],
        };
    }
    let slot_b = SLOT_B_RE.get_or_init(|| {
        Regex::new(r"(?i)\b(?:image|photo|picture|render|slot)\s+b\b").unwrap()
    });
    if slot_b.is_match(trimmed)
        && let Some(b) = images.iter().find(|i| i.is_compare_b)
    {
        return ImageResolution::Matched {
            action,
            targets: vec![to_match(b, "Compare slot B")],
        };
    }

    let active_re = ACTIVE_REF_RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b(?:the\s+active\s+(?:image|photo|picture|render|pic)|active\s+(?:image|photo|picture|render)|(?:this|that|the\s+current|the\s+selected|the\s+shown)\s+(?:image|photo|picture|render|pic)|(?:in|of|about|on|from)\s+the\s+(?:image|photo|picture|render))\b",
        )
        .unwrap()
    });
    if active_re.is_match(trimmed)
        && let Some(act) = images.iter().find(|i| i.is_active)
    {
        return ImageResolution::Matched {
            action,
            targets: vec![to_match(act, "pinned Active Image")],
        };
    }

    let fav_re = FAV_REF_RE.get_or_init(|| {
        Regex::new(r"(?i)\b(?:favorite|favourite|starred)\s+(?:image|photo|picture|render|one)\b")
            .unwrap()
    });
    if fav_re.is_match(trimmed) {
        let favs: Vec<&SessionImageDescriptor> = images.iter().filter(|i| i.is_favorite).collect();
        if favs.len() == 1 {
            return ImageResolution::Matched {
                action,
                targets: vec![to_match(favs[0], "only Favorite image")],
            };
        } else if favs.len() > 1 {
            return ImageResolution::Ambiguous {
                action,
                candidates: favs
                    .into_iter()
                    .take(4)
                    .map(|i| to_match(i, "Favorite image"))
                    .collect(),
            };
        }
    }

    // Require an image-targeting noun frame before doing timestamp/recency/prompt fuzzy lookup
    // so ordinary prose ("What happened at 22:26?", "Describe sunflowers") never misfires!
    if !has_image_noun_frame(&low) {
        return ImageResolution::None;
    }

    // ── Stage A3: Explicit `HH:MM` timestamp mention (`the 22:26 image`, `from 23:15`) ───────
    static HHMM_RE: OnceLock<Regex> = OnceLock::new();
    let hhmm_re = HHMM_RE.get_or_init(|| Regex::new(r"\b([01]?\d|2[0-3]):([0-5]\d)\b").unwrap());
    if let Some(caps) = hhmm_re.captures(trimmed) {
        let hh = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let mm = caps.get(2).map(|m| m.as_str()).unwrap_or("");
        let normalized = format!("{:02}:{mm}", hh.parse::<u32>().unwrap_or(0));
        let ts_hits: Vec<&SessionImageDescriptor> = images
            .iter()
            .filter(|i| i.time_hhmm.as_deref() == Some(normalized.as_str()))
            .collect();
        if ts_hits.len() == 1 {
            return ImageResolution::Matched {
                action,
                targets: vec![to_match(ts_hits[0], format!("timestamp {normalized}"))],
            };
        } else if ts_hits.len() > 1 {
            return ImageResolution::Ambiguous {
                action,
                candidates: ts_hits
                    .into_iter()
                    .take(4)
                    .map(|i| to_match(i, format!("timestamp {normalized}")))
                    .collect(),
            };
        }
    }

    // ── Stage A4: Workflow / role + recency (`last moss image`, `latest pose`, `previous render`) ─
    static RECENCY_RE: OnceLock<Regex> = OnceLock::new();
    let recency_re = RECENCY_RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b(latest|last|newest|most\s+recent|previous|prev|second[- ]to[- ]last|first|oldest)\s+(?:(moss|qwen|flux|sdxl|pose|posed|edit|edited|upscal(?:e|ed)|import(?:ed)?)\s+)?(?:image|photo|picture|render|pic|pose|edit|one)\b",
        )
        .unwrap()
    });
    if let Some(caps) = recency_re.captures(trimmed) {
        let rec = caps
            .get(1)
            .map(|m| m.as_str().to_ascii_lowercase())
            .unwrap_or_default();
        let kind_filter = caps
            .get(2)
            .map(|m| m.as_str().to_ascii_lowercase())
            .or_else(|| {
                // Handle "latest pose" / "previous edit" where role itself is the trailing noun
                let full = caps.get(0)?.as_str().to_ascii_lowercase();
                if full.ends_with("pose") {
                    Some("pose".to_string())
                } else if full.ends_with("edit") {
                    Some("edit".to_string())
                } else {
                    None
                }
            });
        // Images are sorted newest-first by `mtime_secs` (or caller order if equal)
        let mut pool: Vec<&SessionImageDescriptor> = images
            .iter()
            .filter(|img| match kind_filter.as_deref() {
                None => true,
                Some("pose" | "posed") => img.role == "pose" || img.workflow.to_ascii_lowercase().contains("pose"),
                Some("edit" | "edited") => img.role == "edit" || img.workflow.to_ascii_lowercase().contains("edit"),
                Some("upscale" | "upscaled") => img.role == "upscale",
                Some("import" | "imported") => img.role == "import",
                Some(wf) => img.workflow.to_ascii_lowercase().contains(wf) || img.filename.to_ascii_lowercase().contains(wf),
            })
            .collect();
        pool.sort_by(|a, b| b.mtime_secs.cmp(&a.mtime_secs));

        let picked = if rec.starts_with("prev") || rec.starts_with("second") {
            pool.get(1).copied().or_else(|| pool.first().copied())
        } else if rec == "first" || rec == "oldest" {
            pool.last().copied()
        } else {
            pool.first().copied()
        };
        if let Some(img) = picked {
            let label = match kind_filter.as_deref() {
                Some(k) => format!("{rec} {k} image"),
                None => format!("{rec} image"),
            };
            return ImageResolution::Matched {
                action,
                targets: vec![to_match(img, label)],
            };
        }
    }

    // ── Stage B: Prompt + Slug + Filename + Optional Semantic Similarity (strict margin!) ────
    let query_terms = extract_reference_cue_terms(&low);
    if query_terms.is_empty() && semantic_scores.is_none() {
        return ImageResolution::None;
    }

    let mut scored: Vec<(&SessionImageDescriptor, f32, Vec<String>)> = Vec::new();
    for img in images {
        let mut score = 0.0_f32;
        let mut matched_terms: Vec<String> = Vec::new();

        let slug_low = img.slug.to_ascii_lowercase();
        let fn_low = img.filename.to_ascii_lowercase();
        let prompt_low = img.prompt_text.to_ascii_lowercase();
        let wf_low = img.workflow.to_ascii_lowercase();

        for term in &query_terms {
            let stem = simple_plural_stem(term);
            if contains_bounded_phrase(&slug_low, term) || contains_bounded_phrase(&slug_low, stem)
            {
                score += 4.0;
                matched_terms.push(term.clone());
            } else if contains_bounded_phrase(&fn_low, term)
                || contains_bounded_phrase(&fn_low, stem)
            {
                score += 3.5;
                matched_terms.push(term.clone());
            } else if contains_bounded_phrase(&prompt_low, term)
                || contains_bounded_phrase(&prompt_low, stem)
            {
                score += 2.5;
                matched_terms.push(term.clone());
            } else if !wf_low.is_empty()
                && (contains_bounded_phrase(&wf_low, term) || img.role == *term)
            {
                score += 1.5;
                matched_terms.push(term.clone());
            }
        }

        if let Some(sem_map) = semantic_scores
            && let Some(&sim) = sem_map.get(&img.path)
            && sim >= 0.42
        {
            score += (sim - 0.35) * 6.0;
            if matched_terms.is_empty() {
                matched_terms.push(format!("semantic {:.0}%", sim * 100.0));
            }
        }

        if score > 0.0 {
            scored.push((img, score, matched_terms));
        }
    }

    if scored.is_empty() {
        return ImageResolution::None;
    }

    scored.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.0.mtime_secs.cmp(&a.0.mtime_secs))
    });

    let (top_img, top_score, ref top_terms) = scored[0];
    // Minimum confidence floor: at least one solid prompt/slug/filename match or strong semantic hit
    if top_score < 2.2 {
        return ImageResolution::None;
    }

    if scored.len() > 1 {
        let second_score = scored[1].1;
        let margin = top_score - second_score;
        let clear_winner = margin >= 0.8 && top_score >= second_score * 1.2;
        if !clear_winner {
            let candidates: Vec<ResolvedImageMatch> = scored
                .iter()
                .take(4)
                .filter(|(_, s, _)| top_score - *s < 0.8 || *s * 1.2 > top_score)
                .map(|(img, _, terms)| {
                    to_match(img, format!("matched {}", terms.join(", ")))
                })
                .collect();
            return ImageResolution::Ambiguous { action, candidates };
        }
    }

    ImageResolution::Matched {
        action,
        targets: vec![to_match(
            top_img,
            format!("matched {}", top_terms.join(", ")),
        )],
    }
}

fn simple_plural_stem(word: &str) -> &str {
    if word.len() > 4 && word.ends_with("ies") {
        &word[..word.len() - 3]
    } else if word.len() > 3 && word.ends_with('s') && !word.ends_with("ss") {
        &word[..word.len() - 1]
    } else {
        word
    }
}

fn extract_reference_cue_terms(low: &str) -> Vec<String> {
    const ACTION_STOP: &[&str] = &[
        "describe", "critique", "analyze", "analyse", "inspect", "examine", "review", "explain",
        "identify", "read", "transcribe", "ocr", "extract", "caption", "summarize", "summarise",
        "compare", "diff", "what", "whats", "who", "whos", "where", "how", "many", "tell", "me",
        "look", "check", "see", "count", "list", "find", "spot", "notice", "wrong", "pin", "set",
        "active", "select", "activate", "use", "anchor", "image", "photo", "picture", "render",
        "pic", "shot", "one", "prompt", "directive", "current", "same", "please", "could", "can",
        "would", "you", "this", "that", "the", "a", "an", "of", "in", "on", "at", "for", "to",
        "with", "from", "about", "as", "and", "or", "is", "are", "was", "were", "it", "there",
        "details", "lighting", "colors", "color", "composition", "wearing", "holding",
    ];
    let mut terms: Vec<String> = Vec::new();
    for raw in low.split(|c: char| !c.is_ascii_alphanumeric()) {
        if raw.len() < 3 || raw.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if ACTION_STOP.contains(&raw) {
            continue;
        }
        if !terms.iter().any(|t| t == raw) {
            terms.push(raw.to_string());
        }
    }
    terms
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_images() -> Vec<SessionImageDescriptor> {
        vec![
            SessionImageDescriptor {
                path: "/tmp/Pose/qwen-pose-turbo_20261230_231527_01.png".into(),
                filename: "qwen-pose-turbo_20261230_231527_01.png".into(),
                slug: "cavill-barbell-press".into(),
                prompt_text: "{SUBJECT} performing an overhead barbell press in modern gym wearing olive-green polo".into(),
                workflow: "qwen-pose-turbo".into(),
                role: "pose".into(),
                time_hhmm: Some("23:15".into()),
                mtime_secs: 300,
                is_active: true,
                is_compare_a: true,
                is_compare_b: false,
                is_favorite: false,
            },
            SessionImageDescriptor {
                path: "/tmp/Pose/moss-turbo_20261230_222600_01.png".into(),
                filename: "moss-turbo_20261230_222600_01.png".into(),
                slug: "golden-sunflower-field".into(),
                prompt_text: "A vast golden sunflower field at sunset with warm dramatic clouds".into(),
                workflow: "moss-turbo".into(),
                role: "create".into(),
                time_hhmm: Some("22:26".into()),
                mtime_secs: 200,
                is_active: false,
                is_compare_a: false,
                is_compare_b: true,
                is_favorite: true,
            },
            SessionImageDescriptor {
                path: "/tmp/Pose/henry cavill 2.jpg".into(),
                filename: "henry cavill 2.jpg".into(),
                slug: "henry-cavill-2".into(),
                prompt_text: String::new(),
                workflow: String::new(),
                role: "import".into(),
                time_hhmm: Some("21:10".into()),
                mtime_secs: 100,
                is_active: false,
                is_compare_a: false,
                is_compare_b: false,
                is_favorite: false,
            },
        ]
    }

    #[test]
    fn derives_clean_human_slugs_and_deduplicates() {
        let mut used = HashSet::new();
        let s1 = derive_image_slug(
            "Henry Cavill performing an overhead barbell press in modern gym",
            "moss-turbo_20261230_231107_01.png",
            "moss-turbo",
            Some("23:11"),
            &mut used,
        );
        assert_eq!(s1, "henry-cavill-overhead");

        let s2 = derive_image_slug(
            "Henry Cavill performing an overhead barbell press in modern gym",
            "qwen-pose-turbo_20261230_231527_01.png",
            "qwen-pose-turbo",
            Some("23:15"),
            &mut used,
        );
        assert_eq!(s2, "henry-cavill-overhead-2");

        let s3 = derive_image_slug("", "henry cavill 2.jpg", "", Some("21:10"), &mut used);
        assert_eq!(s3, "henry-cavill-2");
    }

    #[test]
    fn resolves_exact_filename_slots_time_recency_and_prompt_keywords() {
        let imgs = sample_images();

        // 1. Exact filename (the real bug from Turn 28!)
        let r = resolve_image_reference(
            "describe moss-turbo_20261230_222600_01.png",
            &imgs,
            true,
            None,
        );
        match r {
            ImageResolution::Matched { action, targets } => {
                assert_eq!(action, ImageRefAction::Inspect);
                assert_eq!(targets.len(), 1);
                assert_eq!(targets[0].slug, "golden-sunflower-field");
            }
            other => panic!("expected sunflower match, got {other:?}"),
        }

        // 2. Natural-language prompt keyword ("the sunflower image")
        let r = resolve_image_reference("describe the sunflower image", &imgs, true, None);
        match r {
            ImageResolution::Matched { action, targets } => {
                assert_eq!(action, ImageRefAction::Inspect);
                assert_eq!(targets[0].slug, "golden-sunflower-field");
            }
            other => panic!("expected sunflower match, got {other:?}"),
        }

        // 3. Exact timestamp ("the 22:26 image")
        let r = resolve_image_reference("describe the 22:26 image", &imgs, true, None);
        match r {
            ImageResolution::Matched { targets, .. } => {
                assert_eq!(targets[0].slug, "golden-sunflower-field");
            }
            other => panic!("expected 22:26 match, got {other:?}"),
        }

        // 4. Workflow + recency ("last moss image")
        let r = resolve_image_reference("describe the last moss image", &imgs, true, None);
        match r {
            ImageResolution::Matched { targets, .. } => {
                assert_eq!(targets[0].slug, "golden-sunflower-field");
            }
            other => panic!("expected last moss match, got {other:?}"),
        }

        // 5. Compare A and B attaches BOTH
        let r = resolve_image_reference("Compare A and B", &imgs, true, None);
        match r {
            ImageResolution::Matched { action, targets } => {
                assert_eq!(action, ImageRefAction::Inspect);
                assert_eq!(targets.len(), 2);
                assert_eq!(targets[0].slug, "cavill-barbell-press");
                assert_eq!(targets[1].slug, "golden-sunflower-field");
            }
            other => panic!("expected Compare A and B match, got {other:?}"),
        }

        // 6. Real Turn 24 prompt ("Pin the image henry cavill 2.jpg and use that as the anchor for pose image with the active prompt.")
        let r = resolve_image_reference(
            "Pin the image henry cavill 2.jpg and use that as the anchor for pose image with the active prompt.",
            &imgs,
            true,
            None,
        );
        match r {
            ImageResolution::Matched { action, targets } => {
                assert_eq!(
                    action,
                    ImageRefAction::PoseWithImage {
                        use_active_prompt: true
                    }
                );
                assert_eq!(targets[0].filename, "henry cavill 2.jpg");
            }
            other => panic!("expected PoseWithImage match, got {other:?}"),
        }

        // 7. Plain Pin ("Pin henry cavill 2.jpg")
        let r = resolve_image_reference("Pin henry cavill 2.jpg", &imgs, true, None);
        match r {
            ImageResolution::Matched { action, targets } => {
                assert_eq!(action, ImageRefAction::PinOnly);
                assert_eq!(targets[0].filename, "henry cavill 2.jpg");
            }
            other => panic!("expected PinOnly match, got {other:?}"),
        }
    }

    #[test]
    fn strict_margin_flags_ties_as_ambiguous_and_guards_plain_prose() {
        let mut imgs = sample_images();
        imgs.push(SessionImageDescriptor {
            path: "/tmp/Pose/qwen-pose-turbo_20261230_231841_01.png".into(),
            filename: "qwen-pose-turbo_20261230_231841_01.png".into(),
            slug: "cavill-barbell-press-2".into(),
            prompt_text: "{SUBJECT} performing an overhead barbell press in modern gym".into(),
            workflow: "qwen-pose-turbo".into(),
            role: "pose".into(),
            time_hhmm: Some("23:18".into()),
            mtime_secs: 350,
            is_active: false,
            is_compare_a: false,
            is_compare_b: false,
            is_favorite: false,
        });

        // Two nearly identical barbell renders -> Ambiguous, NEVER silent guess!
        let r = resolve_image_reference("describe the barbell image", &imgs, true, None);
        assert!(
            matches!(r, ImageResolution::Ambiguous { ref candidates, .. } if candidates.len() == 2),
            "expected Ambiguous with 2 candidates, got {r:?}"
        );

        // Ordinary prose mentioning sunflowers without image frame -> None!
        assert_eq!(
            resolve_image_reference("Tell me about how sunflowers track the sun", &imgs, true, None),
            ImageResolution::None
        );

        // Fresh generation request -> None!
        assert_eq!(
            resolve_image_reference("Draw a sunflower field at golden hour", &imgs, true, None),
            ImageResolution::None
        );

        // Prompt drafting / rewriting turns mentioning lighting/details/pose/image MUST NEVER
        // hijack into Vision inspection of a random or overwritten gallery render!
        for rewrite in [
            "Rewrite the prompt with better lighting and details from the original description",
            "Can you rewrite the pose prompt to include more wardrobe and color details from the image",
            "Update the prompt for this image with stronger composition and lighting",
            "Craft a detailed pose prompt using the description above",
        ] {
            assert_eq!(
                resolve_image_reference(rewrite, &imgs, true, None),
                ImageResolution::None,
                "Prompt rewrite `{rewrite}` must NEVER hijack into Vision inspection of a gallery image"
            );
        }
    }
}
