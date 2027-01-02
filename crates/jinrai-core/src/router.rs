//! Phase 1.4C: Single Pure `TurnRoute`, 5-Tier Priority Ladder,
//! Protocol-Safe System-Prompt Compiler, and Structured Output JSON Schemas.
//!
//! One deterministic pure planner drives BOTH the pre-send UI (Intent Pill, Send button icon/label,
//! and live `plan.trace` tooltip) AND `send_prompt_from_text()` execution so the UI preview and
//! actual execution can NEVER diverge.

use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;
use serde_json::{Value, json};

use crate::comfy::{
    ComfyWorkflowSummary, detect_natural_render_intent, is_pure_rerender_active_prompt,
    parse_image_prompt_update,
};
use crate::dataspace::{
    IntentOverride, PromptIntent, detect_image_prompt_context_intent,
    detect_natural_web_search_intent, extract_dataspace_addresses, is_question_prompt,
};
use crate::image_ref::{
    ImageRefAction, ImageResolution, ResolvedImageMatch, SessionImageDescriptor,
    extract_image_time_hhmm, extract_workflow_from_filename, infer_image_role,
    resolve_image_reference,
};
use crate::ollama::ChatMessage;
use crate::prompt_engine::parse_slash_command;
use crate::reader::is_readonly_doc_path;
use crate::workspace::{
    WorkspaceFileEntry, detect_natural_rollback_intent, detect_workspace_write_intent,
    find_mentioned_workspace_file,
};

/// Exact execution route chosen by the 5-tier priority ladder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TurnMode {
    /// Active Prompt Table Editor commits grid changes to disk (`Ctrl+Enter`).
    TableEditorCommit,
    /// Active Prompt File/Snippet Editor commits edits to disk (`Ctrl+Enter`).
    FileEditorCommit,
    /// Staged Image Edit dispatches directly to ComfyUI (0 LLM tokens).
    ImageEditDirect,
    /// Staged Image Pose dispatches directly to ComfyUI (0 LLM tokens).
    ImagePoseDirect,
    /// Explicit `/command` invocation.
    Command { cmd: String, arg: String },
    /// Zero-LLM natural-language rollback of a workspace file to its latest backup.
    RollbackDirect { target_file: String },
    /// Zero-LLM direct re-render of the session's Active Directive in ComfyUI.
    ComfyRerenderDirect,
    /// Zero-LLM in-place update + re-render of a named gallery image turn.
    ComfyImageUpdateDirect { target_image: String },
    /// Zero-LLM direct pin of a resolved session image as `Active Image`.
    PinImageDirect {
        target_path: String,
        target_slug: String,
    },
    /// Pin a resolved session image as subject anchor and ask LLM to draft a `{SUBJECT}` Pose card.
    ComfyPoseLlm {
        target_path: String,
        target_slug: String,
        use_active_prompt: bool,
    },
    /// Pin a resolved session image and dispatch a direct ComfyUI Edit (0 LLM tokens).
    ComfyEditDirect {
        target_path: String,
        target_slug: String,
    },
    /// Pin a resolved session image and dispatch a direct ComfyUI Upscale (0 LLM tokens).
    ComfyUpscaleDirect {
        target_path: String,
        target_slug: String,
    },
    /// LLM drafts prompt card(s) and auto-renders once in ComfyUI.
    ComfyDrawLlm,
    /// LLM proposes a workspace/table/structured edit for approval or YOLO apply.
    WorkspaceEdit { target_file: Option<String> },
    /// Live DuckDuckGo Lite web search followed by LLM synthesis.
    WebSearch { query: String },
    /// Plain conversational LLM turn.
    Chat,
}

/// Complete read-only snapshot of live session/editor state fed into `route_turn`.
#[derive(Debug, Clone)]
pub struct RouteInput<'a> {
    pub prompt: &'a str,
    pub override_mode: IntentOverride,
    pub table_editor_active: bool,
    pub file_editor_active: bool,
    pub staged_edit_image: bool,
    pub staged_pose_images: bool,
    pub workspace_attached: bool,
    pub doc_col_open: bool,
    pub active_doc: Option<&'a str>,
    pub workspace_files: &'a [WorkspaceFileEntry],
    pub diffusion_enabled: bool,
    pub online_enabled: bool,
    pub active_comfy_prompt: Option<&'a str>,
    pub active_comfy_workflow: Option<&'a str>,
    pub comfy_workflows: &'a [ComfyWorkflowSummary],
    pub known_comfy_images: &'a [String],
    /// Rich per-session image descriptors (slugs, prompts, timestamps, A/B/active slots).
    pub session_images: &'a [SessionImageDescriptor],
    /// Currently pinned `Active Image` path or filename in this session (if any).
    pub active_image: Option<&'a str>,
    /// Number of images explicitly staged in `prompt.vision_images` (`Ctrl+V` / drop / `👁`).
    pub staged_vision_count: usize,
    /// Whether the active LLM model supports multimodal Vision pixel input.
    pub model_supports_vision: bool,
}

/// Deterministic execution plan consumed by BOTH the pre-send UI and the send pipeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnRoute {
    pub mode: TurnMode,
    /// Human-readable trace explaining WHY this tier won (surfaced in Intent Pill & Send tooltips).
    pub trace: String,
    /// Whether live DuckDuckGo Lite search should run before streaming.
    /// Guaranteed `false` whenever `override_mode == IntentOverride::Chat`.
    pub run_web_search: bool,
    /// Whether visual/diffusion skills & Active Directive context should be included.
    pub image_context_active: bool,
    /// Whether Workspace document / manuscript context should be injected for this turn.
    pub include_workspace_context: bool,
    /// Whether generic full-file `skills/workspace/SKILL.md` should be injected.
    pub include_workspace_write_skill: bool,
    /// Workflow-matched diffusion prompt-enhancer skill (`"moss"` or `"qwen-image"`), if any.
    pub preferred_diffusion_skill: Option<&'static str>,
    /// Whether image pixels should be auto-attached as a Vision payload on this turn.
    pub attach_active_image: bool,
    /// Absolute disk path(s) of auto-attached Vision image(s) (1 for single inspect, 2 for A/B compare).
    pub attach_vision_images: Vec<String>,
    /// Short display label (human slug) of the auto-attached image(s), if any.
    pub attach_active_image_label: Option<String>,
    /// Non-empty when natural-language image lookup hit a close tie (never guesses silently!).
    pub ambiguous_image_candidates: Vec<ResolvedImageMatch>,
    /// True when the prompt explicitly asks to inspect an image (or staged Vision images),
    /// but the selected model does not support Vision.
    pub vision_model_missing: bool,
}

impl TurnRoute {
    /// Converts the plan into the legacy `PromptIntent` enum for pill styling & compatibility.
    pub fn as_prompt_intent(&self) -> PromptIntent {
        match &self.mode {
            TurnMode::Command { cmd, arg } => PromptIntent::Command {
                cmd: cmd.clone(),
                arg: arg.clone(),
            },
            TurnMode::WorkspaceEdit { target_file } => PromptIntent::WorkspaceEdit {
                target_file: target_file.clone(),
            },
            TurnMode::ComfyRerenderDirect | TurnMode::ComfyDrawLlm => {
                PromptIntent::ComfyRender { target_image: None }
            }
            TurnMode::ComfyImageUpdateDirect { target_image } => PromptIntent::ComfyRender {
                target_image: Some(target_image.clone()),
            },
            TurnMode::ComfyPoseLlm { target_slug, .. }
            | TurnMode::ComfyEditDirect { target_slug, .. }
            | TurnMode::ComfyUpscaleDirect { target_slug, .. } => PromptIntent::ComfyRender {
                target_image: Some(target_slug.clone()),
            },
            TurnMode::WebSearch { .. } => PromptIntent::WebSearch,
            TurnMode::Chat
            | TurnMode::PinImageDirect { .. }
            | TurnMode::RollbackDirect { .. }
            | TurnMode::TableEditorCommit
            | TurnMode::FileEditorCommit
            | TurnMode::ImageEditDirect
            | TurnMode::ImagePoseDirect => PromptIntent::Chat,
        }
    }

    /// Compact label for the Live Pre-Send Intent Pill beside the Send button.
    pub fn pill_label(&self, forced: bool) -> String {
        let lock = if forced { " (locked)" } else { "" };
        if !self.ambiguous_image_candidates.is_empty() && matches!(self.mode, TurnMode::Chat) {
            return format!("👁 {} matches", self.ambiguous_image_candidates.len());
        }
        if self.vision_model_missing && matches!(self.mode, TurnMode::Chat) {
            return "⚠ No Vision".to_string();
        }
        if self.attach_active_image && matches!(self.mode, TurnMode::Chat) {
            return match self.attach_active_image_label.as_deref() {
                Some(name) => format!("👁 Vision · {name}"),
                None => "👁 Vision".to_string(),
            };
        }
        match &self.mode {
            TurnMode::Command { cmd, .. } => format!("⌘ {cmd}"),
            TurnMode::RollbackDirect { target_file } => format!("↺ Undo {target_file}"),
            TurnMode::PinImageDirect { target_slug, .. } => format!("📌 Pin · {target_slug}"),
            TurnMode::ComfyPoseLlm { target_slug, .. } => format!("◎ Pose · {target_slug}{lock}"),
            TurnMode::ComfyEditDirect { target_slug, .. } => format!("✎ Edit · {target_slug}{lock}"),
            TurnMode::ComfyUpscaleDirect { target_slug, .. } => {
                format!("⤢ Upscale · {target_slug}{lock}")
            }
            TurnMode::ComfyRerenderDirect => format!("◈ Re-render{lock}"),
            TurnMode::ComfyImageUpdateDirect { target_image } => {
                format!("◈ Re-render {target_image}{lock}")
            }
            TurnMode::ComfyDrawLlm => format!("◈ Render{lock}"),
            TurnMode::WorkspaceEdit { target_file } => match target_file.as_deref() {
                Some(f) => format!("✎ Edit {f}{lock}"),
                None => format!("✎ Edit Doc{lock}"),
            },
            TurnMode::WebSearch { .. } => format!("⊕ Web Search{lock}"),
            TurnMode::TableEditorCommit => "▦ Commit Table".to_string(),
            TurnMode::FileEditorCommit => "✎ Commit File".to_string(),
            TurnMode::ImageEditDirect => "✎ Edit Image".to_string(),
            TurnMode::ImagePoseDirect => "◎ Pose Subject".to_string(),
            TurnMode::Chat => format!("▸ Chat{lock}"),
        }
    }
}

/// Detects when a plain-English prompt explicitly asks to inspect, describe, analyze, read, or
/// critique the session's `Active Image` (or mentions the active image's filename directly),
/// without colliding with requests to generate/draw a brand-new image.
pub fn detect_active_image_inspection_intent(prompt: &str, active_image: Option<&str>) -> bool {
    static ACTIVE_REF_RE: OnceLock<Regex> = OnceLock::new();
    static INSPECT_CONTEXT_RE: OnceLock<Regex> = OnceLock::new();

    let Some(img_path) = active_image.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    let trimmed = prompt.trim();
    if trimmed.is_empty() || trimmed.starts_with('/') {
        return false;
    }

    // 1. Direct filename mention (e.g. `qwen-pose-turbo_20261230_213005_01.png`)
    let fname = Path::new(img_path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(img_path);
    let low = trimmed.to_ascii_lowercase();
    if !fname.is_empty() && low.contains(&fname.to_ascii_lowercase()) {
        return true;
    }
    // Never hijack prompt drafting/rewriting turns ("rewrite the prompt from the description")
    // by silently attaching whatever render most recently overwrote `active_image`!
    if crate::image_ref::is_prompt_drafting_or_rewrite_request(&low) {
        return false;
    }

    // 2. Explicit reference to the active/current/shown image ("active image", "this image",
    //    "the image", "this photo", "this picture", "this render", "the current image")
    let ref_re = ACTIVE_REF_RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b(?:the\s+active\s+(?:image|photo|picture|render|pic)|active\s+(?:image|photo|picture|render)|(?:this|that|the\s+current|the\s+latest|the\s+last|the\s+selected|the\s+shown)\s+(?:image|photo|picture|render|pic)|(?:in|of|about|on|from)\s+the\s+(?:image|photo|picture|render))\b",
        )
        .unwrap()
    });
    if !ref_re.is_match(trimmed) {
        return false;
    }

    // Guard: if the user wrote "active image" directly, ALWAYS treat it as referring to the pinned
    // Active Image (zero ambiguity!). For softer demonstratives ("this image" / "in the image"),
    // require a genuine inspection/question/analysis signal so generation/rewrite directives never misfire.
    if low.contains("active image")
        || low.contains("active photo")
        || low.contains("active picture")
        || low.contains("active render")
    {
        return true;
    }
    let inspect_re = INSPECT_CONTEXT_RE.get_or_init(|| {
        Regex::new(
            r"(?i)(?:\?|\b(?:describe|critique|analyze|analyse|inspect|examine|review|explain|identify|read|transcribe|ocr|extract|caption|summarize|summarise|reverse[- ]prompt|what(?:'s|\s+is|\s+are)|who(?:'s|\s+is)|where(?:'s|\s+is)|how\s+many|tell\s+me|look\s+at|check|see|count|list|find|spot|notice|wrong\s+with|text\s+in)\b)",
        )
        .unwrap()
    });
    inspect_re.is_match(trimmed)
}

fn short_active_image_label(path: &str) -> String {
    let fname = Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(path);
    let chars: Vec<char> = fname.chars().collect();
    if chars.len() > 22 {
        format!("{}…", chars[..21].iter().collect::<String>())
    } else {
        fname.to_string()
    }
}

/// Detects the preferred diffusion prompt-enhancer skill from the active ComfyUI workflow stem
/// so `moss` and `qwen-image` are never injected simultaneously with conflicting rules.
pub fn preferred_diffusion_skill_for_workflow(workflow: Option<&str>) -> Option<&'static str> {
    let low = workflow?.trim().to_ascii_lowercase();
    if low.contains("moss") {
        Some("moss")
    } else if low.contains("qwen") {
        Some("qwen-image")
    } else {
        None
    }
}

/// Strips polite conversational wrappers (`"Could you please ..."`, `"Can you ..."`,
/// `"Would you mind ..."`, `"Please ..."`) so polite imperatives are recognized cleanly while
/// genuine knowledge questions (`"What is..."`, `"How does..."`, `"Why..."`) stay strictly `Chat`.
pub fn strip_polite_imperative_prefix(prompt: &str) -> Option<&str> {
    static POLITE_RE: OnceLock<Regex> = OnceLock::new();
    let re = POLITE_RE.get_or_init(|| {
        Regex::new(
            r"(?i)^(?:(?:could|can|would|will)\s+you\s+(?:please\s+|kindly\s+)?(?:help\s+me\s+)?|please\s+(?:help\s+me\s+)?)(.+)$",
        )
        .unwrap()
    });
    let caps = re.captures(prompt.trim())?;
    let body = caps.get(1)?.as_str().trim().trim_end_matches('?').trim();
    if body.is_empty() {
        return None;
    }
    let low = body.to_ascii_lowercase();
    // Never unwrap explanatory questions like "Could you explain..." or "Can you tell me..."
    for non_action in [
        "explain ",
        "tell me",
        "describe ",
        "summarize ",
        "clarify ",
        "define ",
        "compare ",
        "show me how",
        "walk me through",
        "teach me",
    ] {
        if low.starts_with(non_action) {
            return None;
        }
    }
    Some(body)
}

/// Returns `true` when `prompt` is a benign technical/conversational phrase containing terms
/// like `"24mp camera"`, `"CI workflow"`, or `"poses a risk"` that must NOT falsely arm visual
/// diffusion context on their own.
pub fn is_non_visual_false_positive_phrase(prompt: &str) -> bool {
    static FALSE_POS_RE: OnceLock<Regex> = OnceLock::new();
    let re = FALSE_POS_RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b(?:(?:ci|cd|git(?:hub)?|gitlab|deploy(?:ment)?|build|release|dev|approval|review|data|etl|team|business)\s+workflows?|workflow\s+(?:engine|pipeline|automation|file|yaml|yml|actions?)|poses?\s+(?:a|an|no|little|serious|major|real|significant|minimal)\s+(?:risk|threat|problem|challenge|danger|issue|question)|(?:\d+\s*mp|\d+\s*megapixels?)\s+(?:sensor|camera|lens|phone|iphone|pixel|canon|sony|nikon|fuji))\b",
        )
        .unwrap()
    });
    re.is_match(prompt)
}

/// Pure, deterministic 5-tier execution planner shared by the UI and `send_prompt_from_text`.
pub fn route_turn(req: &RouteInput<'_>) -> TurnRoute {
    let mut plan = route_turn_inner(req);

    // Phase 1.4C Layer 3 Image Resolution & Vision Coherence pass:
    // Resolves natural-language references across all session images (exact filenames, A/B/Active
    // slots, HH:MM timestamps, `last moss`/`latest pose`, and prompt-text/slug fuzzy matching
    // with strict tie-guarding). Never fires when locked to `IntentOverride::Chat`.
    let fallback_active_desc: Vec<SessionImageDescriptor> = if req.session_images.is_empty() {
        req.active_image
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|p| {
                let fname = Path::new(p)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(p)
                    .to_string();
                let wf = extract_workflow_from_filename(&fname);
                let role = infer_image_role(&wf, &fname);
                let time_hhmm = extract_image_time_hhmm(&fname, 0);
                SessionImageDescriptor {
                    path: p.to_string(),
                    slug: short_active_image_label(p),
                    filename: fname,
                    prompt_text: String::new(),
                    workflow: wf,
                    role,
                    time_hhmm,
                    mtime_secs: 0,
                    is_active: true,
                    is_compare_a: false,
                    is_compare_b: false,
                    is_favorite: false,
                }
            })
            .into_iter()
            .collect()
    } else {
        Vec::new()
    };
    let effective_images: &[SessionImageDescriptor] = if !req.session_images.is_empty() {
        req.session_images
    } else {
        &fallback_active_desc
    };

    let can_resolve_image = matches!(plan.mode, TurnMode::Chat | TurnMode::WebSearch { .. })
        && req.override_mode == IntentOverride::Auto
        && req.staged_vision_count == 0
        && !effective_images.is_empty();

    if can_resolve_image {
        match resolve_image_reference(req.prompt, effective_images, req.diffusion_enabled, None) {
            ImageResolution::Matched {
                action: ImageRefAction::PinOnly,
                targets,
            } => {
                if let Some(first) = targets.into_iter().next() {
                    return make_route(
                        TurnMode::PinImageDirect {
                            target_path: first.path,
                            target_slug: first.slug.clone(),
                        },
                        format!(
                            "Tier 2: Pin `{}` as Active Image ({}) — 0 tk",
                            first.slug, first.reason
                        ),
                        false,
                        false,
                        false,
                        false,
                        None,
                    );
                }
            }
            ImageResolution::Matched {
                action: ImageRefAction::PoseWithImage { use_active_prompt },
                targets,
            } if req.diffusion_enabled => {
                if let Some(first) = targets.into_iter().next() {
                    return make_route(
                        TurnMode::ComfyPoseLlm {
                            target_path: first.path,
                            target_slug: first.slug.clone(),
                            use_active_prompt,
                        },
                        format!(
                            "Tier 2: Pin `{}` & run Pose workflow ({})",
                            first.slug, first.reason
                        ),
                        false,
                        true,
                        false,
                        false,
                        Some("qwen-image"),
                    );
                }
            }
            ImageResolution::Matched {
                action: ImageRefAction::EditWithImage,
                targets,
            } if req.diffusion_enabled => {
                if let Some(first) = targets.into_iter().next() {
                    return make_route(
                        TurnMode::ComfyEditDirect {
                            target_path: first.path,
                            target_slug: first.slug.clone(),
                        },
                        format!(
                            "Tier 2: Pin `{}` & run Edit workflow ({}) — 0 tk",
                            first.slug, first.reason
                        ),
                        false,
                        true,
                        false,
                        false,
                        Some("qwen-image"),
                    );
                }
            }
            ImageResolution::Matched {
                action: ImageRefAction::UpscaleWithImage,
                targets,
            } if req.diffusion_enabled => {
                if let Some(first) = targets.into_iter().next() {
                    return make_route(
                        TurnMode::ComfyUpscaleDirect {
                            target_path: first.path,
                            target_slug: first.slug.clone(),
                        },
                        format!(
                            "Tier 2: Pin `{}` & run Upscale ({}) — 0 tk",
                            first.slug, first.reason
                        ),
                        false,
                        false,
                        false,
                        false,
                        None,
                    );
                }
            }
            ImageResolution::Matched {
                action: ImageRefAction::Inspect,
                targets,
            } if matches!(plan.mode, TurnMode::Chat) => {
                let label = if targets.len() == 1 {
                    targets[0].slug.clone()
                } else {
                    targets
                        .iter()
                        .map(|t| t.slug.as_str())
                        .collect::<Vec<_>>()
                        .join(" + ")
                };
                let reasons = targets
                    .iter()
                    .map(|t| format!("`{}` ({})", t.slug, t.reason))
                    .collect::<Vec<_>>()
                    .join(", ");
                if req.model_supports_vision {
                    plan.attach_active_image = true;
                    plan.attach_vision_images = targets.into_iter().map(|t| t.path).collect();
                    plan.attach_active_image_label = Some(label);
                    plan.image_context_active = false;
                    plan.preferred_diffusion_skill = None;
                    plan.run_web_search = false;
                    plan.trace = format!(
                        "Vision: auto-attaching {reasons} (pixels sent; stale Active Directive suppressed)"
                    );
                } else {
                    plan.vision_model_missing = true;
                    plan.run_web_search = false;
                    plan.trace = format!(
                        "Image {reasons} referenced, but active model does not support Vision — switch model (Alt+M)"
                    );
                }
            }
            ImageResolution::Ambiguous { candidates, .. } if matches!(plan.mode, TurnMode::Chat) => {
                let names = candidates
                    .iter()
                    .map(|c| c.slug.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                plan.ambiguous_image_candidates = candidates;
                plan.image_context_active = false;
                plan.preferred_diffusion_skill = None;
                plan.run_web_search = false;
                plan.trace = format!(
                    "Ambiguous image match ({names}) — specify timestamp, A/B slot, or pick from Deck"
                );
            }
            _ => {}
        }
    } else if matches!(plan.mode, TurnMode::Chat)
        && req.override_mode != IntentOverride::Chat
        && req.staged_vision_count == 0
        && detect_active_image_inspection_intent(req.prompt, req.active_image)
        && let Some(active_img) = req.active_image
    {
        let short_lbl = short_active_image_label(active_img);
        if req.model_supports_vision {
            plan.attach_active_image = true;
            plan.attach_vision_images = vec![active_img.to_string()];
            plan.attach_active_image_label = Some(short_lbl.clone());
            plan.image_context_active = false;
            plan.preferred_diffusion_skill = None;
            plan.run_web_search = false;
            plan.trace = format!(
                "Vision: auto-attaching Active Image `{short_lbl}` (pixels sent; stale Active Directive suppressed)"
            );
        } else {
            plan.vision_model_missing = true;
            plan.run_web_search = false;
            plan.trace = format!(
                "Active Image `{short_lbl}` referenced, but active model does not support Vision — switch model (Alt+M)"
            );
        }
    } else if matches!(plan.mode, TurnMode::Chat) && req.staged_vision_count > 0 {
        plan.image_context_active = false;
        plan.preferred_diffusion_skill = None;
        if !req.model_supports_vision {
            plan.vision_model_missing = true;
            plan.trace = format!(
                "{} Vision image(s) staged, but active model does not report Vision support",
                req.staged_vision_count
            );
        } else {
            plan.trace = format!(
                "Vision: {} staged image(s) attached (pixels sent to Vision LLM)",
                req.staged_vision_count
            );
        }
    }

    plan
}

fn make_route(
    mode: TurnMode,
    trace: String,
    run_web_search: bool,
    image_context_active: bool,
    include_workspace_context: bool,
    include_workspace_write_skill: bool,
    preferred_diffusion_skill: Option<&'static str>,
) -> TurnRoute {
    TurnRoute {
        mode,
        trace,
        run_web_search,
        image_context_active,
        include_workspace_context,
        include_workspace_write_skill,
        preferred_diffusion_skill,
        attach_active_image: false,
        attach_vision_images: Vec::new(),
        attach_active_image_label: None,
        ambiguous_image_candidates: Vec::new(),
        vision_model_missing: false,
    }
}

fn route_turn_inner(req: &RouteInput<'_>) -> TurnRoute {
    let trimmed = req.prompt.trim();
    let pref_diff = preferred_diffusion_skill_for_workflow(req.active_comfy_workflow);

    // ── Tier 1A: Active Prompt Editors & Staged Direct ComfyUI Modes ──────────────────────────
    if req.table_editor_active {
        return make_route(
            TurnMode::TableEditorCommit,
            "Tier 1: Prompt Table Editor active — Ctrl+Enter commits grid to disk".to_string(),
            false,
            false,
            true,
            false,
            None,
        );
    }
    if req.file_editor_active {
        if !trimmed.contains('\n')
            && let Some((spec, arg)) = parse_slash_command(trimmed)
        {
            return make_route(
                TurnMode::Command {
                    cmd: spec.cmd.to_string(),
                    arg,
                },
                format!(
                    "Tier 1: Explicit slash command `{}` exits File Editor safely",
                    spec.cmd
                ),
                false,
                false,
                false,
                false,
                pref_diff,
            );
        }
        return make_route(
            TurnMode::FileEditorCommit,
            "Tier 1: Prompt File Editor active — Ctrl+Enter saves changes to disk".to_string(),
            false,
            false,
            true,
            false,
            None,
        );
    }
    if req.staged_edit_image {
        if let Some((spec, arg)) = parse_slash_command(trimmed)
            && spec.cmd != "/create-image"
        {
            return make_route(
                TurnMode::Command {
                    cmd: spec.cmd.to_string(),
                    arg,
                },
                format!("Tier 1: Explicit slash command `{}`", spec.cmd),
                false,
                false,
                false,
                false,
                pref_diff,
            );
        }
        return make_route(
            TurnMode::ImageEditDirect,
            "Tier 1: Staged Image Edit active — dispatches directly to ComfyUI (0 tk)".to_string(),
            false,
            true,
            false,
            false,
            pref_diff,
        );
    }
    if req.staged_pose_images {
        if let Some((spec, arg)) = parse_slash_command(trimmed)
            && spec.cmd != "/create-image"
        {
            return make_route(
                TurnMode::Command {
                    cmd: spec.cmd.to_string(),
                    arg,
                },
                format!("Tier 1: Explicit slash command `{}`", spec.cmd),
                false,
                false,
                false,
                false,
                pref_diff,
            );
        }
        return make_route(
            TurnMode::ImagePoseDirect,
            "Tier 1: Staged Image Pose active — dispatches directly to ComfyUI (0 tk)".to_string(),
            false,
            true,
            false,
            false,
            pref_diff,
        );
    }

    // ── Tier 1B: Explicit `/command` ALWAYS wins deterministically ────────────────────────────
    if let Some((spec, arg)) = parse_slash_command(trimmed) {
        return make_route(
            TurnMode::Command {
                cmd: spec.cmd.to_string(),
                arg,
            },
            format!("Tier 1: Explicit command `{}`", spec.cmd),
            false,
            matches!(
                spec.cmd,
                "/render-image-prompt"
                    | "/draft-image-prompt"
                    | "/render-image-edit"
                    | "/draft-image-edit"
                    | "/storyboard"
                    | "/reverse-prompt"
            ),
            matches!(
                spec.cmd,
                "/write-file" | "/write" | "/proofread" | "/continuity" | "/summarize"
            ),
            matches!(spec.cmd, "/write-file" | "/write"),
            pref_diff,
        );
    }

    // Resolve mentioned/addressed workspace target once
    let addrs = extract_dataspace_addresses(trimmed);
    let addr_file = addrs.iter().find_map(|a| a.file.clone());
    let mentioned_file =
        addr_file.or_else(|| find_mentioned_workspace_file(trimmed, req.workspace_files));
    let has_mentioned_file = mentioned_file.is_some();
    let target_file = mentioned_file.or_else(|| req.active_doc.map(ToString::to_string));
    let target_is_readonly = target_file
        .as_deref()
        .is_some_and(|f| is_readonly_doc_path(Path::new(f)));

    let has_active_prompt = req
        .active_comfy_prompt
        .is_some_and(|p| !p.trim().is_empty());

    // ── Tier 1C: Explicit User Intent Pill Lock (`IntentOverride != Auto`) ─────────────────────
    match req.override_mode {
        IntentOverride::Chat => {
            return make_route(
                TurnMode::Chat,
                "Tier 1: Locked to Chat (Intent Pill) — Web Search, Diffusion, Vision & File Writes bypassed".to_string(),
                false,
                false,
                req.workspace_attached,
                false,
                None,
            );
        }
        IntentOverride::Edit => {
            let lbl = target_file.as_deref().unwrap_or("active document").to_string();
            return make_route(
                TurnMode::WorkspaceEdit { target_file },
                format!("Tier 1: Locked to Edit ({lbl}) via Intent Pill"),
                false,
                false,
                req.workspace_attached,
                req.workspace_attached,
                None,
            );
        }
        IntentOverride::Render if req.diffusion_enabled => {
            if has_active_prompt && is_pure_rerender_active_prompt(trimmed, req.comfy_workflows) {
                return make_route(
                    TurnMode::ComfyRerenderDirect,
                    "Tier 1: Locked to Render — pure re-render of Active Directive (0 tk)"
                        .to_string(),
                    false,
                    true,
                    false,
                    false,
                    pref_diff,
                );
            }
            return make_route(
                TurnMode::ComfyDrawLlm,
                "Tier 1: Locked to Render (Intent Pill) — LLM prompt card + ComfyUI render"
                    .to_string(),
                false,
                true,
                false,
                false,
                pref_diff,
            );
        }
        IntentOverride::Web if req.online_enabled => {
            return make_route(
                TurnMode::WebSearch {
                    query: trimmed.to_string(),
                },
                "Tier 1: Locked to Web Search (Intent Pill) — live DuckDuckGo Lite lookup"
                    .to_string(),
                true,
                false,
                false,
                false,
                None,
            );
        }
        _ => {}
    }

    if trimmed.is_empty() {
        return make_route(
            TurnMode::Chat,
            if req.online_enabled {
                "Tier 5: Ready — Search ON (will check web if needed)".to_string()
            } else {
                "Tier 5: Ready — standard local Chat".to_string()
            },
            false,
            false,
            req.workspace_attached,
            false,
            None,
        );
    }

    // ── Tier 2: Direct Zero-LLM Actions (Rollback & Named Image Asset Updates) ────────────────
    if req.workspace_attached
        && let Some(rb_opt) =
            detect_natural_rollback_intent(trimmed, req.workspace_files, req.active_doc)
        && let Some(rb_rel) = rb_opt.or_else(|| req.active_doc.map(ToString::to_string))
    {
        return make_route(
            TurnMode::RollbackDirect {
                target_file: rb_rel.clone(),
            },
            format!("Tier 2: Direct rollback of `{rb_rel}` from latest backup (0 tk)"),
            false,
            false,
            false,
            false,
            None,
        );
    }

    if req.diffusion_enabled
        && let Some((img, _)) = parse_image_prompt_update(trimmed, req.known_comfy_images)
    {
        return make_route(
            TurnMode::ComfyImageUpdateDirect {
                target_image: img.clone(),
            },
            format!("Tier 2: Direct prompt update & re-render of `{img}` (0 tk)"),
            false,
            true,
            false,
            false,
            pref_diff,
        );
    }

    // ── Tier 3: Explicit Web Search & Polite-Imperative-Aware Question Guard ──────────────────
    if req.online_enabled && detect_natural_web_search_intent(trimmed) {
        return make_route(
            TurnMode::WebSearch {
                query: trimmed.to_string(),
            },
            "Tier 3: Explicit web-search phrasing with Search ON — live lookup".to_string(),
            true,
            false,
            false,
            false,
            None,
        );
    }

    // Unwrap polite imperatives ("Could you draw 3 cats?", "Can you update budget.xlsx?")
    // while keeping true knowledge/brainstorming questions strictly locked to Chat!
    let polite_body = strip_polite_imperative_prefix(trimmed);
    let eval_text = polite_body.unwrap_or(trimmed);
    if polite_body.is_none() && is_question_prompt(trimmed) {
        let img_ctx = req.diffusion_enabled
            && !is_non_visual_false_positive_phrase(trimmed)
            && detect_image_prompt_context_intent(trimmed, has_active_prompt);
        return make_route(
            TurnMode::Chat,
            if req.online_enabled {
                "Tier 3: Question Guard — answers in Chat (with Search ON)".to_string()
            } else {
                "Tier 3: Question Guard — brainstorming/question stays in Chat".to_string()
            },
            req.online_enabled && !img_ctx,
            img_ctx,
            req.workspace_attached,
            false,
            if img_ctx { pref_diff } else { None },
        );
    }

    // ── Tier 4: Deterministic Dataspace Edit vs. Diffusion Render vs. Workspace Write ─────────
    static ACTION_VERB_RE: OnceLock<Regex> = OnceLock::new();
    let verb_re = ACTION_VERB_RE.get_or_init(|| {
        Regex::new(r"(?i)\b(update|edit|change|set|replace|rename|remove|delete|insert|add|fix|adjust|bump|increase|decrease|rewrite|clear|sort)\b").unwrap()
    });
    if !addrs.is_empty() && !target_is_readonly && verb_re.is_match(eval_text) {
        let lbl = target_file.as_deref().unwrap_or("active document").to_string();
        return make_route(
            TurnMode::WorkspaceEdit { target_file },
            format!("Tier 4: Canonical Dataspace address + edit verb targeting `{lbl}`"),
            false,
            false,
            req.workspace_attached,
            req.workspace_attached,
            None,
        );
    }

    let natural_render = req.diffusion_enabled
        && !is_non_visual_false_positive_phrase(eval_text)
        && detect_natural_render_intent(eval_text);

    if natural_render && !has_mentioned_file && addrs.is_empty() {
        if has_active_prompt && is_pure_rerender_active_prompt(eval_text, req.comfy_workflows) {
            return make_route(
                TurnMode::ComfyRerenderDirect,
                "Tier 4: Pure re-render of Active Directive — skips LLM (0 tk)".to_string(),
                false,
                true,
                false,
                false,
                pref_diff,
            );
        }
        return make_route(
            TurnMode::ComfyDrawLlm,
            "Tier 4: Visual render intent (Diffusion ON) — LLM prompt card + ComfyUI".to_string(),
            false,
            true,
            false,
            false,
            pref_diff,
        );
    }

    let write_armed =
        detect_workspace_write_intent(eval_text, req.doc_col_open, target_file.as_deref());
    if write_armed
        && (!target_is_readonly || eval_text.to_ascii_lowercase().contains("create "))
    {
        let lbl = target_file.as_deref().unwrap_or("active document").to_string();
        return make_route(
            TurnMode::WorkspaceEdit { target_file },
            format!("Tier 4: Workspace edit intent targeting `{lbl}`"),
            false,
            false,
            req.workspace_attached,
            req.workspace_attached,
            None,
        );
    }

    if natural_render {
        if has_active_prompt && is_pure_rerender_active_prompt(eval_text, req.comfy_workflows) {
            return make_route(
                TurnMode::ComfyRerenderDirect,
                "Tier 4: Pure re-render of Active Directive — skips LLM (0 tk)".to_string(),
                false,
                true,
                false,
                false,
                pref_diff,
            );
        }
        return make_route(
            TurnMode::ComfyDrawLlm,
            "Tier 4: Visual render intent (Diffusion ON) — LLM prompt card + ComfyUI".to_string(),
            false,
            true,
            false,
            false,
            pref_diff,
        );
    }

    // ── Tier 5: Default Chat (with optional Search ON or image-prompt refinement context) ─────
    let img_ctx = req.diffusion_enabled
        && !is_non_visual_false_positive_phrase(trimmed)
        && !detect_natural_web_search_intent(trimmed)
        && detect_image_prompt_context_intent(trimmed, has_active_prompt);
    let run_web = req.online_enabled && !img_ctx;
    make_route(
        TurnMode::Chat,
        if img_ctx {
            "Tier 5: Conversational image-prompt refinement (Diffusion context active)".to_string()
        } else if run_web {
            "Tier 5: Chat with Search ON — live web snippets injected".to_string()
        } else {
            "Tier 5: Standard local Chat".to_string()
        },
        run_web,
        img_ctx,
        req.workspace_attached,
        false,
        if img_ctx { pref_diff } else { None },
    )
}

// ---------------------------------------------------------------------------
// Scoped, Protocol-Safe System-Prompt Compiler
// ---------------------------------------------------------------------------

/// Compiles stable (cacheable) and volatile (per-turn) system sections into protocol-safe
/// `ChatMessage` entries:
/// - **Anthropic:** emits up to 2 `system` messages (`[stable, volatile]`) so `AnthropicAdapter`
///   marks ONLY the stable prefix with `cache_control: ephemeral` and leaves volatile per-turn
///   slices/web snippets uncached.
/// - **Ollama / OpenAI-Compatible / Gemini:** coalesces ALL system sections into ONE single
///   ordered `system` message (stable rules first, volatile turn context / live web snippets after)
///   so local & cloud chat templates never drop earlier system blocks and web snippets NEVER
///   displace core Jinr.ai rules!
pub fn compile_system_messages(
    stable_sections: &[String],
    volatile_sections: &[String],
    split_for_prompt_cache: bool,
) -> Vec<ChatMessage> {
    let stable: Vec<&str> = stable_sections
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    let volatile: Vec<&str> = volatile_sections
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();

    if stable.is_empty() && volatile.is_empty() {
        return Vec::new();
    }
    if split_for_prompt_cache {
        let mut out = Vec::with_capacity(2);
        if !stable.is_empty() {
            out.push(ChatMessage::text("system", stable.join("\n\n---\n\n")));
        }
        if !volatile.is_empty() {
            out.push(ChatMessage::text("system", volatile.join("\n\n---\n\n")));
        }
        out
    } else {
        let mut combined = Vec::with_capacity(stable.len() + volatile.len());
        combined.extend(stable);
        combined.extend(volatile);
        vec![ChatMessage::text("system", combined.join("\n\n---\n\n"))]
    }
}

/// Appends volatile web-search context into an already-built message list AFTER existing system
/// rules (coalescing into the single system message for non-cache providers, or appending as a
/// second volatile system message for Anthropic prompt-caching) — NEVER inserting at index 0!
pub fn append_volatile_system_context(
    messages: &mut Vec<ChatMessage>,
    volatile_text: &str,
    split_for_prompt_cache: bool,
) {
    let trimmed = volatile_text.trim();
    if trimmed.is_empty() {
        return;
    }
    if split_for_prompt_cache {
        // Insert right after the leading system message(s) so Anthropic sees [stable, volatile]
        let sys_end = messages
            .iter()
            .take_while(|m| m.role == "system")
            .count();
        if sys_end >= 2 {
            // Merge into existing volatile (2nd) system block
            if !messages[1].content.is_empty() {
                messages[1].content.push_str("\n\n---\n\n");
            }
            messages[1].content.push_str(trimmed);
        } else {
            messages.insert(sys_end, ChatMessage::text("system", trimmed));
        }
    } else if let Some(first) = messages.first_mut().filter(|m| m.role == "system") {
        if !first.content.is_empty() {
            first.content.push_str("\n\n---\n\n");
        }
        first.content.push_str(trimmed);
    } else {
        messages.insert(0, ChatMessage::text("system", trimmed));
    }
}

// ---------------------------------------------------------------------------
// Protocol-Level Structured Output JSON Schemas (Ollama / OpenAI / Gemini / Anthropic)
// ---------------------------------------------------------------------------

/// JSON Schema constraining `jinrai-table` surgical table patch responses for deterministic
/// `temperature = 0.0` validator repairs across Ollama, OpenAI-Compat, Gemini, and Anthropic.
pub fn table_patch_json_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "path": { "type": "string" },
            "sheet": { "type": "string" },
            "ops": {
                "type": "array",
                "minItems": 1,
                "items": {
                    "type": "object",
                    "properties": {
                        "op": {
                            "type": "string",
                            "enum": [
                                "set_cell",
                                "add_row",
                                "delete_row",
                                "add_column",
                                "rename_column",
                                "delete_column"
                            ]
                        },
                        "row": { "type": "integer", "minimum": 1 },
                        "col": { "type": "string" },
                        "value": {},
                        "values": { "type": "object" },
                        "name": { "type": "string" },
                        "from": { "type": "string" },
                        "to": { "type": "string" },
                        "default": {}
                    },
                    "required": ["op"],
                    "additionalProperties": false
                }
            }
        },
        "required": ["path", "ops"],
        "additionalProperties": false
    })
}

/// Wraps a raw JSON table patch returned by structured-output constrained decoding into a canonical
/// ```` ```jinrai-table ```` block if the model returned pure JSON without Markdown fences.
pub fn normalize_structured_table_patch_reply(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.contains("```jinrai-table") || trimmed.contains("~~~jinrai-table") {
        return raw.to_string();
    }
    if trimmed.starts_with('{') && trimmed.ends_with('}') && serde_json::from_str::<Value>(trimmed).is_ok() {
        return format!("```jinrai-table\n{trimmed}\n```");
    }
    raw.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ws_file(rel: &str) -> WorkspaceFileEntry {
        WorkspaceFileEntry {
            rel: rel.to_string(),
            size_bytes: 128,
            est_tokens: 32,
        }
    }

    fn base_req<'a>(
        prompt: &'a str,
        files: &'a [WorkspaceFileEntry],
        imgs: &'a [String],
    ) -> RouteInput<'a> {
        RouteInput {
            prompt,
            override_mode: IntentOverride::Auto,
            table_editor_active: false,
            file_editor_active: false,
            staged_edit_image: false,
            staged_pose_images: false,
            workspace_attached: !files.is_empty(),
            doc_col_open: !files.is_empty(),
            active_doc: files.first().map(|f| f.rel.as_str()),
            workspace_files: files,
            diffusion_enabled: true,
            online_enabled: true,
            active_comfy_prompt: None,
            active_comfy_workflow: Some("qwen-turbo"),
            comfy_workflows: &[],
            known_comfy_images: imgs,
            session_images: &[],
            active_image: None,
            staged_vision_count: 0,
            model_supports_vision: true,
        }
    }

    #[test]
    fn phase_1_4c_golden_routing_matrix_100_cases() {
        let files = vec![
            ws_file("notes.md"),
            ws_file("budget.xlsx"),
            ws_file("config.json"),
            ws_file("report.pdf"),
            ws_file("chapters/01-opening.md"),
        ];
        let imgs = vec![
            "moss-turbo_20261217_091533_01.png".to_string(),
            "qwen-turbo_20261220_112233_01.png".to_string(),
        ];
        let mut cases_verified = 0usize;

        // ── Tier 1A: Active Editors & Staged Modes (10 cases) ────────────────────────────────
        {
            let mut r = base_req("hello world", &files, &imgs);
            r.table_editor_active = true;
            assert_eq!(route_turn(&r).mode, TurnMode::TableEditorCommit);
            cases_verified += 1;

            r.table_editor_active = false;
            r.file_editor_active = true;
            assert_eq!(route_turn(&r).mode, TurnMode::FileEditorCommit);
            cases_verified += 1;

            r.prompt = "/go notes.md";
            assert!(matches!(
                route_turn(&r).mode,
                TurnMode::Command { ref cmd, .. } if cmd == "/go"
            ));
            cases_verified += 1;

            r.file_editor_active = false;
            r.staged_edit_image = true;
            r.prompt = "make the sky purple";
            assert_eq!(route_turn(&r).mode, TurnMode::ImageEditDirect);
            assert!(!route_turn(&r).run_web_search);
            cases_verified += 1;

            r.prompt = "/create-image\nmake sky purple";
            assert_eq!(route_turn(&r).mode, TurnMode::ImageEditDirect);
            cases_verified += 1;

            r.prompt = "/help";
            assert!(matches!(
                route_turn(&r).mode,
                TurnMode::Command { ref cmd, .. } if cmd == "/help"
            ));
            cases_verified += 1;

            r.staged_edit_image = false;
            r.staged_pose_images = true;
            r.prompt = "{SUBJECT} leaning on a motorcycle";
            assert_eq!(route_turn(&r).mode, TurnMode::ImagePoseDirect);
            assert!(!route_turn(&r).run_web_search);
            cases_verified += 1;

            r.prompt = "/create-image\n{SUBJECT} standing";
            assert_eq!(route_turn(&r).mode, TurnMode::ImagePoseDirect);
            cases_verified += 1;

            r.prompt = "/deck gallery";
            assert!(matches!(
                route_turn(&r).mode,
                TurnMode::Command { ref cmd, .. } if cmd == "/deck"
            ));
            cases_verified += 1;

            r.staged_pose_images = false;
            r.prompt = "";
            assert_eq!(route_turn(&r).mode, TurnMode::Chat);
            assert!(!route_turn(&r).run_web_search);
            cases_verified += 1;
        }

        // ── Tier 1B: Explicit Slash Commands (12 cases) ──────────────────────────────────────
        for (cmd_prompt, expected_cmd) in [
            ("/create-image 16:9\nA lighthouse", "/create-image"),
            ("/validate", "/validate"),
            ("/edit-image\nMake it brighter", "/edit-image"),
            ("/pose-image\n{SUBJECT} walking", "/pose-image"),
            ("/upscale-image 2x", "/upscale-image"),
            ("/erase-image", "/erase-image"),
            ("/render-image-prompt\nA red fox", "/render-image-prompt"),
            ("/draft-image-prompt\nA moody forest", "/draft-image-prompt"),
            ("/render-image-edit\nMake her pants olive green", "/render-image-edit"),
            ("/draft-image-edit\nAdd more personality to the scene", "/draft-image-edit"),
            ("/search-web rust 1.85 release notes", "/search-web"),
            ("/search-picture snow leopard", "/search-picture"),
            ("/write add a conclusion", "/write"),
            ("/go budget.xlsx::row[2]", "/go"),
            ("/export pdf clean", "/export"),
            ("/preflight", "/preflight"),
        ] {
            let r = base_req(cmd_prompt, &files, &imgs);
            let p = route_turn(&r);
            assert!(
                matches!(p.mode, TurnMode::Command { ref cmd, .. } if cmd == expected_cmd),
                "expected {expected_cmd} for {cmd_prompt:?}, got {:?}",
                p.mode
            );
            cases_verified += 1;
        }

        // ── Tier 1C: Strict IntentOverride::Chat Lock (15 cases — NEVER Web/Draw/Edit/Rollback!)
        for locked_prompt in [
            "search the web for latest Rust news",
            "do a web search for Tokyo weather",
            "draw a golden retriever",
            "Create five random images of mountains",
            "render it",
            "reroll 16:9",
            "update the prompt for moss-turbo_20261217_091533_01.png to red sunset",
            "undo the last edit to notes.md",
            "rollback config.json",
            "update budget.xlsx::row[2].revenue to 9000",
            "rewrite notes.md with a shorter intro",
            "add a new row to budget.xlsx",
            "make it darker and more cinematic",
            "Can you draw 3 cyberpunk posters?",
            "What happened in the news today?",
        ] {
            let mut r = base_req(locked_prompt, &files, &imgs);
            r.override_mode = IntentOverride::Chat;
            r.active_comfy_prompt = Some("A lantern in fog");
            let p = route_turn(&r);
            assert_eq!(
                p.mode,
                TurnMode::Chat,
                "IntentOverride::Chat MUST force Chat for {locked_prompt:?}"
            );
            assert!(
                !p.run_web_search,
                "IntentOverride::Chat MUST block Web Search for {locked_prompt:?}"
            );
            assert!(
                !p.image_context_active,
                "IntentOverride::Chat MUST disable image context for {locked_prompt:?}"
            );
            assert!(
                !p.include_workspace_write_skill,
                "IntentOverride::Chat MUST withhold workspace write skill for {locked_prompt:?}"
            );
            cases_verified += 1;
        }

        // ── Tier 1C: IntentOverride::Edit / Render / Web locks (6 cases) ─────────────────────
        {
            let mut r = base_req("make the intro punchier", &files, &imgs);
            r.override_mode = IntentOverride::Edit;
            let p = route_turn(&r);
            assert!(matches!(p.mode, TurnMode::WorkspaceEdit { .. }));
            assert!(!p.run_web_search);
            assert!(p.include_workspace_write_skill);
            cases_verified += 1;

            r.override_mode = IntentOverride::Render;
            r.prompt = "A quiet alpine cabin";
            let p2 = route_turn(&r);
            assert_eq!(p2.mode, TurnMode::ComfyDrawLlm);
            assert!(!p2.include_workspace_context);
            assert!(!p2.run_web_search);
            assert_eq!(p2.preferred_diffusion_skill, Some("qwen-image"));
            cases_verified += 1;

            r.active_comfy_prompt = Some("A quiet alpine cabin");
            r.prompt = "render it 16:9";
            let p3 = route_turn(&r);
            assert_eq!(p3.mode, TurnMode::ComfyRerenderDirect);
            cases_verified += 1;

            r.override_mode = IntentOverride::Web;
            r.prompt = "explain ownership";
            let p4 = route_turn(&r);
            assert!(matches!(p4.mode, TurnMode::WebSearch { .. }));
            assert!(p4.run_web_search);
            assert!(!p4.include_workspace_context);
            cases_verified += 1;

            r.online_enabled = false;
            let p5 = route_turn(&r);
            assert_eq!(p5.mode, TurnMode::Chat);
            assert!(!p5.run_web_search);
            cases_verified += 1;

            r.override_mode = IntentOverride::Render;
            r.diffusion_enabled = false;
            let p6 = route_turn(&r);
            assert_eq!(p6.mode, TurnMode::Chat);
            cases_verified += 1;
        }

        // ── Tier 2: Direct Zero-LLM Rollback & Named Image Update (8 cases) ──────────────────
        for rb in [
            "undo the last change to notes.md",
            "revert my last edit",
            "rollback budget.xlsx",
            "undo last edit to config.json",
        ] {
            let r = base_req(rb, &files, &imgs);
            let p = route_turn(&r);
            assert!(
                matches!(p.mode, TurnMode::RollbackDirect { .. }),
                "expected RollbackDirect for {rb:?}, got {:?}",
                p.mode
            );
            assert!(p.pill_label(false).starts_with("↺ Undo"));
            cases_verified += 1;
        }
        for img_upd in [
            "Update the prompt for moss-turbo_20261217_091533_01.png to neon alley in rain",
            "Change the prompt for qwen-turbo_20261220_112233_01.png to snowy peaks",
        ] {
            let r = base_req(img_upd, &files, &imgs);
            let p = route_turn(&r);
            assert!(
                matches!(p.mode, TurnMode::ComfyImageUpdateDirect { .. }),
                "expected ComfyImageUpdateDirect for {img_upd:?}, got {:?}",
                p.mode
            );
            assert!(!p.run_web_search);
            cases_verified += 1;
        }
        // Diffusion OFF disables image asset update
        {
            let mut r = base_req(
                "Update the prompt for moss-turbo_20261217_091533_01.png to neon alley",
                &files,
                &imgs,
            );
            r.diffusion_enabled = false;
            assert!(!matches!(
                route_turn(&r).mode,
                TurnMode::ComfyImageUpdateDirect { .. }
            ));
            cases_verified += 1;
        }
        // Workspace detached disables rollback
        {
            let r = base_req("undo the last change", &[], &imgs);
            assert!(!matches!(
                route_turn(&r).mode,
                TurnMode::RollbackDirect { .. }
            ));
            cases_verified += 1;
        }

        // ── Tier 3: Explicit Web Search + Question Guard + Polite Imperatives (20 cases) ─────
        for web_q in [
            "do a web search for Rust 2024 edition",
            "search the web for GPUI release notes",
            "look up Hyprland 0.48 online",
            "can you search the web for Kyoto cherry blossoms?",
            "check online for latest ComfyUI nodes",
        ] {
            let r = base_req(web_q, &files, &imgs);
            let p = route_turn(&r);
            assert!(
                matches!(p.mode, TurnMode::WebSearch { .. }),
                "expected WebSearch for {web_q:?}, got {:?}",
                p.mode
            );
            assert!(p.run_web_search);
            assert!(!p.include_workspace_context);
            cases_verified += 1;
        }

        // Knowledge questions ALWAYS stay Chat (never draw or edit!)
        for q in [
            "What is a good color palette for a sci-fi poster?",
            "How does ComfyUI lighting work?",
            "Why should we rewrite the introduction?",
            "Could you explain how budget.xlsx formulas work?",
            "Can you tell me about the architecture of notes.md?",
            "What if we draw a dragon in chapter 2?",
            "How do I render transparent PNGs in Blender?",
            "Should I update config.json to use YAML instead?",
        ] {
            let r = base_req(q, &files, &imgs);
            let p = route_turn(&r);
            assert_eq!(
                p.mode,
                TurnMode::Chat,
                "Question Guard must keep {q:?} in Chat, got {:?}",
                p.mode
            );
            cases_verified += 1;
        }

        // Polite imperatives ARE allowed through to their true action!
        for (polite, want_draw) in [
            ("Could you draw a golden retriever in snow?", true),
            ("Can you please generate 3 watercolor landscapes?", true),
            ("Would you create an image of a vintage motorcycle?", true),
            ("Please draw 5 different retro sci-fi book covers", true),
            ("Could you update budget.xlsx::row[2].revenue to 4500?", false),
            ("Can you please edit config.json to set debug to false?", false),
            ("Would you rewrite notes.md with bullet points?", false),
        ] {
            let r = base_req(polite, &files, &imgs);
            let p = route_turn(&r);
            if want_draw {
                assert_eq!(
                    p.mode,
                    TurnMode::ComfyDrawLlm,
                    "Polite visual imperative {polite:?} must route to ComfyDrawLlm, got {:?}",
                    p.mode
                );
            } else {
                assert!(
                    matches!(p.mode, TurnMode::WorkspaceEdit { .. }),
                    "Polite edit imperative {polite:?} must route to WorkspaceEdit, got {:?}",
                    p.mode
                );
            }
            cases_verified += 1;
        }

        // ── Tier 4: False-Positive Traps & Natural Render vs Workspace Edit (20 cases) ───────
        for trap in [
            "Does the Sony A7IV have a 33mp sensor or a 24mp camera?",
            "Our GitHub CI workflow failed on macOS yesterday.",
            "This dependency change poses a serious risk to stability.",
            "Explain how a data workflow pipeline schedules tasks.",
            "The new iPhone 48mp camera shoots great low-light photos.",
            "Reviewing the deployment workflow file before release.",
            "That shortcut collision poses a real issue for Vim users.",
            "Create five JSON schema examples for our API docs.",
            "Draw up a quick comparison table of Rust vs Go.",
            "Paint a picture in words of how SQLite WAL mode works.",
        ] {
            let mut r = base_req(trap, &files, &imgs);
            r.online_enabled = false;
            let p = route_turn(&r);
            assert_eq!(
                p.mode,
                TurnMode::Chat,
                "False-positive trap {trap:?} must stay Chat, got {:?}",
                p.mode
            );
            assert!(
                !p.image_context_active,
                "False-positive trap {trap:?} must NOT arm image context"
            );
            cases_verified += 1;
        }

        for draw_req in [
            "draw a cyberpunk ramen stall in heavy rain",
            "Create five random images of vintage motorcycles",
            "generate 4 different posters of coastal lighthouses",
            "paint an oil portrait of a weathered sailor",
            "render a dramatic mountain sunrise",
        ] {
            let r = base_req(draw_req, &files, &imgs);
            let p = route_turn(&r);
            assert_eq!(
                p.mode,
                TurnMode::ComfyDrawLlm,
                "expected ComfyDrawLlm for {draw_req:?}, got {:?}",
                p.mode
            );
            assert!(!p.include_workspace_context);
            assert!(!p.include_workspace_write_skill);
            assert!(!p.run_web_search);
            cases_verified += 1;
        }

        // Pure re-render with Active Directive -> 0-tk ComfyRerenderDirect
        for rerender in ["render it", "reroll", "render it 16:9 2mp", "draw it again"] {
            let mut r = base_req(rerender, &files, &imgs);
            r.active_comfy_prompt = Some("A brass astrolabe on dark oak");
            let p = route_turn(&r);
            assert_eq!(
                p.mode,
                TurnMode::ComfyRerenderDirect,
                "expected ComfyRerenderDirect for {rerender:?}, got {:?}",
                p.mode
            );
            cases_verified += 1;
        }

        // Read-only PDF cannot be edited directly
        {
            let r = base_req("edit report.pdf to fix the typo", &files, &imgs);
            assert_eq!(route_turn(&r).mode, TurnMode::Chat);
            cases_verified += 1;
        }

        // ── Tier 5: Workflow Skill Matching & System-Prompt Coalescing (12 cases) ────────────
        assert_eq!(preferred_diffusion_skill_for_workflow(Some("moss-turbo")), Some("moss"));
        assert_eq!(preferred_diffusion_skill_for_workflow(Some("moss-quality")), Some("moss"));
        assert_eq!(preferred_diffusion_skill_for_workflow(Some("qwen-pose-turbo")), Some("qwen-image"));
        assert_eq!(preferred_diffusion_skill_for_workflow(Some("qwen-edit-quality")), Some("qwen-image"));
        assert_eq!(preferred_diffusion_skill_for_workflow(Some("flux-dev")), None);
        cases_verified += 5;

        // Single coalesced system message for Ollama/OpenAI/Gemini
        let coalesced = compile_system_messages(
            &["Skill A".into(), "Pinned Doc".into()],
            &["Active Slice".into(), "Web Snippets".into()],
            false,
        );
        assert_eq!(coalesced.len(), 1);
        assert_eq!(coalesced[0].role, "system");
        assert!(coalesced[0].content.find("Skill A").unwrap() < coalesced[0].content.find("Web Snippets").unwrap());
        cases_verified += 1;

        // Anthropic 2-block split keeps stable separate from volatile
        let split = compile_system_messages(
            &["Skill A".into(), "Pinned Doc".into()],
            &["Active Slice".into()],
            true,
        );
        assert_eq!(split.len(), 2);
        assert!(split[0].content.contains("Skill A"));
        assert!(split[1].content.contains("Active Slice"));
        cases_verified += 1;

        // append_volatile_system_context NEVER pushes web snippets ahead of core rules!
        let mut msgs_std = vec![
            ChatMessage::text("system", "Core Jinrai Rules"),
            ChatMessage::text("user", "What is new?"),
        ];
        append_volatile_system_context(&mut msgs_std, "Live Web Results", false);
        assert_eq!(msgs_std.len(), 2);
        assert!(msgs_std[0].content.starts_with("Core Jinrai Rules"));
        assert!(msgs_std[0].content.ends_with("Live Web Results"));
        cases_verified += 1;

        let mut msgs_anth = vec![
            ChatMessage::text("system", "Stable Skills"),
            ChatMessage::text("user", "What is new?"),
        ];
        append_volatile_system_context(&mut msgs_anth, "Live Web Results", true);
        assert_eq!(msgs_anth.len(), 3);
        assert_eq!(msgs_anth[0].content, "Stable Skills");
        assert_eq!(msgs_anth[1].content, "Live Web Results");
        assert_eq!(msgs_anth[2].role, "user");
        cases_verified += 1;

        // Structured table patch JSON schema + normalization
        let schema = table_patch_json_schema();
        assert_eq!(schema["type"], "object");
        assert!(schema["properties"]["ops"]["items"]["properties"]["op"]["enum"].is_array());
        let raw_json = r#"{"path":"budget.xlsx","ops":[{"op":"set_cell","row":2,"col":"revenue","value":500}]}"#;
        let wrapped = normalize_structured_table_patch_reply(raw_json);
        assert!(wrapped.starts_with("```jinrai-table\n"));
        assert!(wrapped.ends_with("\n```"));
        cases_verified += 3;

        // ── Active Image Vision Coherence (6 cases) ──────────────────────────────────────────
        {
            let mut r = base_req("Describe the active image.", &files, &imgs);
            r.active_image = Some("/tmp/qwen-pose-turbo_20261230_213005_01.png");
            r.active_comfy_prompt = Some("Stale sunflower prompt");
            r.model_supports_vision = true;
            let p = route_turn(&r);
            assert_eq!(p.mode, TurnMode::Chat);
            assert!(p.attach_active_image, "Describe the active image must auto-attach Active Image");
            assert!(!p.image_context_active, "Vision inspection must suppress stale Active Directive");
            assert!(!p.run_web_search, "Vision inspection must not trigger web search");
            assert!(p.pill_label(false).starts_with("👁 Vision"));
            cases_verified += 1;

            // Text-only model warns upfront instead of silently hallucinating
            r.model_supports_vision = false;
            let p_novis = route_turn(&r);
            assert!(!p_novis.attach_active_image);
            assert!(p_novis.vision_model_missing);
            assert_eq!(p_novis.pill_label(false), "⚠ No Vision");
            cases_verified += 1;

            // IntentOverride::Chat lock strictly disables Vision auto-attach
            r.model_supports_vision = true;
            r.override_mode = IntentOverride::Chat;
            let p_locked = route_turn(&r);
            assert!(!p_locked.attach_active_image);
            assert!(!p_locked.vision_model_missing);
            cases_verified += 1;

            // Fresh Draw request does NOT waste vision tokens attaching Active Image
            r.override_mode = IntentOverride::Auto;
            r.prompt = "draw a cyberpunk lighthouse";
            let p_draw = route_turn(&r);
            assert_eq!(p_draw.mode, TurnMode::ComfyDrawLlm);
            assert!(!p_draw.attach_active_image);
            cases_verified += 1;

            // Demonstrative question about "this image" auto-attaches
            r.prompt = "What is the lighting like in this image?";
            let p_this = route_turn(&r);
            assert!(p_this.attach_active_image);
            cases_verified += 1;

            // Direct filename mention auto-attaches
            r.prompt = "Critique qwen-pose-turbo_20261230_213005_01.png";
            let p_file = route_turn(&r);
            assert!(p_file.attach_active_image);
            cases_verified += 1;
        }

        assert!(
            cases_verified >= 100,
            "Golden matrix must cover 100+ cases, verified {cases_verified}"
        );
    }
}
