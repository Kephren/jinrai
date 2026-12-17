use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::TurnRecord;

/// A single slash command definition matching `ollama-gui` parity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlashCommandSpec {
    pub cmd: &'static str,
    pub description: &'static str,
    pub needs_arg: bool,
}

pub const SLASH_COMMANDS: &[SlashCommandSpec] = &[
    SlashCommandSpec {
        cmd: "/render",
        description: "Render latest prompt in ComfyUI (optional: 2mp, 16:9, x4, workflow)",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/comfy",
        description: "Send exact literal text directly to ComfyUI (skips LLM)",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/draw",
        description: "Ask Ollama to craft & render an image once in ComfyUI",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/prompt",
        description: "Draft/refine a ```prompt card only (ComfyUI locked off)",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/pic",
        description: "Look up real photos on Wikipedia/Wikimedia (never draws)",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/web",
        description: "Search the live web & read pages (never draws)",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/ws",
        description: "Open/toggle session Workspace & Document column (Alt+D / Alt+W)",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/write",
        description: "Ask Ollama to edit/update the active Workspace doc once (/write <change>)",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/new",
        description: "Create a new empty Workspace file (/new <file.md>)",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/read",
        description: "Discuss a Workspace document with Ollama (/read <file>)",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/edit",
        description: "Load a Workspace document into Prompt editor (/edit <file>)",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/save",
        description: "Save latest reply straight to Workspace (/save <file.md>)",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/open",
        description: "Open a Workspace document in default OS editor (/open <file>)",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/copy",
        description: "Copy latest prompt card (or last reply) to clipboard",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/workflow",
        description: "Switch active session's ComfyUI workflow preset",
        needs_arg: true,
    },
    SlashCommandSpec {
        cmd: "/compact",
        description: "Compact older context messages now (Ctrl+Shift+A / Alt+K)",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/vim",
        description: "Toggle Vim mode in Prompt (Esc=Normal, i=Insert, ?=Help)",
        needs_arg: false,
    },
    SlashCommandSpec {
        cmd: "/spell",
        description: "Toggle live spellcheck in Prompt",
        needs_arg: false,
    },
];

/// Parses a leading known slash command (e.g. `/compact`, `/write add summary`).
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
        .find(|spec| spec.cmd == head)
        .map(|spec| (spec, arg))
}

/// Returns slash commands matching a live single-token prefix (e.g. `/` or `/co`).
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
    let mut prefix_hits = Vec::new();
    let mut sub_hits = Vec::new();
    for spec in SLASH_COMMANDS {
        if spec.cmd.starts_with(&low) {
            prefix_hits.push(spec);
        } else if spec.cmd[1..].contains(needle) {
            sub_hits.push(spec);
        }
    }
    prefix_hits.extend(sub_hits);
    prefix_hits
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

/// Source tag for predictive completions so the UI can display crisp `[hist]`/`[doc]`/`[img]`/`[word]` badges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuggestionSource {
    History,
    WorkspaceDoc,
    ComfyImage,
    SessionWord,
    SlashCommand,
}

impl SuggestionSource {
    pub fn tag(self) -> &'static str {
        match self {
            Self::History => "hist",
            Self::WorkspaceDoc => "doc",
            Self::ComfyImage => "img",
            Self::SessionWord => "word",
            Self::SlashCommand => "cmd",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionItem {
    pub label: String,
    /// Full replacement text for the prompt if accepted.
    pub full_text: String,
    /// The suffix appended to the current prompt (for Fish-style inline ghost display).
    pub ghost_suffix: String,
    pub source: SuggestionSource,
}

#[derive(Debug, Default)]
pub struct PredictiveContext<'a> {
    pub prompt: &'a str,
    pub history: &'a [String],
    pub session_vocab: &'a [String],
    /// Pass non-empty ONLY when the Document column is open!
    pub workspace_docs: &'a [String],
    /// Pass non-empty ONLY when Diffusion is enabled!
    pub comfy_images: &'a [String],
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

/// Extracts the active trailing token (word/path) at the end of `prompt`.
fn trailing_token(prompt: &str) -> (&str, &str) {
    let mut split_at = prompt.len();
    for (idx, ch) in prompt.char_indices().rev() {
        if ch.is_whitespace() {
            split_at = idx + ch.len_utf8();
            break;
        }
        split_at = idx;
    }
    (&prompt[..split_at], &prompt[split_at..])
}

/// Computes ranked predictive completions for both Fish-style ghost text and `Ctrl+Space`.
/// Workspace docs and ComfyUI images are included ONLY when provided by the caller
/// (caller gates them on `doc_col_open` and `diffusion_enabled`).
pub fn suggest_completions(ctx: &PredictiveContext<'_>, limit: usize) -> Vec<CompletionItem> {
    let prompt = ctx.prompt;
    let mut results: Vec<CompletionItem> = Vec::new();
    let mut seen_full = HashSet::new();

    if prompt.is_empty() {
        // When opened explicitly via Ctrl+Space on empty prompt, surface active workspace docs,
        // ComfyUI images, and recent prompts first.
        for doc in ctx.workspace_docs.iter().take(6) {
            if seen_full.insert(doc.clone()) {
                results.push(CompletionItem {
                    label: doc.clone(),
                    full_text: doc.clone(),
                    ghost_suffix: doc.clone(),
                    source: SuggestionSource::WorkspaceDoc,
                });
            }
        }
        for img in ctx.comfy_images.iter().take(6) {
            if seen_full.insert(img.clone()) {
                results.push(CompletionItem {
                    label: img.clone(),
                    full_text: img.clone(),
                    ghost_suffix: img.clone(),
                    source: SuggestionSource::ComfyImage,
                });
            }
        }
        for h in ctx.history.iter().rev().take(6) {
            let trimmed = h.trim();
            if !trimmed.is_empty() && seen_full.insert(trimmed.to_string()) {
                results.push(CompletionItem {
                    label: trimmed.to_string(),
                    full_text: trimmed.to_string(),
                    ghost_suffix: trimmed.to_string(),
                    source: SuggestionSource::History,
                });
            }
        }
        results.truncate(limit);
        return results;
    }

    // 1. Slash-command completion when typing `/...`
    if prompt.trim_start().starts_with('/') && !prompt.trim_start().contains(char::is_whitespace) {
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
            if seen_full.insert(replacement.clone()) {
                results.push(CompletionItem {
                    label: format!("{} — {}", spec.cmd, spec.description),
                    full_text: replacement,
                    ghost_suffix: suffix,
                    source: SuggestionSource::SlashCommand,
                });
            }
        }
        results.truncate(limit);
        return results;
    }

    let (before_tok, tok) = trailing_token(prompt);
    let tok_low = tok.to_lowercase();
    let prompt_low = prompt.to_lowercase();

    // 2. Fish-style whole-prompt history prefix match (requires >= 2 chars)
    if prompt.len() >= 2 {
        for h in ctx.history.iter().rev() {
            let trimmed = h.trim();
            if trimmed.len() > prompt.len()
                && trimmed.to_lowercase().starts_with(&prompt_low)
                && seen_full.insert(trimmed.to_string())
            {
                let suffix = trimmed[prompt.len()..].to_string();
                results.push(CompletionItem {
                    label: trimmed.to_string(),
                    full_text: trimmed.to_string(),
                    ghost_suffix: suffix,
                    source: SuggestionSource::History,
                });
                if results.len() >= 3 {
                    break;
                }
            }
        }
    }

    // 3. Workspace document path matches (only when Document column is open)
    if !ctx.workspace_docs.is_empty() {
        for doc in ctx.workspace_docs {
            let doc_low = doc.to_lowercase();
            let matched = if tok_low.is_empty() {
                true
            } else {
                doc_low.starts_with(&tok_low)
                    || Path::new(doc)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(|n| n.to_lowercase().starts_with(&tok_low))
                        .unwrap_or(false)
                    || (tok_low.len() >= 2 && doc_low.contains(&tok_low))
            };
            if matched && doc != tok {
                let full_text = format!("{before_tok}{doc}");
                let ghost_suffix = if doc_low.starts_with(&tok_low) {
                    doc[tok.len()..].to_string()
                } else {
                    String::new()
                };
                if seen_full.insert(full_text.clone()) {
                    results.push(CompletionItem {
                        label: doc.clone(),
                        full_text,
                        ghost_suffix,
                        source: SuggestionSource::WorkspaceDoc,
                    });
                }
            }
        }
    }

    // 4. ComfyUI generated image matches (only when Diffusion is enabled)
    if !ctx.comfy_images.is_empty() {
        for img in ctx.comfy_images {
            let img_low = img.to_lowercase();
            let matched = if tok_low.is_empty() {
                true
            } else {
                img_low.starts_with(&tok_low) || (tok_low.len() >= 2 && img_low.contains(&tok_low))
            };
            if matched && img != tok {
                let full_text = format!("{before_tok}{img}");
                let ghost_suffix = if img_low.starts_with(&tok_low) {
                    img[tok.len()..].to_string()
                } else {
                    String::new()
                };
                if seen_full.insert(full_text.clone()) {
                    results.push(CompletionItem {
                        label: img.clone(),
                        full_text,
                        ghost_suffix,
                        source: SuggestionSource::ComfyImage,
                    });
                }
            }
        }
    }

    // 5. Session vocabulary word completions (when current token >= 2 chars)
    if tok.len() >= 2 {
        for word in ctx.session_vocab {
            let w_low = word.to_lowercase();
            if word.len() > tok.len() && w_low.starts_with(&tok_low) {
                let full_text = format!("{before_tok}{word}");
                let ghost_suffix = word[tok.len()..].to_string();
                if seen_full.insert(full_text.clone()) {
                    results.push(CompletionItem {
                        label: word.clone(),
                        full_text,
                        ghost_suffix,
                        source: SuggestionSource::SessionWord,
                    });
                }
            }
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slash_command_filter_and_parse() {
        let all = filter_slash_commands("/");
        assert_eq!(all.len(), SLASH_COMMANDS.len());

        let co = filter_slash_commands("/co");
        assert!(co.iter().any(|s| s.cmd == "/compact"));
        assert!(co.iter().any(|s| s.cmd == "/comfy"));
        assert!(co.iter().any(|s| s.cmd == "/copy"));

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
            history: &history,
            session_vocab: &vocab,
            workspace_docs: &docs,
            comfy_images: &imgs,
        };
        let ghost = compute_ghost_suggestion(&open_ctx).unwrap();
        assert_eq!(ghost.source, SuggestionSource::WorkspaceDoc);
        assert_eq!(ghost.full_text, "Review roadmap.md");
        assert_eq!(ghost.ghost_suffix, "map.md");

        // Doc column closed -> roadmap.md disappears immediately
        let closed_ctx = PredictiveContext {
            prompt: "Review road",
            history: &history,
            session_vocab: &vocab,
            workspace_docs: &[],
            comfy_images: &[],
        };
        assert!(compute_ghost_suggestion(&closed_ctx).is_none());

        // Diffusion ON -> moss_00042.png appears; OFF -> disappears
        let img_ctx = PredictiveContext {
            prompt: "Check moss_",
            history: &history,
            session_vocab: &vocab,
            workspace_docs: &[],
            comfy_images: &imgs,
        };
        assert_eq!(
            compute_ghost_suggestion(&img_ctx).unwrap().source,
            SuggestionSource::ComfyImage
        );

        let img_off_ctx = PredictiveContext {
            prompt: "Check moss_",
            history: &history,
            session_vocab: &vocab,
            workspace_docs: &[],
            comfy_images: &[],
        };
        assert!(compute_ghost_suggestion(&img_off_ctx).is_none());

        // Fish-style whole-prompt history ghost
        let hist_ctx = PredictiveContext {
            prompt: "Summ",
            history: &history,
            session_vocab: &vocab,
            workspace_docs: &[],
            comfy_images: &[],
        };
        let hist_ghost = compute_ghost_suggestion(&hist_ctx).unwrap();
        assert_eq!(hist_ghost.source, SuggestionSource::History);
        assert_eq!(hist_ghost.ghost_suffix, "arize roadmap.md for Q4");
    }
}
