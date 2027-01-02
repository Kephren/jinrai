use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::TurnRecord;

/// A single slash command definition surfaced in the `/` command menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlashCommandSpec {
    pub cmd: &'static str,
    pub category: &'static str,
    pub description: &'static str,
    pub needs_arg: bool,
}

pub const SLASH_COMMANDS: &[SlashCommandSpec] = &[
    SlashCommandSpec {
        cmd: "/render",
        category: "Kōbō",
        description: "Re-render latest prompt card or Active Image in active ComfyUI mode",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/create-image",
        category: "Kōbō",
        description: "Send exact literal prompt directly to ComfyUI — Line 1: [settings], Line 2+: prompt",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/edit-image",
        category: "Kōbō",
        description: "Edit Active Image (1–4 refs) in ComfyUI — Line 1: [workflow] [mp] [batch], Line 2+: edit",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/pose-image",
        category: "Kōbō",
        description: "Pose Active/Subject Image(s) in ComfyUI — write SUBJECT in ALL CAPS (auto-prepended if omitted)",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/inpaint-image",
        category: "Kōbō",
        description: "Open Kōbō Inpaint on Active/target image for generative masked fill & replace",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/erase-image",
        category: "Kōbō",
        description: "Open Kōbō Erase Object (LaMa) on Active/target image for 0-prompt object removal",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/outpaint-image",
        category: "Kōbō",
        description: "Open Kōbō Outpaint Frame to expand edges or aspect ratio via ComfyUI Inpaint",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/cutout-image",
        category: "Kōbō",
        description: "Remove background from Active/target image to a transparent RGBA PNG (BiRefNet/RMBG)",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/crop-image",
        category: "Kōbō",
        description: "Open Kōbō Local Crop (0-VRAM) to save a non-destructive cropped PNG copy",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/upscale-image",
        category: "Kōbō",
        description: "Upscale Active Image in ComfyUI with optional workflow and scale override",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/render-image-prompt",
        category: "Kōbō",
        description: "Have the LLM craft a Create prompt and render an image once — Line 1: [settings], Line 2+: description",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/draft-image-prompt",
        category: "Kōbō",
        description: "Have the LLM draft or refine an image Create prompt without rendering — Line 1: [settings], Line 2+: description",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/render-image-edit",
        category: "Kōbō",
        description: "Have Vision LLM rewrite a targeted Edit prompt for the image(s) and run ComfyUI Edit — Line 1: [settings], Line 2+: edit",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/draft-image-edit",
        category: "Kōbō",
        description: "Have Vision LLM inspect the image(s) and draft a targeted Edit prompt without rendering — Line 1: [settings], Line 2+: edit",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/describe",
        category: "Vision",
        description: "Describe attached Vision image(s) or Active Image in detail (or transcribe text)",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/critique",
        category: "Vision",
        description: "Critique attached Vision image(s) or Active Image for flaws and concrete edit fixes",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/reverse-prompt",
        category: "Vision",
        description: "Reverse-engineer a ready-to-render prompt from attached Vision image(s) or Active Image",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/compare",
        category: "Vision",
        description: "Compare Deck A/B images (or 2+ attached Vision images) side-by-side with parameter diffs",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/search-web",
        category: "Web",
        description: "Search the live web and summarize pages (never renders images)",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/search-picture",
        category: "Web",
        description: "Look up real free-license photos on Wikipedia and Wikimedia Commons",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/write-file",
        category: "Workspace",
        description: "Propose an assisted edit/update to the active Workspace document (opens approval diff)",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/new-file",
        category: "Workspace",
        description: "Create one or more empty Workspace files (auto-creates session folder if needed)",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/scaffold",
        category: "Workspace",
        description: "Scaffold a structured project workspace (story, business, or novel)",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/edit-file",
        category: "Workspace",
        description: "Open a Workspace file, table grid, or node directly in the local Prompt editor (0 tokens)",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/yank",
        category: "Dataspace",
        description: "Jump to a dataspace address or range and pull that slice into the Prompt editor",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/save-file",
        category: "Workspace",
        description: "Save the latest assistant reply straight to a Workspace file",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/open-file",
        category: "Workspace",
        description: "Open a Workspace document in your external default OS application",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/go",
        category: "Dataspace",
        description: "Jump Document to any file::path, section, paragraph, sentence, word, column, row, cell, page, or slide",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/pin",
        category: "Workspace",
        description: "Pin a file or dataspace slice into the Context Pin Tray, unpin one, or clear all pins",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/format",
        category: "Dataspace",
        description: "Pretty-format or validate the active JSON, YAML, TOML, or XML file",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/table",
        category: "Tables",
        description: "Inspect or configure the active CSV/Excel table (delimiter, header, quotes, sheet, export)",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/chart",
        category: "Tables",
        description: "Render an interactive GPU/SVG chart (bar, line, area, pie, scatter) from the active table",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/filter",
        category: "Tables",
        description: "Filter active table rows non-destructively with a query expression, or clear active filter",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/history",
        category: "Workspace",
        description: "Browse .jinrai-backups/ file snapshots with colored diffs, or undo the latest file edit",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/export",
        category: "Workspace",
        description: "Export active document or entire project (`all`) to DOCX, PDF, HTML, or Markdown",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/deck",
        category: "Creative",
        description: "Switch Deck view (gallery, inspect, compare, matrix, web, spark, trash)",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/diverge",
        category: "Creative",
        description: "Generate 4 contrasting creative lenses (story, visual, or product)",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/spark",
        category: "Creative",
        description: "Roll offline creative spark cards (constraint, visual, story, palette, or all)",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/storyboard",
        category: "Creative",
        description: "Draft a 3-frame visual storyboard (pass --go to auto-render all 3 frames)",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/moodboard",
        category: "Creative",
        description: "Open or append notes, color palettes, and renders to Workspace moodboard.md",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/radar",
        category: "Writing",
        description: "Run zero-token Prose Radar on active doc (echoes, filter words, adverbs, cadence)",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/summarize",
        category: "Writing",
        description: "Summarize active chapter into outline/summaries.md for rolling continuity",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/continuity",
        category: "Writing",
        description: "Search a character, place, item, or phrase across every chapter and bible file",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/grammar",
        category: "Writing",
        description: "Run offline grammar check or change strictness profile (light, standard, strict, off)",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/proofread",
        category: "Writing",
        description: "Voice-preserving editorial review of active prompt, selection, or doc (cherry-pick diff / redlines)",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/preflight",
        category: "Writing",
        description: "Instant 0-tk Pre-Flight Proofread Checklist (typos, grammar, Comfy lint, acronyms, echoes, style-guide)",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/compact",
        category: "App",
        description: "Compact older context messages into a summary (Ctrl+Shift+K)",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/shosai",
        category: "App",
        description: "Toggle distraction-free Shosai (書斎) Writing Mode (Ctrl+Alt+Z / F11)",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/guide",
        category: "App",
        description: "Ask how to use any Jinr.ai feature or browse interactive Journey Guides",
        needs_arg: false,
    },
];

/// Backwards-compatible silent slash command aliases trimmed from the `/` autocomplete popup
/// in Phase 29. Typing any of these commands directly (or via Vim `:cmd`) continues to work.
pub const SLASH_COMMAND_ALIASES: &[SlashCommandSpec] = &[
    SlashCommandSpec {
        cmd: "/edit",
        category: "Workspace",
        description: "Alias for /edit-file",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/new",
        category: "Workspace",
        description: "Alias for /new-file",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/open",
        category: "Workspace",
        description: "Alias for /open-file",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/save",
        category: "Workspace",
        description: "Alias for /save-file",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/write",
        category: "Workspace",
        description: "Alias for /write-file",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/unpin",
        category: "Workspace",
        description: "Alias for /pin off|clear",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/undo-edit",
        category: "Workspace",
        description: "Alias for /history undo",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/validate",
        category: "Dataspace",
        description: "Alias for /format check",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/workflow",
        category: "Kōbō",
        description: "Switch active session's ComfyUI workflow preset",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/collage",
        category: "Creative",
        description: "Toggle Conversation vs Collage layout (Alt+Shift+D)",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/ws",
        category: "Workspace",
        description: "Open/toggle session Workspace & Document column (Alt+D / Alt+W)",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/copy",
        category: "App",
        description: "Copy latest snippet (or last reply) to clipboard (Ctrl+Shift+C)",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/read",
        category: "Workspace",
        description: "Discuss a Workspace document with AI (/read <file>)",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/vim",
        category: "Writing",
        description: "Toggle Vim mode in Prompt (Alt+Shift+V)",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/spell",
        category: "Writing",
        description: "Toggle live spellcheck in Prompt (Alt+Shift+S)",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/font",
        category: "App",
        description: "Open Typography & Font settings",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/manuscript",
        category: "Writing",
        description: "Show manuscript stats & chapter overview",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/commands",
        category: "App",
        description: "Open Slash Commands Help popover with clickable examples (/commands [filter])",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/help",
        category: "App",
        description: "Alias for /commands — open Slash Commands Help popover with examples",
        needs_arg: false,
    },
];

/// Returns true if `cmd` (e.g. `"/pin"` or silent alias `"/unpin"`) is a recognized slash command.
pub fn is_known_slash_command(cmd: &str) -> bool {
    SLASH_COMMANDS
        .iter()
        .chain(SLASH_COMMAND_ALIASES.iter())
        .any(|spec| spec.cmd == cmd)
}

/// Parses a leading known slash command (including backwards-compatible silent aliases).
pub fn parse_slash_command(raw: &str) -> Option<(&'static SlashCommandSpec, String)> {
    let trimmed = raw.trim();
    if !trimmed.starts_with('/') {
        return None;
    }
    let mut parts = trimmed.splitn(2, char::is_whitespace);
    let head = parts.next()?.to_lowercase();
    let arg = parts.next().unwrap_or("").trim().to_string();
    SLASH_COMMANDS
        .iter()
        .chain(SLASH_COMMAND_ALIASES.iter())
        .find(|spec| spec.cmd == head)
        .map(|spec| (spec, arg))
}

/// Returns slash commands matching a live single-token query (e.g. `/`, `/gr`, `/gmr`, `/pdf`).
/// Ranks exact prefix > command substring > fuzzy command subsequence > description match > fuzzy description.
/// Returns empty when the prompt does not start with `/` or already contains whitespace.
pub fn filter_slash_commands(raw: &str) -> Vec<&'static SlashCommandSpec> {
    let trimmed = raw.trim_start();
    if !trimmed.starts_with('/') || trimmed.contains(char::is_whitespace) {
        return Vec::new();
    }
    let low = trimmed.to_lowercase();
    if low == "/" {
        return SLASH_COMMANDS.iter().collect();
    }
    let needle = &low[1..];
    let mut ranked: Vec<(u8, usize, &'static SlashCommandSpec)> = Vec::new();
    for (orig_idx, spec) in SLASH_COMMANDS.iter().enumerate() {
        let cmd_body = spec.cmd.trim_start_matches('/');
        let desc_low = spec.description.to_lowercase();
        let tier = if spec.cmd.starts_with(&low) {
            0
        } else if cmd_body.contains(needle) {
            1
        } else if is_fuzzy_subsequence(needle, cmd_body) {
            2
        } else if desc_low.contains(needle) {
            3
        } else if is_fuzzy_subsequence(needle, &format!("{cmd_body} {desc_low}")) {
            4
        } else {
            continue;
        };
        ranked.push((tier, orig_idx, spec));
    }
    ranked.sort_by_key(|&(tier, orig_idx, _)| (tier, orig_idx));
    ranked.into_iter().map(|(_, _, spec)| spec).collect()
}

fn is_fuzzy_subsequence(needle: &str, haystack: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    let mut h_chars = haystack.chars();
    for nc in needle.chars() {
        let mut found = false;
        for hc in h_chars.by_ref() {
            if hc == nc {
                found = true;
                break;
            }
        }
        if !found {
            return false;
        }
    }
    true
}

/// Deduplicates `history` newest-first and returns fuzzy/substring ranked matches for `Ctrl+R`.
pub fn search_prompt_history(history: &[String], query: &str, limit: usize) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut deduped = Vec::new();
    for item in history.iter().rev() {
        let trimmed = item.trim();
        if !trimmed.is_empty() && seen.insert(trimmed.to_string()) {
            deduped.push(trimmed.to_string());
        }
    }
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        deduped.truncate(limit);
        return deduped;
    }
    let tokens: Vec<&str> = q.split_whitespace().collect();
    let mut scored: Vec<(i32, usize, String)> = Vec::new();
    for (recency_idx, item) in deduped.into_iter().enumerate() {
        let low = item.to_lowercase();
        if let Some(pos) = low.find(&q) {
            let bonus = if pos == 0 { 0 } else { 10 + (pos.min(200) as i32) };
            scored.push((bonus, recency_idx, item));
        } else if tokens.len() > 1 && tokens.iter().all(|t| low.contains(t)) {
            scored.push((250, recency_idx, item));
        }
    }
    scored.sort_by_key(|(score, recency, _)| (*score, *recency));
    scored
        .into_iter()
        .take(limit)
        .map(|(_, _, item)| item)
        .collect()
}

/// Source tag for predictive completions so the UI can display crisp `[spell]`/`[hist]`/`[doc]`/`[node]`/`[img]`/`[word]`/`[dict]` badges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuggestionSource {
    Spelling,
    Grammar,
    History,
    WorkspaceDoc,
    DocStructure,
    ComfyImage,
    SessionWord,
    Dictionary,
    SlashCommand,
}

impl SuggestionSource {
    pub fn tag(self) -> &'static str {
        match self {
            Self::Spelling => "spelling",
            Self::Grammar => "grammar",
            Self::History => "history",
            Self::WorkspaceDoc => "document",
            Self::DocStructure => "field",
            Self::ComfyImage => "image",
            Self::SessionWord => "word",
            Self::Dictionary => "dictionary",
            Self::SlashCommand => "command",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionItem {
    pub label: String,
    /// Full replacement text for the prompt if accepted.
    pub full_text: String,
    /// UTF-8 byte offset where the caret should land after accepting this completion.
    pub cursor_after: usize,
    /// The suffix appended to the current prompt (for Fish-style inline ghost display).
    pub ghost_suffix: String,
    pub source: SuggestionSource,
}

impl CompletionItem {
    /// Returns a crisp, full-word semantic badge for this completion item (`document`, `section`,
    /// `paragraph`, `sentence`, `word`, `column`, `row`, `cell`, `range`, `page`, `slide`,
    /// `sheet`, `line`, `field`, `option`, `command`, `spelling`, `grammar`, `history`, etc.).
    pub fn badge(&self) -> &'static str {
        match self.source {
            SuggestionSource::DocStructure => {
                let raw = self.label.trim();
                let body = raw.rsplit_once("::").map_or(raw, |(_, r)| r);
                let tail = body.rsplit_once('.').map_or(body, |(_, t)| t);
                let low = tail.to_ascii_lowercase();
                if low.starts_with("section[") || low.starts_with('#') {
                    "section"
                } else if low.starts_with("paragraph[") {
                    "paragraph"
                } else if low.starts_with("sentence[") {
                    "sentence"
                } else if low.starts_with("word[") {
                    "word"
                } else if low.starts_with("column[") {
                    "column"
                } else if low.starts_with("row[") {
                    "row"
                } else if low.starts_with("cell[") {
                    "cell"
                } else if low.starts_with("range[") {
                    "range"
                } else if low.starts_with("page[") {
                    "page"
                } else if low.starts_with("slide[") {
                    "slide"
                } else if low.starts_with("sheet[") {
                    "sheet"
                } else if low.starts_with("line[")
                    || (low.starts_with('l')
                        && low.len() >= 2
                        && low.as_bytes()[1].is_ascii_digit())
                {
                    "line"
                } else {
                    "field"
                }
            }
            SuggestionSource::SlashCommand => {
                if self.label.trim_start().starts_with('/') {
                    "command"
                } else {
                    "option"
                }
            }
            other => other.tag(),
        }
    }
}

#[derive(Debug, Default)]
pub struct PredictiveContext<'a> {
    pub prompt: &'a str,
    /// Caret byte offset within `prompt` (`None` = end of `prompt`).
    pub cursor: Option<usize>,
    pub history: &'a [String],
    pub session_vocab: &'a [String],
    /// Pass non-empty ONLY when the Document column is open!
    pub workspace_docs: &'a [String],
    /// Structural symbols from the active focused document (keys, paths, XML tags, table sheets/columns, headings).
    /// Pass non-empty ONLY when the Document column is open and a document is active!
    pub doc_structures: &'a [String],
    /// Pass non-empty ONLY when Diffusion is enabled!
    pub comfy_images: &'a [String],
    /// Spelling corrections for the active word at `cursor` (when spellcheck flags it).
    pub spell_suggestions: &'a [String],
    /// Prefix completions from the full English + personal + tech dictionary (`JinraiSpellChecker::complete_prefix`).
    pub dict_completions: &'a [String],
}

/// Extracts frequency-ranked vocabulary tokens (>= 3 chars) from session turns & prompt history.
pub fn extract_session_vocab(turns: &[TurnRecord], history: &[String], limit: usize) -> Vec<String> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut ingest = |text: &str, weight: usize| {
        for raw in text.split(|c: char| {
            !(c.is_alphanumeric() || c == '_' || c == '-' || c == '.' || c == '/')
        }) {
            let tok = raw.trim_matches(|c: char| c == '.' || c == '-' || c == '/');
            if tok.len() >= 3 && tok.len() <= 48 && tok.chars().any(|c| c.is_alphabetic()) {
                *counts.entry(tok.to_string()).or_insert(0) += weight;
            }
        }
    };

    for h in history {
        ingest(h, 3);
    }
    for t in turns.iter().rev().take(40) {
        ingest(&t.content, if t.role == "user" { 2 } else { 1 });
    }

    let mut ranked: Vec<(usize, String)> = counts.into_iter().map(|(k, v)| (v, k)).collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    ranked.into_iter().take(limit).map(|(_, w)| w).collect()
}

/// Sanitizes a session name into the per-session ComfyUI subfolder name (matching `ollama-gui`).
pub fn sanitize_session_folder(session_name: &str) -> String {
    let mut out = String::with_capacity(session_name.len());
    let mut prev_us = false;
    for ch in session_name.chars() {
        if ch.is_ascii_alphanumeric() || ch == '.' || ch == '_' || ch == '-' {
            out.push(ch);
            prev_us = false;
        } else if !prev_us {
            out.push('_');
            prev_us = true;
        }
    }
    let trimmed = out.trim_matches(|c| c == '.' || c == '_' || c == '-');
    if trimmed.is_empty() {
        "default".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Extracts newest-first unique image filenames referenced in a session's turns (e.g. ComfyUI renders).
pub fn extract_session_turn_images(turns: &[TurnRecord], limit: usize) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for t in turns.iter().rev() {
        for path in crate::thumbs::extract_local_file_paths(&t.content) {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase())
                .unwrap_or_default();
            if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp") {
                continue;
            }
            if let Some(name) = path.file_name().and_then(|n| n.to_str())
                && seen.insert(name.to_lowercase())
            {
                out.push(name.to_string());
                if out.len() >= limit {
                    return out;
                }
            }
        }
    }
    out
}

/// Lists newest-first ComfyUI generated images for a session (for Diffusion-gated autocomplete).
pub fn list_comfy_session_images(
    output_dir: &str,
    session_name: &str,
    limit: usize,
) -> Vec<String> {
    let expanded = expand_tilde(output_dir);
    let sess_dir = expanded.join(sanitize_session_folder(session_name));
    let Ok(entries) = std::fs::read_dir(&sess_dir) else {
        return Vec::new();
    };
    let mut scored = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp") {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let mtime = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok();
        scored.push((mtime, name.to_string()));
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored.into_iter().take(limit).map(|(_, n)| n).collect()
}

fn expand_tilde(raw: &str) -> PathBuf {
    if let Some(rest) = raw.strip_prefix("~/")
        && let Some(home) = std::env::var_os("HOME")
    {
        return Path::new(&home).join(rest);
    }
    PathBuf::from(raw)
}

/// Extracts the active whitespace-delimited token `(start, end, slice)` at byte offset `cursor`.
pub fn token_at_cursor(prompt: &str, cursor: usize) -> (usize, usize, &str) {
    let mut cur = cursor.min(prompt.len());
    while cur > 0 && !prompt.is_char_boundary(cur) {
        cur -= 1;
    }
    let mut start = cur;
    for (idx, ch) in prompt[..cur].char_indices().rev() {
        if ch.is_whitespace() {
            break;
        }
        start = idx;
    }
    let mut end = cur;
    for (rel, ch) in prompt[cur..].char_indices() {
        if ch.is_whitespace() {
            break;
        }
        end = cur + rel + ch.len_utf8();
    }
    (start, end, &prompt[start..end])
}

fn expects_workspace_doc_arg(before_tok: &str) -> bool {
    let trimmed = before_tok.trim();
    if matches!(
        trimmed,
        "/go"
            | "/yank"
            | "/edit-file"
            | "/edit"
            | "/read"
            | "/open-file"
            | "/open"
            | "/save-file"
            | "/save"
    ) {
        return true;
    }
    let words: Vec<String> = trimmed
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase())
        .filter(|w| !w.is_empty())
        .collect();
    let Some(last) = words.last().map(String::as_str) else {
        return false;
    };
    if matches!(last, "file" | "doc" | "document" | "markdown") {
        return true;
    }
    if matches!(last, "in" | "into" | "from" | "of") && words.len() >= 2 {
        return words.iter().any(|w| {
            matches!(
                w.as_str(),
                "update"
                    | "edit"
                    | "change"
                    | "replace"
                    | "rename"
                    | "rewrite"
                    | "revise"
                    | "modify"
                    | "fix"
                    | "add"
                    | "insert"
                    | "append"
                    | "remove"
                    | "delete"
                    | "save"
                    | "write"
                    | "read"
                    | "open"
                    | "summarize"
                    | "review"
                    | "title"
                    | "heading"
                    | "section"
                    | "file"
                    | "doc"
                    | "document"
            )
        });
    }
    false
}

fn expects_comfy_image_arg(before_tok: &str) -> bool {
    let words: Vec<String> = before_tok
        .trim()
        .split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| !(c.is_alphanumeric() || c == '-'))
                .to_lowercase()
        })
        .filter(|w| !w.is_empty())
        .collect();
    let Some(last) = words.last().map(String::as_str) else {
        return false;
    };
    if matches!(last, "image" | "img" | "render" | "picture" | "pic" | "photo") {
        return true;
    }
    if matches!(last, "for" | "of" | "on") && words.len() >= 2 {
        return words.iter().any(|w| {
            matches!(
                w.as_str(),
                "prompt"
                    | "image"
                    | "img"
                    | "render"
                    | "rerender"
                    | "re-render"
                    | "redraw"
                    | "pic"
                    | "picture"
                    | "photo"
            )
        });
    }
    false
}

fn has_structural_cue(tok: &str) -> bool {
    tok.contains("::")
        || tok.contains('.')
        || tok.contains('_')
        || tok.contains('[')
        || tok.contains('<')
        || tok.contains('/')
        || tok.contains('!')
        || tok.contains('#')
        || tok.contains('"')
}

fn expects_doc_structure_arg(before_tok: &str) -> bool {
    let trimmed = before_tok.trim();
    if matches!(
        trimmed,
        "/go" | "/yank" | "/edit-file" | "/edit" | "/path" | "/page" | "/table sheet"
    ) {
        return true;
    }
    let last = trimmed
        .split_whitespace()
        .last()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase());
    matches!(
        last.as_deref(),
        Some(
            "path"
                | "node"
                | "key"
                | "field"
                | "tag"
                | "column"
                | "sheet"
                | "section"
                | "paragraph"
                | "sentence"
                | "word"
                | "slide"
                | "page"
                | "row"
                | "cell"
        )
    )
}

/// True when `sym` starts with `typed` and the very next character is a structural separator
/// (`_`, `.`, `[`, `/`, `!`, `>`, `:`) — enabling Fish-style progressive completion:
/// `colu` -> `column` (English first) -> `Tab` -> `column_1` (delimiter extension).
fn is_delimiter_extension(sym: &str, typed: &str) -> bool {
    if typed.len() < 3 || sym.len() <= typed.len() {
        return false;
    }
    let sym_low = sym.to_lowercase();
    let typed_low = typed.to_lowercase();
    if !sym_low.starts_with(&typed_low) || !sym.is_char_boundary(typed.len()) {
        return false;
    }
    matches!(
        sym[typed.len()..].chars().next(),
        Some('_' | '.' | '[' | '/' | '!' | '>' | ':')
    )
}

fn structural_segment_depth(sym: &str) -> usize {
    sym.chars()
        .filter(|&c| matches!(c, '.' | '[' | '/' | '!'))
        .count()
}

/// Computes ranked predictive completions for both Fish-style ghost text and `Ctrl+Space`.
/// Strictly filters by what the user is currently typing at the cursor (never dumps unfiltered
/// lists of filenames or words). Workspace docs and ComfyUI images are included ONLY when
/// provided by the caller (gated on `doc_col_open` and `diffusion_enabled`).
pub fn suggest_completions(ctx: &PredictiveContext<'_>, limit: usize) -> Vec<CompletionItem> {
    let prompt = ctx.prompt;
    let mut results: Vec<CompletionItem> = Vec::new();
    let mut seen_full = HashSet::new();

    if prompt.is_empty() {
        return results;
    }

    let mut cursor = ctx.cursor.unwrap_or(prompt.len()).min(prompt.len());
    while cursor > 0 && !prompt.is_char_boundary(cursor) {
        cursor -= 1;
    }
    let at_end = cursor == prompt.len();

    // 1. Slash-command completion when typing `/...` as the first token
    if at_end && prompt.trim_start().starts_with('/') && !prompt.trim_start().contains(char::is_whitespace) {
        let lead_ws_len = prompt.len() - prompt.trim_start().len();
        let lead_ws = &prompt[..lead_ws_len];
        let tok = prompt.trim_start();
        for spec in filter_slash_commands(prompt) {
            let replacement = if spec.needs_arg {
                format!("{lead_ws}{} ", spec.cmd)
            } else {
                format!("{lead_ws}{}", spec.cmd)
            };
            let suffix = spec
                .cmd
                .strip_prefix(&tok.to_lowercase())
                .map(|rest| {
                    if spec.needs_arg {
                        format!("{rest} ")
                    } else {
                        rest.to_string()
                    }
                })
                .unwrap_or_default();
            let cur_after = replacement.len();
            if seen_full.insert(replacement.clone()) {
                results.push(CompletionItem {
                    label: format!("{} — {}", spec.cmd, spec.description),
                    full_text: replacement,
                    cursor_after: cur_after,
                    ghost_suffix: suffix,
                    source: SuggestionSource::SlashCommand,
                });
            }
        }
        results.truncate(limit);
        return results;
    }

    let (word_start, word_end, full_tok) = token_at_cursor(prompt, cursor);
    let typed_tok = &prompt[word_start..cursor];
    let before_tok = &prompt[..word_start];
    let after_tok = &prompt[word_end..];
    let typed_low = typed_tok.to_lowercase();
    let prompt_low = prompt.to_lowercase();

    // Preserve leading/trailing punctuation around alphabetic words (e.g. `(wonderfu` -> `(wonderful`, `recieve,` -> `receive,`)
    let lead_punct_len = full_tok
        .find(|c: char| c.is_alphanumeric() || c == '@' || c == '/')
        .unwrap_or(full_tok.len());
    let core_and_trail = &full_tok[lead_punct_len..];
    let trail_punct_start = core_and_trail
        .rfind(|c: char| c.is_alphanumeric() || c == '\'' || c == '’')
        .map(|i| i + core_and_trail[i..].chars().next().map_or(1, char::len_utf8))
        .unwrap_or(core_and_trail.len());
    let lead_punct = &full_tok[..lead_punct_len];
    let trail_punct = &core_and_trail[trail_punct_start..];
    let core_typed = if cursor > word_start + lead_punct_len {
        prompt[word_start + lead_punct_len..cursor]
            .trim_end_matches(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '’'))
    } else {
        ""
    };
    let core_typed_low = core_typed.to_lowercase();

    let push_word_item = |results: &mut Vec<CompletionItem>,
                          seen_full: &mut HashSet<String>,
                          word: &str,
                          source: SuggestionSource,
                          allow_ghost: bool| {
        let replaced = format!("{lead_punct}{word}{trail_punct}");
        let full_text = format!("{before_tok}{replaced}{after_tok}");
        // Place caret right after the completed word (before any trailing punctuation like `,` or `.`)
        let cur_after = word_start + lead_punct.len() + word.len();
        let w_low = word.to_lowercase();
        let ghost_suffix = if allow_ghost
            && at_end
            && trail_punct.is_empty()
            && !core_typed_low.is_empty()
            && w_low.starts_with(&core_typed_low)
            && word.len() > core_typed.len()
        {
            word[core_typed.len()..].to_string()
        } else {
            String::new()
        };
        if seen_full.insert(full_text.clone()) {
            results.push(CompletionItem {
                label: word.to_string(),
                full_text,
                cursor_after: cur_after,
                ghost_suffix,
                source,
            });
        }
    };

    // 2. High-confidence typo fixes (e.g. `teh` -> `the`, `recieve` -> `receive`, or any typo with no prefix match)
    let mut deferred_spell: Vec<&String> = Vec::new();
    if !full_tok.is_empty() && !ctx.spell_suggestions.is_empty() {
        for sugg in ctx.spell_suggestions.iter().take(6) {
            let s_low = sugg.to_lowercase();
            let is_top_typo = ctx.dict_completions.is_empty()
                || (!core_typed_low.is_empty()
                    && crate::spell::damerau_levenshtein(&core_typed_low, &s_low) == 1
                    && s_low.chars().count() <= core_typed_low.chars().count());
            if is_top_typo {
                push_word_item(&mut results, &mut seen_full, sugg, SuggestionSource::Spelling, false);
            } else {
                deferred_spell.push(sugg);
            }
        }
    }

    // 3. Fish-style whole-prompt history prefix match (only when caret is at end & >= 2 chars typed)
    // Skip stale unqualified `/yank <node>`, `/go <node>`, `/edit <node>` history from a different file
    // when the active document has live structural symbols and that node doesn't exist in the active file!
    if at_end && prompt.len() >= 2 {
        let mut hist_added = 0usize;
        for h in ctx.history.iter().rev() {
            let trimmed = h.trim();
            if trimmed.len() > prompt.len()
                && trimmed.to_lowercase().starts_with(&prompt_low)
                && seen_full.insert(trimmed.to_string())
            {
                // Never recycle invalid 0-based tabular/document axes from history into autocomplete
                // unless the active document literally defines that exact structural symbol.
                let t_low = trimmed.to_ascii_lowercase();
                let has_zero_axis = [
                    "column[0]",
                    "row[0]",
                    "section[0]",
                    "paragraph[0]",
                    "sentence[0]",
                    "word[0]",
                    "page[0]",
                    "slide[0]",
                ]
                    .iter()
                    .any(|pat| {
                        t_low.contains(pat)
                            && !ctx
                                .doc_structures
                                .iter()
                                .any(|s| s.to_ascii_lowercase().contains(pat))
                    });
                if has_zero_axis {
                    continue;
                }
                if !ctx.doc_structures.is_empty()
                    && let Some((spec, arg)) = parse_slash_command(trimmed)
                    && matches!(spec.cmd, "/go" | "/yank" | "/edit-file" | "/edit")
                {
                    let arg_trim = arg.trim();
                    if !arg_trim.is_empty() && !arg_trim.contains("::") {
                        let arg_low = arg_trim.to_ascii_lowercase();
                        let matches_active_node = ctx.doc_structures.iter().any(|s| {
                            let sl = s.to_ascii_lowercase();
                            sl == arg_low
                                || sl.starts_with(&arg_low)
                                || sl.strip_prefix('<').and_then(|x| x.strip_suffix('>'))
                                    == Some(arg_low.as_str())
                        });
                        let matches_doc_name = ctx
                            .workspace_docs
                            .iter()
                            .any(|d| d.eq_ignore_ascii_case(arg_trim));
                        if !matches_active_node && !matches_doc_name {
                            continue;
                        }
                    }
                }
                let suffix = trimmed[prompt.len()..].to_string();
                let cur_after = trimmed.len();
                results.push(CompletionItem {
                    label: trimmed.to_string(),
                    full_text: trimmed.to_string(),
                    cursor_after: cur_after,
                    ghost_suffix: suffix,
                    source: SuggestionSource::History,
                });
                hist_added += 1;
                if hist_added >= 3 {
                    break;
                }
            }
        }
    }

    // 4. Workspace document path matches (prefix-ranked; filtered by typed chars, or after explicit file cues like `in `, `file `, `@`, `/go `, `/yank `, `/edit `)
    let has_at_prefix = typed_tok.starts_with('@');
    let has_double_colon = typed_tok.contains("::");
    let doc_needle = if has_at_prefix {
        &typed_tok[1..]
    } else {
        typed_tok
    };
    let doc_needle_low = doc_needle.to_lowercase();
    let allow_empty_doc_list =
        has_at_prefix || (typed_tok.is_empty() && expects_workspace_doc_arg(before_tok));
    let exact_workspace_doc_typed = !has_double_colon
        && !doc_needle.is_empty()
        && ctx.workspace_docs.iter().any(|d| {
            d.eq_ignore_ascii_case(doc_needle)
                || Path::new(d)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case(doc_needle))
        });
    if !has_double_colon
        && !ctx.workspace_docs.is_empty()
        && (!doc_needle_low.is_empty() || allow_empty_doc_list)
    {
        let mut ranked_docs: Vec<(u8, &String)> = Vec::new();
        for doc in ctx.workspace_docs {
            if doc == doc_needle {
                continue;
            }
            let doc_low = doc.to_lowercase();
            let rank = if doc_needle_low.is_empty() {
                Some(2)
            } else if doc_low.starts_with(&doc_needle_low) {
                Some(0)
            } else if Path::new(doc)
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.to_lowercase().starts_with(&doc_needle_low))
                .unwrap_or(false)
            {
                Some(1)
            } else if doc_needle_low.len() >= 2 && doc_low.contains(&doc_needle_low) {
                Some(2)
            } else {
                None
            };
            if let Some(r) = rank {
                ranked_docs.push((r, doc));
            }
        }
        ranked_docs.sort_by_key(|(r, _)| *r);
        let max_docs = if doc_needle_low.is_empty()
            && expects_doc_structure_arg(before_tok)
            && !ctx.doc_structures.is_empty()
        {
            4
        } else {
            ranked_docs.len()
        };
        for (_, doc) in ranked_docs.into_iter().take(max_docs) {
            let doc_low = doc.to_lowercase();
            let inserted = if has_at_prefix {
                format!("@{doc}")
            } else {
                doc.clone()
            };
            let full_text = format!("{before_tok}{inserted}{after_tok}");
            let cur_after = word_start + inserted.len();
            let ghost_suffix =
                if at_end && !doc_needle_low.is_empty() && doc_low.starts_with(&doc_needle_low) {
                    doc[doc_needle.len()..].to_string()
                } else {
                    String::new()
                };
            if seen_full.insert(full_text.clone()) {
                results.push(CompletionItem {
                    label: inserted,
                    full_text,
                    cursor_after: cur_after,
                    ghost_suffix,
                    source: SuggestionSource::WorkspaceDoc,
                });
            }
        }
    }

    // 5. Session ComfyUI image matches (prefix-ranked; filtered by typed chars, or after explicit image cues like `prompt for `, `image `)
    let allow_empty_img_list = typed_tok.is_empty() && expects_comfy_image_arg(before_tok);
    if !ctx.comfy_images.is_empty() && (!typed_low.is_empty() || allow_empty_img_list) {
        let mut ranked_imgs: Vec<(u8, &String)> = Vec::new();
        for img in ctx.comfy_images {
            if img == typed_tok {
                continue;
            }
            let img_low = img.to_lowercase();
            let rank = if typed_low.is_empty() {
                Some(2)
            } else if img_low.starts_with(&typed_low) {
                Some(0)
            } else if typed_low.len() >= 2 && img_low.contains(&typed_low) {
                Some(1)
            } else {
                None
            };
            if let Some(r) = rank {
                ranked_imgs.push((r, img));
            }
        }
        ranked_imgs.sort_by_key(|(r, _)| *r);
        for (_, img) in ranked_imgs {
            let img_low = img.to_lowercase();
            let full_text = format!("{before_tok}{img}{after_tok}");
            let cur_after = word_start + img.len();
            let ghost_suffix = if at_end && !typed_low.is_empty() && img_low.starts_with(&typed_low)
            {
                img[typed_tok.len()..].to_string()
            } else {
                String::new()
            };
            if seen_full.insert(full_text.clone()) {
                results.push(CompletionItem {
                    label: img.clone(),
                    full_text,
                    cursor_after: cur_after,
                    ghost_suffix,
                    source: SuggestionSource::ComfyImage,
                });
            }
        }
    }

    // 5.5. Focus-scoped & cross-file (`file::...`) structural symbols (English-first progressive completion!):
    // - Fish-style `file` -> `file::` -> `file::node` -> `file::node.child` progression!
    // - Tier 1 (before English words): when typing `file::...`, OR an explicit structural cue (`_`, `.`, `[`, `<`, `/`, `!`, `#`, `"`),
    //   OR already completed the stem right before a separator (`column` -> `column_1`, `pricing` -> `pricing.tiers`),
    //   OR after `/go` / `/yank` / `/edit` / `sheet` / `column` cues with empty token.
    // - Tier 2 (AFTER English dictionary words): plain prefix matches (`colu` -> English `column` wins first, `column_1` follows).
    let (file_anchor_prefix, struct_typed) = if let Some(dc_pos) = typed_tok.find("::") {
        (Some(&typed_tok[..dc_pos]), &typed_tok[dc_pos + 2..])
    } else {
        (None, typed_tok)
    };
    let struct_typed_low = struct_typed.to_lowercase();
    let struct_cue = has_structural_cue(typed_tok);
    let allow_empty_struct_list = file_anchor_prefix.is_some()
        || (typed_tok.is_empty() && expects_doc_structure_arg(before_tok));

    // Fish-style `file.ext` -> `file.ext::` continuation right after a workspace filename is completed
    if exact_workspace_doc_typed && !has_at_prefix {
        let with_dc = format!("{typed_tok}::");
        let full_text = format!("{before_tok}{with_dc}{after_tok}");
        let cur_after = word_start + with_dc.len();
        if seen_full.insert(full_text.clone()) {
            results.push(CompletionItem {
                label: with_dc,
                full_text,
                cursor_after: cur_after,
                ghost_suffix: if at_end { "::".to_string() } else { String::new() },
                source: SuggestionSource::DocStructure,
            });
        }
    }

    let mut deferred_structures: Vec<(u8, usize, &String)> = Vec::new();
    if !ctx.doc_structures.is_empty()
        && !has_at_prefix
        && (!struct_typed_low.is_empty() || allow_empty_struct_list)
    {
        let mut tier1: Vec<(u8, usize, &String)> = Vec::new();
        for sym in ctx.doc_structures {
            if sym == struct_typed {
                continue;
            }
            let sym_low = sym.to_lowercase();
            let is_prefix = !struct_typed_low.is_empty() && sym_low.starts_with(&struct_typed_low);
            let is_sub =
                !is_prefix && struct_typed_low.len() >= 2 && sym_low.contains(&struct_typed_low);
            let depth = structural_segment_depth(sym);

            if allow_empty_struct_list && struct_typed_low.is_empty() {
                tier1.push((0, depth, sym));
            } else if is_prefix {
                if file_anchor_prefix.is_some()
                    || struct_cue
                    || is_delimiter_extension(sym, struct_typed)
                {
                    tier1.push((0, depth, sym));
                } else {
                    deferred_structures.push((0, depth, sym));
                }
            } else if is_sub && (file_anchor_prefix.is_some() || struct_cue) {
                tier1.push((1, depth, sym));
            } else if is_sub {
                deferred_structures.push((1, depth, sym));
            }
        }
        tier1.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.2.len().cmp(&b.2.len()))
                .then_with(|| a.2.cmp(b.2))
        });
        for (rank, _, sym) in tier1 {
            let sym_low = sym.to_lowercase();
            let rendered_sym = if let Some(fp) = file_anchor_prefix {
                format!("{fp}::{sym}")
            } else {
                sym.clone()
            };
            let full_text = format!("{before_tok}{rendered_sym}{after_tok}");
            let cur_after = word_start + rendered_sym.len();
            let ghost_suffix = if at_end && rank == 0 {
                if file_anchor_prefix.is_some() {
                    if struct_typed_low.is_empty() {
                        sym.clone()
                    } else if sym_low.starts_with(&struct_typed_low)
                        && sym.is_char_boundary(struct_typed.len())
                    {
                        sym[struct_typed.len()..].to_string()
                    } else {
                        String::new()
                    }
                } else if !struct_typed_low.is_empty()
                    && (struct_typed.len() >= 2 || struct_cue)
                    && sym_low.starts_with(&struct_typed_low)
                    && sym.is_char_boundary(struct_typed.len())
                {
                    sym[struct_typed.len()..].to_string()
                } else {
                    String::new()
                }
            } else {
                String::new()
            };
            if seen_full.insert(full_text.clone()) {
                results.push(CompletionItem {
                    label: rendered_sym,
                    full_text,
                    cursor_after: cur_after,
                    ghost_suffix,
                    source: SuggestionSource::DocStructure,
                });
            }
        }
    }

    // 6. Session vocabulary word completions (strictly prefix-filtered by typed chars >= 1)
    if !core_typed.is_empty() && !has_at_prefix {
        for word in ctx.session_vocab {
            let w_low = word.to_lowercase();
            if word.len() > core_typed.len() && w_low.starts_with(&core_typed_low) {
                push_word_item(
                    &mut results,
                    &mut seen_full,
                    word,
                    SuggestionSource::SessionWord,
                    core_typed.len() >= 2,
                );
            }
        }
    }

    // 7. Full Hunspell + personal + tech dictionary prefix completions (`wonderfu` -> `wonderful`, `wonderfully`)
    if !core_typed.is_empty() && !has_at_prefix && !ctx.dict_completions.is_empty() {
        for word in ctx.dict_completions {
            if word.eq_ignore_ascii_case(core_typed) {
                continue;
            }
            push_word_item(
                &mut results,
                &mut seen_full,
                word,
                SuggestionSource::Dictionary,
                core_typed.chars().count() >= 3,
            );
        }
    }

    // 7.5. Deferred active-document structural symbols (strictly AFTER English dictionary words so prose stays calm!)
    if !deferred_structures.is_empty() {
        deferred_structures.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.2.len().cmp(&b.2.len()))
                .then_with(|| a.2.cmp(b.2))
        });
        for (rank, _, sym) in deferred_structures {
            let sym_low = sym.to_lowercase();
            let full_text = format!("{before_tok}{sym}{after_tok}");
            let cur_after = word_start + sym.len();
            let ghost_suffix = if at_end
                && rank == 0
                && typed_tok.len() >= 3
                && sym_low.starts_with(&typed_low)
                && sym.is_char_boundary(typed_tok.len())
            {
                sym[typed_tok.len()..].to_string()
            } else {
                String::new()
            };
            if seen_full.insert(full_text.clone()) {
                results.push(CompletionItem {
                    label: sym.clone(),
                    full_text,
                    cursor_after: cur_after,
                    ghost_suffix,
                    source: SuggestionSource::DocStructure,
                });
            }
        }
    }

    // 8. Remaining spelling corrections (deduplicated against exact prefix completions)
    for sugg in deferred_spell {
        push_word_item(
            &mut results,
            &mut seen_full,
            sugg,
            SuggestionSource::Spelling,
            false,
        );
    }

    results.truncate(limit);
    results
}

/// Returns the single best Fish-style inline ghost suggestion (only when there is a non-empty suffix).
pub fn compute_ghost_suggestion(ctx: &PredictiveContext<'_>) -> Option<CompletionItem> {
    if ctx.prompt.trim().is_empty() {
        return None;
    }
    suggest_completions(ctx, 8)
        .into_iter()
        .find(|item| !item.ghost_suffix.is_empty())
}

/// Built-in multimodal Vision quick actions / slash commands (`/describe`, `/critique`, `/reverse-prompt`, `/compare`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisionActionKind {
    Describe,
    Critique,
    ReversePrompt,
    Compare,
}

impl VisionActionKind {
    pub fn slash_cmd(self) -> &'static str {
        match self {
            Self::Describe => "/describe",
            Self::Critique => "/critique",
            Self::ReversePrompt => "/reverse-prompt",
            Self::Compare => "/compare",
        }
    }
}

/// Builds `(system_prompt, user_prompt)` for `/describe`, `/critique`, and `/reverse-prompt`.
/// When `kind == VisionActionKind::ReversePrompt`, parses an optional leading target generator
/// (`qwen`, `moss`, `flux`, `sdxl`, `general`) or infers it from `active_workflow_stem`, and
/// instructs the model to emit a clean fenced ```` ```prompt ```` block so Jinr.ai auto-syncs it
/// straight into the Living Active Image Prompt.
pub fn build_vision_action_prompts(
    kind: VisionActionKind,
    arg: &str,
    active_workflow_stem: Option<&str>,
) -> (String, String) {
    let trimmed = arg.trim();
    match kind {
        VisionActionKind::Describe => {
            let user_prompt = if trimmed.is_empty() {
                "/describe".to_string()
            } else {
                format!("/describe {trimmed}")
            };
            let focus_clause = if trimmed.is_empty() {
                "Cover: (1) main subject & action, (2) setting & composition/framing, (3) lighting, mood & color palette, (4) notable textures/details, and (5) exact verbatim transcription of any clearly legible text or signage."
                    .to_string()
            } else {
                format!(
                    "Focus specifically on the user's requested angle: \"{trimmed}\". Still stay strictly grounded in what is visibly present in the image(s)."
                )
            };
            let sys = format!(
                "You are a sharp, accurate visual analyst. Describe ONLY what is genuinely visible in the attached image(s)—never invent unseen objects or guess illegible text (mark unclear text as [illegible]). {focus_clause} Keep formatting clean and scannable."
            );
            (sys, user_prompt)
        }
        VisionActionKind::Critique => {
            let user_prompt = if trimmed.is_empty() {
                "/critique".to_string()
            } else {
                format!("/critique {trimmed}")
            };
            let focus_clause = if trimmed.is_empty() {
                "Inspect composition & framing, lighting & contrast, anatomy/hands/faces (if present), perspective & spatial coherence, materials/textures, and any AI artifacts or typography errors."
                    .to_string()
            } else {
                format!(
                    "Prioritize the user's critique focus: \"{trimmed}\", while still flagging any obvious glaring visual flaws."
                )
            };
            let sys = format!(
                "You are a candid, practical art director and visual QC reviewer. Evaluate the attached image(s) honestly without fluff. {focus_clause}\n\nStructure your reply cleanly:\n1. **What Works** (2–3 concrete strengths)\n2. **Issues & Flaws** (specific, localized observations—where in the frame each issue appears)\n3. **Actionable Fixes** (concise edit instructions ready for ComfyUI Image Edit `/edit-image` or prompt refinement)."
            );
            (sys, user_prompt)
        }
        VisionActionKind::ReversePrompt => {
            let mut parts = trimmed.splitn(2, char::is_whitespace);
            let first = parts.next().unwrap_or("").trim();
            let rest = parts.next().unwrap_or("").trim();
            let known_targets = ["qwen", "moss", "flux", "sdxl", "general"];
            let (explicit_target, notes) =
                if known_targets.iter().any(|t| t.eq_ignore_ascii_case(first)) {
                    (Some(first.to_ascii_lowercase()), rest)
                } else {
                    (None, trimmed)
                };
            let inferred_target = explicit_target.unwrap_or_else(|| {
                let wf = active_workflow_stem.unwrap_or("").to_ascii_lowercase();
                if wf.contains("qwen") {
                    "qwen".to_string()
                } else if wf.contains("moss") {
                    "moss".to_string()
                } else if wf.contains("flux") {
                    "flux".to_string()
                } else if wf.contains("sdxl") {
                    "sdxl".to_string()
                } else {
                    "general".to_string()
                }
            });
            let style_guidance = match inferred_target.as_str() {
                "qwen" => "Target style: **Qwen-Image**. Write rich, layout-aware natural-language prose describing exact spatial composition (foreground/midground/background), lighting direction, lens/medium, textures, color palette, and exact quoted typography (if any text appears) with font style and placement. Avoid comma-salad tag spam and avoid buzzwords like '8k, masterpiece, best quality'.",
                "moss" => "Target style: **MOSS-Image**. Write a lean, cohesive natural-language caption (one tight descriptive paragraph) capturing subject, pose/action, environment, lighting, lens/medium, and color mood cleanly. Avoid keyword lists, weighting syntax, or filler buzzwords.",
                "flux" => "Target style: **FLUX**. Write vivid, natural photographic or illustrative prose specifying subject, camera angle, focal length/depth of field, lighting quality, atmosphere, and material detail. Avoid quality-tag lists.",
                "sdxl" => "Target style: **SDXL**. Write a crisp, concrete visual prompt combining clear subject/scene description with medium, lighting, lens/framing, and palette cues without redundant fluff.",
                _ => "Target style: **General modern diffusion model**. Write clear, concrete natural-language visual prose covering subject, composition, environment, lighting, camera/medium, textures, and color palette—no quality-tag buzzword spam.",
            };
            let notes_clause = if notes.is_empty() {
                String::new()
            } else {
                format!("\nApply the user's requested adaptation/emphasis: \"{notes}\".")
            };
            let user_prompt = if trimmed.is_empty() {
                "/reverse-prompt".to_string()
            } else {
                format!("/reverse-prompt {trimmed}")
            };
            let sys = format!(
                "You are an expert image-to-prompt engineer. Analyze the attached image(s) carefully and reverse-engineer a single ready-to-render text-to-image prompt that faithfully recreates the visual look, framing, lighting, materials, and mood.{notes_clause}\n\n{style_guidance}\n\nOutput format:\n1. Start with ONE fenced prompt block using exactly ```` ```prompt ```` containing ONLY the clean, directly renderable prompt text (no labels, no markdown headers, no negative prompt inside the block).\n2. Below the fence, add 2–4 brief bullet points noting key camera/lighting/palette choices so the user can tweak them easily."
            );
            (sys, user_prompt)
        }
        VisionActionKind::Compare => {
            let user_prompt = if trimmed.is_empty() {
                "/compare".to_string()
            } else {
                format!("/compare {trimmed}")
            };
            let focus_clause = if trimmed.is_empty() {
                "Compare composition & framing, lighting & color grading, subject fidelity & anatomy/details, sharpness/artifacts, and overall aesthetic impact."
                    .to_string()
            } else {
                format!(
                    "Focus the comparison primarily on the user's criteria: \"{trimmed}\", while still noting any major visual differences."
                )
            };
            let sys = format!(
                "You are an eagle-eyed visual director comparing multiple attached images in order (Image 1 = A, Image 2 = B, etc.). Stay strictly grounded in what is actually visible in each image. {focus_clause}\n\nStructure your comparison cleanly:\n1. **Key Visual Differences** (concrete side-by-side differences between Image A/1 and Image B/2)\n2. **Strengths & Weaknesses** (what each image does better or worse)\n3. **Verdict & Next Step** (which image is stronger overall and what specific elements to keep or borrow for the next render/edit)."
            );
            (sys, user_prompt)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vision_action_prompts_tailor_target_and_emit_prompt_card_contract() {
        let (sys_d, usr_d) = build_vision_action_prompts(VisionActionKind::Describe, "", None);
        assert_eq!(usr_d, "/describe");
        assert!(sys_d.contains("verbatim transcription"));

        let (sys_c, usr_c) =
            build_vision_action_prompts(VisionActionKind::Critique, "hands and lighting", None);
        assert_eq!(usr_c, "/critique hands and lighting");
        assert!(sys_c.contains("hands and lighting"));
        assert!(sys_c.contains("/edit-image"));

        let (sys_r1, usr_r1) =
            build_vision_action_prompts(VisionActionKind::ReversePrompt, "qwen moody fog", None);
        assert_eq!(usr_r1, "/reverse-prompt qwen moody fog");
        assert!(sys_r1.contains("Qwen-Image"));
        assert!(sys_r1.contains("moody fog"));
        assert!(sys_r1.contains("```prompt"));

        let (sys_r2, usr_r2) = build_vision_action_prompts(
            VisionActionKind::ReversePrompt,
            "",
            Some("moss-t2i-turbo"),
        );
        assert_eq!(usr_r2, "/reverse-prompt");
        assert!(sys_r2.contains("MOSS-Image"));

        let (sys_cmp, usr_cmp) =
            build_vision_action_prompts(VisionActionKind::Compare, "lighting and sharpness", None);
        assert_eq!(usr_cmp, "/compare lighting and sharpness");
        assert!(sys_cmp.contains("Image 1 = A, Image 2 = B"));
        assert!(sys_cmp.contains("lighting and sharpness"));
    }

    #[test]
    fn slash_command_filter_and_parse() {
        let all = filter_slash_commands("/");
        assert_eq!(all.len(), SLASH_COMMANDS.len());
        assert_eq!(SLASH_COMMANDS.len(), 49);
        assert!(all.iter().any(|s| s.cmd == "/edit-image"));
        assert!(all.iter().any(|s| s.cmd == "/pose-image"));
        assert!(all.iter().any(|s| s.cmd == "/inpaint-image"));
        assert!(all.iter().any(|s| s.cmd == "/erase-image"));
        assert!(all.iter().any(|s| s.cmd == "/outpaint-image"));
        assert!(all.iter().any(|s| s.cmd == "/cutout-image"));
        assert!(all.iter().any(|s| s.cmd == "/crop-image"));
        assert!(all.iter().any(|s| s.cmd == "/upscale-image"));
        assert!(all.iter().any(|s| s.cmd == "/render-image-prompt"));
        assert!(all.iter().any(|s| s.cmd == "/draft-image-prompt"));
        assert!(all.iter().any(|s| s.cmd == "/render-image-edit"));
        assert!(all.iter().any(|s| s.cmd == "/draft-image-edit"));
        assert!(all.iter().any(|s| s.cmd == "/describe"));
        assert!(all.iter().any(|s| s.cmd == "/critique"));
        assert!(all.iter().any(|s| s.cmd == "/reverse-prompt"));
        assert!(all.iter().any(|s| s.cmd == "/compare"));
        assert!(all.iter().any(|s| s.cmd == "/preflight"));
        assert!(all.iter().all(|s| !s.category.is_empty()));

        let co = filter_slash_commands("/co");
        assert!(co.iter().any(|s| s.cmd == "/compact"));
        assert!(co.iter().any(|s| s.cmd == "/compare"));
        assert!(co.iter().any(|s| s.cmd == "/continuity"));
        assert!(!co.iter().any(|s| s.cmd == "/copy"));
        let cr = filter_slash_commands("/cr");
        assert!(cr.iter().any(|s| s.cmd == "/create-image"));
        // Retired commands are removed cleanly (no silent aliases for /comfy, /pic, /mood, /board, /draw, /draft, /draw-image, /draft-prompt)
        for retired in [
            "/comfy",
            "/pic",
            "/mood",
            "/board",
            "/draw",
            "/draft",
            "/draw-image",
            "/draft-prompt",
        ] {
            assert!(
                !is_known_slash_command(retired),
                "retired command {retired} must not remain registered"
            );
        }

        // Trimmed aliases remain hidden from `/` autocomplete yet parse & execute cleanly
        for alias in SLASH_COMMAND_ALIASES {
            assert!(
                !all.iter().any(|s| s.cmd == alias.cmd),
                "alias {} should be trimmed from visible `/` menu",
                alias.cmd
            );
            assert!(is_known_slash_command(alias.cmd));
            let parsed = parse_slash_command(alias.cmd).expect("alias parses");
            assert_eq!(parsed.0.cmd, alias.cmd);
        }

        // Fuzzy subsequence on command name & description matching
        let gmr = filter_slash_commands("/gmr");
        assert_eq!(gmr.first().map(|s| s.cmd), Some("/grammar"));
        let prf = filter_slash_commands("/prf");
        assert_eq!(prf.first().map(|s| s.cmd), Some("/proofread"));
        let pdf = filter_slash_commands("/pdf");
        assert!(pdf.iter().any(|s| s.cmd == "/export"));

        // Stops matching once whitespace is entered
        assert!(filter_slash_commands("/write add section").is_empty());

        let (spec, arg) = parse_slash_command("  /write   add summary ").unwrap();
        assert_eq!(spec.cmd, "/write");
        assert_eq!(arg, "add summary");
        assert!(parse_slash_command("/nonexistent foo").is_none());
    }

    #[test]
    fn history_search_dedupes_newest_first_and_ranks() {
        let hist = vec![
            "Explain Rust lifetimes".to_string(),
            "Draft architecture plan".to_string(),
            "Explain Rust lifetimes".to_string(),
            "Rust GPUI layout notes".to_string(),
        ];
        let all = search_prompt_history(&hist, "", 10);
        assert_eq!(all.len(), 3);
        assert_eq!(all[0], "Rust GPUI layout notes");

        let hits = search_prompt_history(&hist, "rust", 10);
        assert_eq!(hits[0], "Rust GPUI layout notes"); // prefix match ranks first
        assert_eq!(hits[1], "Explain Rust lifetimes");
    }

    #[test]
    fn predictive_gates_workspace_docs_and_comfy_images_cleanly() {
        let history = vec!["Summarize roadmap.md for Q4".to_string()];
        let vocab = vec!["thunderclap".to_string(), "workstation".to_string()];
        let docs = vec!["roadmap.md".to_string(), "notes/spec.md".to_string()];
        let imgs = vec!["moss_00042.png".to_string()];

        // Doc column open -> finds roadmap.md
        let open_ctx = PredictiveContext {
            prompt: "Review road",
            cursor: None,
            history: &history,
            session_vocab: &vocab,
            workspace_docs: &docs,
            doc_structures: &[],
            comfy_images: &imgs,
            spell_suggestions: &[],
            dict_completions: &[],
        };
        let ghost = compute_ghost_suggestion(&open_ctx).unwrap();
        assert_eq!(ghost.source, SuggestionSource::WorkspaceDoc);
        assert_eq!(ghost.full_text, "Review roadmap.md");
        assert_eq!(ghost.cursor_after, "Review roadmap.md".len());
        assert_eq!(ghost.ghost_suffix, "map.md");

        // Empty prompt or plain trailing space MUST NOT dump unfiltered filenames or words
        let empty_ctx = PredictiveContext {
            prompt: "",
            cursor: None,
            history: &history,
            session_vocab: &vocab,
            workspace_docs: &docs,
            doc_structures: &[],
            comfy_images: &imgs,
            spell_suggestions: &[],
            dict_completions: &[],
        };
        assert!(suggest_completions(&empty_ctx, 10).is_empty());

        let trailing_space_ctx = PredictiveContext {
            prompt: "Hello ",
            cursor: None,
            history: &history,
            session_vocab: &vocab,
            workspace_docs: &docs,
            doc_structures: &[],
            comfy_images: &imgs,
            spell_suggestions: &[],
            dict_completions: &[],
        };
        assert!(suggest_completions(&trailing_space_ctx, 10).is_empty());

        // Mid-sentence spelling correction replaces ONLY the active word and places cursor after it!
        let spell_suggs = vec!["receive".to_string(), "relieve".to_string()];
        let spell_ctx = PredictiveContext {
            prompt: "Please recieve this soon",
            cursor: Some("Please recieve".len()),
            history: &history,
            session_vocab: &vocab,
            workspace_docs: &docs,
            doc_structures: &[],
            comfy_images: &imgs,
            spell_suggestions: &spell_suggs,
            dict_completions: &[],
        };
        let spell_items = suggest_completions(&spell_ctx, 10);
        assert_eq!(spell_items[0].source, SuggestionSource::Spelling);
        assert_eq!(spell_items[0].label, "receive");
        assert_eq!(spell_items[0].full_text, "Please receive this soon");
        assert_eq!(spell_items[0].cursor_after, "Please receive".len());

        // Dictionary prefix completion preserves leading punctuation & gives Fish ghost suffix
        let dict_wonder = vec!["wonderful".to_string(), "wonderfully".to_string()];
        let wonder_ctx = PredictiveContext {
            prompt: "What a (wonderfu",
            cursor: None,
            history: &history,
            session_vocab: &vocab,
            workspace_docs: &[],
            doc_structures: &[],
            comfy_images: &[],
            spell_suggestions: &[],
            dict_completions: &dict_wonder,
        };
        let wonder_ghost = compute_ghost_suggestion(&wonder_ctx).unwrap();
        assert_eq!(wonder_ghost.source, SuggestionSource::Dictionary);
        assert_eq!(wonder_ghost.label, "wonderful");
        assert_eq!(wonder_ghost.full_text, "What a (wonderful");
        assert_eq!(wonder_ghost.ghost_suffix, "l");

        // Doc column closed -> roadmap.md disappears immediately
        let closed_ctx = PredictiveContext {
            prompt: "Review road",
            cursor: None,
            history: &history,
            session_vocab: &vocab,
            workspace_docs: &[],
            doc_structures: &[],
            comfy_images: &[],
            spell_suggestions: &[],
            dict_completions: &[],
        };
        assert!(compute_ghost_suggestion(&closed_ctx).is_none());

        // Diffusion ON -> moss_00042.png appears; OFF -> disappears
        let img_ctx = PredictiveContext {
            prompt: "Check moss_",
            cursor: None,
            history: &history,
            session_vocab: &vocab,
            workspace_docs: &[],
            doc_structures: &[],
            comfy_images: &imgs,
            spell_suggestions: &[],
            dict_completions: &[],
        };
        assert_eq!(
            compute_ghost_suggestion(&img_ctx).unwrap().source,
            SuggestionSource::ComfyImage
        );

        let img_off_ctx = PredictiveContext {
            prompt: "Check moss_",
            cursor: None,
            history: &history,
            session_vocab: &vocab,
            workspace_docs: &[],
            doc_structures: &[],
            comfy_images: &[],
            spell_suggestions: &[],
            dict_completions: &[],
        };
        assert!(compute_ghost_suggestion(&img_off_ctx).is_none());

        // Fish-style whole-prompt history ghost
        let hist_ctx = PredictiveContext {
            prompt: "Summ",
            cursor: None,
            history: &history,
            session_vocab: &vocab,
            workspace_docs: &[],
            doc_structures: &[],
            comfy_images: &[],
            spell_suggestions: &[],
            dict_completions: &[],
        };
        let hist_ghost = compute_ghost_suggestion(&hist_ctx).unwrap();
        assert_eq!(hist_ghost.source, SuggestionSource::History);
        assert_eq!(hist_ghost.ghost_suffix, "arize roadmap.md for Q4");
    }

    #[test]
    fn english_first_progressive_structural_completion_and_focus_clearing() {
        let structs = vec![
            "column_1".to_string(),
            "column_2".to_string(),
            "pricing".to_string(),
            "pricing.tiers".to_string(),
            "pricing.tiers[0]".to_string(),
            "pricing.tiers[1]".to_string(),
            "pricing.tiers[1].price".to_string(),
            "<shipping>".to_string(),
            "Projections!".to_string(),
        ];
        let dict_colu = vec!["column".to_string(), "columns".to_string()];
        let dict_column = vec!["columns".to_string(), "columnist".to_string()];
        let dict_prici = vec!["pricing".to_string(), "pricings".to_string()];
        let dict_pricing = vec!["pricings".to_string()];

        // 1. Typing `colu`: English word `column` MUST win first (not `column_1`)!
        let step1 = PredictiveContext {
            prompt: "Check colu",
            doc_structures: &structs,
            dict_completions: &dict_colu,
            ..Default::default()
        };
        let g1 = compute_ghost_suggestion(&step1).unwrap();
        assert_eq!(g1.source, SuggestionSource::Dictionary);
        assert_eq!(g1.label, "column");
        assert_eq!(g1.ghost_suffix, "mn");

        // 2. After hitting Tab -> `Check column`: next ghost immediately offers `column_1` (`_1`) ahead of `columns`!
        let step2 = PredictiveContext {
            prompt: "Check column",
            doc_structures: &structs,
            dict_completions: &dict_column,
            ..Default::default()
        };
        let g2 = compute_ghost_suggestion(&step2).unwrap();
        assert_eq!(g2.source, SuggestionSource::DocStructure);
        assert_eq!(g2.label, "column_1");
        assert_eq!(g2.ghost_suffix, "_1");

        // 3. Progressive JSON path: `prici` -> `pricing` (English) -> `pricing.tiers` (shallowest) -> `pricing.tiers[0]`
        let p1 = PredictiveContext {
            prompt: "Update prici",
            doc_structures: &structs,
            dict_completions: &dict_prici,
            ..Default::default()
        };
        assert_eq!(compute_ghost_suggestion(&p1).unwrap().label, "pricing");
        assert_eq!(
            compute_ghost_suggestion(&p1).unwrap().source,
            SuggestionSource::Dictionary
        );

        let p2 = PredictiveContext {
            prompt: "Update pricing",
            doc_structures: &structs,
            dict_completions: &dict_pricing,
            ..Default::default()
        };
        let gp2 = compute_ghost_suggestion(&p2).unwrap();
        assert_eq!(gp2.source, SuggestionSource::DocStructure);
        assert_eq!(gp2.label, "pricing.tiers");
        assert_eq!(gp2.ghost_suffix, ".tiers");

        let p3 = PredictiveContext {
            prompt: "Update pricing.tiers",
            doc_structures: &structs,
            ..Default::default()
        };
        let gp3 = compute_ghost_suggestion(&p3).unwrap();
        assert_eq!(gp3.label, "pricing.tiers[0]");
        assert_eq!(gp3.ghost_suffix, "[0]");

        // 4. Explicit XML tag cue `<shi` -> `<shipping>` immediately
        let xml_ctx = PredictiveContext {
            prompt: "Update <shi",
            doc_structures: &structs,
            ..Default::default()
        };
        let g_xml = compute_ghost_suggestion(&xml_ctx).unwrap();
        assert_eq!(g_xml.source, SuggestionSource::DocStructure);
        assert_eq!(g_xml.label, "<shipping>");
        assert_eq!(g_xml.ghost_suffix, "pping>");

        // 5. Once unfocused/closed (empty doc_structures), structural ghosts vanish immediately
        let unfocused = PredictiveContext {
            prompt: "Update pricing",
            doc_structures: &[],
            ..Default::default()
        };
        assert!(compute_ghost_suggestion(&unfocused).is_none());

        // 6. Phase 15 Fish-style `file` -> `file::` -> `file::node` -> `file::node.child` progression + `/go ` / `/yank `
        let ws_docs = vec![
            "pricing_model.json".to_string(),
            "notes.md".to_string(),
        ];
        let after_file = PredictiveContext {
            prompt: "/go pricing_model.json",
            workspace_docs: &ws_docs,
            doc_structures: &structs,
            ..Default::default()
        };
        let g_dc = compute_ghost_suggestion(&after_file).unwrap();
        assert_eq!(g_dc.label, "pricing_model.json::");
        assert_eq!(g_dc.ghost_suffix, "::");

        let after_dc = PredictiveContext {
            prompt: "/go pricing_model.json::",
            workspace_docs: &ws_docs,
            doc_structures: &structs,
            ..Default::default()
        };
        let dc_items = suggest_completions(&after_dc, 10);
        assert!(dc_items.iter().any(|i| i.label == "pricing_model.json::pricing.tiers"));
        assert!(compute_ghost_suggestion(&after_dc).is_some());

        let after_dc_prefix = PredictiveContext {
            prompt: "/yank pricing_model.json::pricing.t",
            workspace_docs: &ws_docs,
            doc_structures: &structs,
            ..Default::default()
        };
        let g_dcp = compute_ghost_suggestion(&after_dc_prefix).unwrap();
        assert_eq!(g_dcp.label, "pricing_model.json::pricing.tiers");
        assert_eq!(g_dcp.ghost_suffix, "iers");

        let after_go_space = PredictiveContext {
            prompt: "/go ",
            workspace_docs: &ws_docs,
            doc_structures: &structs,
            ..Default::default()
        };
        let go_items = suggest_completions(&after_go_space, 10);
        assert!(go_items.iter().any(|i| i.source == SuggestionSource::DocStructure));
        assert!(go_items.iter().any(|i| i.source == SuggestionSource::WorkspaceDoc));
    }

    #[test]
    fn stale_yank_history_from_previous_file_never_ghosts_over_active_xml_file() {
        let history = vec!["/yank channels[0]".to_string()];
        let xml_structs = vec![
            "order".to_string(),
            "order.customer".to_string(),
            "order.items".to_string(),
            "order.items.item[0]".to_string(),
        ];
        let ws_docs = vec![
            "fulfillment_order.xml".to_string(),
            "assumptions.yaml".to_string(),
        ];
        let ctx = PredictiveContext {
            prompt: "/yank ",
            cursor: Some(6),
            history: &history,
            session_vocab: &[],
            workspace_docs: &ws_docs,
            doc_structures: &xml_structs,
            comfy_images: &[],
            spell_suggestions: &[],
            dict_completions: &[],
        };
        let suggestions = suggest_completions(&ctx, 10);
        assert!(
            !suggestions.iter().any(|s| s.full_text.contains("channels[0]")),
            "stale /yank channels[0] history must NEVER appear when fulfillment_order.xml is focused: {suggestions:?}"
        );
        assert!(
            suggestions.iter().any(|s| s.label == "order"),
            "active XML nodes should appear instead"
        );
    }
}
