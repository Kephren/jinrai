//! Phase 1.2: App-Wide Meta-Aware Typed Command & Parameter Schema.
//!
//! Single source of truth for all 35 slash commands powering:
//! 1. **IDE-Style Prompt Signature Help & Typed Autocomplete** (active-parameter highlight,
//!    live valid-value completion from Workspace/Table/ComfyUI state, hiding already-set params).
//! 2. **Rust-Validated LLM Action Blocks** (```` ```jinrai-action ````) for safe app commands.
//! 3. **Zero-Drift `/guide` & `F1` Help** generated directly from the live schema.

use std::collections::HashSet;

use crate::prompt_engine::{CompletionItem, SLASH_COMMANDS, SuggestionSource};

/// Semantic type of a slash-command parameter slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamKind {
    /// Fixed static list of valid choices (e.g. `["docx", "pdf", "html", "md"]`).
    Enum(&'static [&'static str]),
    /// Workspace file relative path (resolved live).
    WorkspaceFile,
    /// Universal Dataspace address (`file::node`, resolved live).
    DataspaceAddress,
    /// Column key of the active CSV/Excel table (resolved live).
    TableColumn,
    /// Sheet name of the active Excel workbook (resolved live).
    TableSheet,
    /// Installed ComfyUI workflow stem (resolved live).
    ComfyWorkflow,
    /// ComfyUI aspect ratio (`16:9`, `1:1`, etc.).
    ComfyAspect,
    /// ComfyUI megapixel target (`1mp`, `2mp`, `3mp`).
    ComfyMp,
    /// ComfyUI batch multiplier (`x1`..`x4`).
    ComfyBatch,
    /// Free-form text, query, or expression.
    FreeText,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParamSpec {
    pub name: &'static str,
    pub kind: ParamKind,
    pub required: bool,
    /// True for order-independent tokens (e.g. `/render 16:9 2mp x4 workflow`) where supplying a
    /// matching token marks this slot as already-provided and hides it from further completions.
    pub unordered_token: bool,
    pub hint: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandSchema {
    pub cmd: &'static str,
    pub params: &'static [ParamSpec],
    /// Whether the LLM is allowed to emit this command inside a Rust-validated
    /// ```` ```jinrai-action ```` block.
    pub ai_safe_action: bool,
    /// Whether a validated LLM action is strictly read-only / non-destructive UI navigation
    /// eligible for automatic execution on `StreamDelta::Done`.
    pub ai_auto_exec: bool,
}

impl CommandSchema {
    /// Formats a canonical usage signature (e.g. `"/export <format> [preset] [out]"`).
    pub fn format_signature(&self) -> String {
        if self.params.is_empty() {
            return self.cmd.to_string();
        }
        let mut out = String::from(self.cmd);
        for p in self.params {
            out.push(' ');
            if p.required {
                out.push('<');
                out.push_str(p.name);
                out.push('>');
            } else {
                out.push('[');
                out.push_str(p.name);
                out.push(']');
            }
        }
        out
    }
}

const COMFY_ASPECT_CHOICES: &[&str] = &["1:1", "16:9", "9:16", "4:3", "3:4", "3:2", "2:3", "21:9"];
const COMFY_MP_CHOICES: &[&str] = &["1mp", "1.5mp", "2mp", "3mp"];
const COMFY_BATCH_CHOICES: &[&str] = &["x1", "x2", "x3", "x4"];

/// Single source of truth for every command in `SLASH_COMMANDS` (verified 1:1 by unit test).
pub const COMMAND_SCHEMAS: &[CommandSchema] = &[
    CommandSchema {
        cmd: "/render",
        params: &[
            ParamSpec { name: "aspect", kind: ParamKind::ComfyAspect, required: false, unordered_token: true, hint: "Aspect ratio (16:9, 1:1, 4:3…)" },
            ParamSpec { name: "mp", kind: ParamKind::ComfyMp, required: false, unordered_token: true, hint: "Resolution target (1mp, 2mp, 3mp)" },
            ParamSpec { name: "batch", kind: ParamKind::ComfyBatch, required: false, unordered_token: true, hint: "Batch count (x1..x4)" },
            ParamSpec { name: "workflow", kind: ParamKind::ComfyWorkflow, required: false, unordered_token: true, hint: "ComfyUI workflow preset" },
        ],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/comfy",
        params: &[ParamSpec { name: "prompt", kind: ParamKind::FreeText, required: true, unordered_token: false, hint: "Exact literal image prompt sent directly to ComfyUI" }],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/draw",
        params: &[ParamSpec { name: "description", kind: ParamKind::FreeText, required: true, unordered_token: false, hint: "Describe the image to craft and render once" }],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/draft",
        params: &[ParamSpec { name: "description", kind: ParamKind::FreeText, required: true, unordered_token: false, hint: "Describe or refine an image prompt (does not render)" }],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/web",
        params: &[ParamSpec { name: "query", kind: ParamKind::FreeText, required: true, unordered_token: false, hint: "Live web search query" }],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/pic",
        params: &[ParamSpec { name: "subject", kind: ParamKind::FreeText, required: true, unordered_token: false, hint: "Real photo subject on Wikipedia/Wikimedia" }],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/write",
        params: &[ParamSpec { name: "change", kind: ParamKind::FreeText, required: true, unordered_token: false, hint: "Describe the edit to make in the active Workspace doc" }],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/new",
        params: &[ParamSpec { name: "files", kind: ParamKind::FreeText, required: true, unordered_token: false, hint: "One or more workspace filenames (e.g. notes.md budget.csv)" }],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/edit",
        params: &[ParamSpec { name: "target", kind: ParamKind::DataspaceAddress, required: true, unordered_token: false, hint: "Workspace file or file::node address to open in editor" }],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/yank",
        params: &[ParamSpec { name: "address", kind: ParamKind::DataspaceAddress, required: true, unordered_token: false, hint: "Dataspace address to jump to and yank into Prompt" }],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/save",
        params: &[ParamSpec { name: "file", kind: ParamKind::WorkspaceFile, required: true, unordered_token: false, hint: "Target filename in Workspace for latest reply" }],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/open",
        params: &[ParamSpec { name: "file", kind: ParamKind::WorkspaceFile, required: true, unordered_token: false, hint: "Workspace file to open in your default OS app" }],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/go",
        params: &[ParamSpec { name: "address", kind: ParamKind::DataspaceAddress, required: true, unordered_token: false, hint: "file::node, section[slug], paragraph[2], sentence[1], word[3], column[revenue], row[2..5], cell[B2]" }],
        ai_safe_action: true,
        ai_auto_exec: true,
    },
    CommandSchema {
        cmd: "/pin",
        params: &[
            ParamSpec { name: "target", kind: ParamKind::Enum(&["off", "clear"]), required: false, unordered_token: false, hint: "file::node to pin, or `off <target>` / `clear`" },
            ParamSpec { name: "address", kind: ParamKind::DataspaceAddress, required: false, unordered_token: false, hint: "Workspace file or file::node slice" },
        ],
        ai_safe_action: true,
        ai_auto_exec: true,
    },
    CommandSchema {
        cmd: "/format",
        params: &[ParamSpec { name: "mode", kind: ParamKind::Enum(&["check"]), required: false, unordered_token: false, hint: "Omit to pretty-format, or pass `check` to validate only" }],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/table",
        params: &[
            ParamSpec { name: "subcmd", kind: ParamKind::Enum(&["delim", "header", "quotes", "sheet", "export"]), required: false, unordered_token: false, hint: "Table action: delim | header | quotes | sheet | export" },
            ParamSpec { name: "value", kind: ParamKind::TableSheet, required: false, unordered_token: false, hint: "Delimiter (, \\t | ;), on/off, sheet name, or xlsx/csv" },
        ],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/chart",
        params: &[
            ParamSpec { name: "type", kind: ParamKind::Enum(&["bar", "line", "area", "pie", "scatter"]), required: false, unordered_token: false, hint: "Chart kind: bar | line | area | pie | scatter" },
            ParamSpec { name: "x_col", kind: ParamKind::TableColumn, required: false, unordered_token: false, hint: "X-axis / label column from active table" },
            ParamSpec { name: "y_col", kind: ParamKind::TableColumn, required: false, unordered_token: false, hint: "Y-axis numeric column from active table" },
        ],
        ai_safe_action: true,
        ai_auto_exec: true,
    },
    CommandSchema {
        cmd: "/filter",
        params: &[ParamSpec { name: "expr", kind: ParamKind::Enum(&["clear"]), required: false, unordered_token: false, hint: "Filter expression (e.g. `revenue > 5000`) or `clear`" }],
        ai_safe_action: true,
        ai_auto_exec: true,
    },
    CommandSchema {
        cmd: "/history",
        params: &[ParamSpec { name: "action", kind: ParamKind::Enum(&["undo"]), required: false, unordered_token: false, hint: "Omit to browse snapshots, or `undo` to revert latest edit" }],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/export",
        params: &[
            ParamSpec { name: "format", kind: ParamKind::Enum(&["docx", "pdf", "html", "md"]), required: true, unordered_token: false, hint: "Output format: docx | pdf | html | md" },
            ParamSpec { name: "preset", kind: ParamKind::Enum(&["clean", "business", "manuscript", "all"]), required: false, unordered_token: false, hint: "Layout preset: clean | business | manuscript | all" },
            ParamSpec { name: "out", kind: ParamKind::FreeText, required: false, unordered_token: false, hint: "Optional output filename" },
        ],
        ai_safe_action: true,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/deck",
        params: &[ParamSpec { name: "view", kind: ParamKind::Enum(&["gallery", "inspect", "compare", "matrix", "web", "spark", "trash"]), required: false, unordered_token: false, hint: "Deck view: gallery | inspect | compare | matrix | web | spark | trash" }],
        ai_safe_action: true,
        ai_auto_exec: true,
    },
    CommandSchema {
        cmd: "/diverge",
        params: &[
            ParamSpec { name: "preset", kind: ParamKind::Enum(&["--story", "--visual", "--product"]), required: false, unordered_token: true, hint: "Optional lens preset: --story | --visual | --product" },
            ParamSpec { name: "idea", kind: ParamKind::FreeText, required: true, unordered_token: false, hint: "Seed idea to diverge into 4 contrasting angles" },
        ],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/spark",
        params: &[ParamSpec { name: "category", kind: ParamKind::Enum(&["constraint", "visual", "story", "palette", "all"]), required: false, unordered_token: false, hint: "Spark category: constraint | visual | story | palette | all" }],
        ai_safe_action: true,
        ai_auto_exec: true,
    },
    CommandSchema {
        cmd: "/mood",
        params: &[
            ParamSpec { name: "flag", kind: ParamKind::Enum(&["--go"]), required: false, unordered_token: true, hint: "Pass --go to auto-render all 3 storyboard frames" },
            ParamSpec { name: "concept", kind: ParamKind::FreeText, required: true, unordered_token: false, hint: "Visual concept for 3-frame mood strip" },
        ],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/board",
        params: &[
            ParamSpec { name: "action", kind: ParamKind::Enum(&["open", "add", "palette", "pin"]), required: false, unordered_token: false, hint: "Moodboard action: open | add <note> | palette #hex,... | pin" },
            ParamSpec { name: "value", kind: ParamKind::FreeText, required: false, unordered_token: false, hint: "Note text or hex colors" },
        ],
        ai_safe_action: true,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/scaffold",
        params: &[ParamSpec { name: "template", kind: ParamKind::Enum(&["story", "business", "novel"]), required: true, unordered_token: false, hint: "Workspace template: story | business | novel" }],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/radar",
        params: &[],
        ai_safe_action: true,
        ai_auto_exec: true,
    },
    CommandSchema {
        cmd: "/summarize",
        params: &[],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/continuity",
        params: &[ParamSpec { name: "term", kind: ParamKind::FreeText, required: true, unordered_token: false, hint: "Character name, item, or phrase to trace across chapters" }],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/grammar",
        params: &[ParamSpec { name: "option", kind: ParamKind::Enum(&["doc", "light", "standard", "strict", "on", "off", "--ai", "autocorrect", "reset"]), required: false, unordered_token: false, hint: "doc | light | standard | strict | on | off | --ai | autocorrect | reset" }],
        ai_safe_action: true,
        ai_auto_exec: true,
    },
    CommandSchema {
        cmd: "/proofread",
        params: &[ParamSpec { name: "focus", kind: ParamKind::FreeText, required: false, unordered_token: false, hint: "Optional editorial focus (e.g. pacing, clarity, dialogue)" }],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/preflight",
        params: &[],
        ai_safe_action: true,
        ai_auto_exec: true,
    },
    CommandSchema {
        cmd: "/compact",
        params: &[],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/zen",
        params: &[],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/guide",
        params: &[
            ParamSpec { name: "flag", kind: ParamKind::Enum(&["--fast"]), required: false, unordered_token: true, hint: "Pass --fast for instant 0-tk offline guide results" },
            ParamSpec { name: "question", kind: ParamKind::FreeText, required: false, unordered_token: false, hint: "Ask how to use any Jinr.ai feature" },
        ],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
];

/// Looks up the typed `CommandSchema` for `cmd` (e.g. `"/export"`).
pub fn find_command_schema(cmd: &str) -> Option<&'static CommandSchema> {
    let low = cmd.trim().to_ascii_lowercase();
    COMMAND_SCHEMAS.iter().find(|s| s.cmd == low)
}

/// Returns the formatted canonical usage signature for `cmd`, if known.
pub fn command_schema_signature(cmd: &str) -> Option<String> {
    find_command_schema(cmd).map(CommandSchema::format_signature)
}

/// Live workspace, table, and ComfyUI state passed into schema completion resolution.
#[derive(Debug, Default, Clone)]
pub struct CommandRuntimeContext<'a> {
    pub workspace_files: &'a [String],
    pub dataspace_addresses: &'a [String],
    pub table_columns: &'a [String],
    pub table_sheets: &'a [String],
    pub comfy_workflows: &'a [String],
}

/// Live signature help + active-slot completions for the Prompt editor.
#[derive(Debug, Clone)]
pub struct ActiveSignatureHelp {
    pub cmd: &'static str,
    pub description: &'static str,
    /// `(label, is_active_slot, is_already_provided)` for every parameter in the command.
    pub param_chips: Vec<(String, bool, bool)>,
    pub active_hint: String,
    pub completions: Vec<CompletionItem>,
}

fn token_matches_param_kind(tok: &str, kind: ParamKind, rt: &CommandRuntimeContext<'_>) -> bool {
    let low = tok.trim().to_ascii_lowercase();
    if low.is_empty() {
        return false;
    }
    match kind {
        ParamKind::Enum(vals) => vals.iter().any(|v| v.eq_ignore_ascii_case(&low)),
        ParamKind::ComfyAspect => COMFY_ASPECT_CHOICES.iter().any(|v| *v == low)
            || (low.contains(':') && low.split(':').all(|p| p.parse::<u32>().is_ok())),
        ParamKind::ComfyMp => low.ends_with("mp") && low[..low.len() - 2].parse::<f32>().is_ok(),
        ParamKind::ComfyBatch => {
            low.starts_with('x') && low[1..].parse::<u8>().is_ok_and(|n| (1..=8).contains(&n))
        }
        ParamKind::ComfyWorkflow => rt
            .comfy_workflows
            .iter()
            .any(|w| w.eq_ignore_ascii_case(&low)),
        ParamKind::WorkspaceFile => rt
            .workspace_files
            .iter()
            .any(|f| f.eq_ignore_ascii_case(&low)),
        ParamKind::DataspaceAddress => {
            low.contains("::")
                || rt
                    .dataspace_addresses
                    .iter()
                    .any(|a| a.eq_ignore_ascii_case(&low))
                || rt
                    .workspace_files
                    .iter()
                    .any(|f| f.eq_ignore_ascii_case(&low))
        }
        ParamKind::TableColumn => rt
            .table_columns
            .iter()
            .any(|c| c.eq_ignore_ascii_case(&low)),
        ParamKind::TableSheet => rt
            .table_sheets
            .iter()
            .any(|s| s.eq_ignore_ascii_case(&low)),
        ParamKind::FreeText => true,
    }
}

fn candidates_for_param(kind: ParamKind, rt: &CommandRuntimeContext<'_>) -> Vec<String> {
    match kind {
        ParamKind::Enum(vals) => vals.iter().map(|v| (*v).to_string()).collect(),
        ParamKind::ComfyAspect => COMFY_ASPECT_CHOICES.iter().map(|v| (*v).to_string()).collect(),
        ParamKind::ComfyMp => COMFY_MP_CHOICES.iter().map(|v| (*v).to_string()).collect(),
        ParamKind::ComfyBatch => COMFY_BATCH_CHOICES.iter().map(|v| (*v).to_string()).collect(),
        ParamKind::ComfyWorkflow => rt.comfy_workflows.to_vec(),
        ParamKind::WorkspaceFile => rt.workspace_files.to_vec(),
        ParamKind::DataspaceAddress => {
            let mut out: Vec<String> = Vec::new();
            let mut seen = HashSet::new();
            for a in rt.dataspace_addresses {
                if seen.insert(a.to_ascii_lowercase()) {
                    out.push(a.clone());
                }
            }
            for f in rt.workspace_files {
                if seen.insert(f.to_ascii_lowercase()) {
                    out.push(f.clone());
                }
            }
            out
        }
        ParamKind::TableColumn => rt.table_columns.to_vec(),
        ParamKind::TableSheet => rt.table_sheets.to_vec(),
        ParamKind::FreeText => Vec::new(),
    }
}

/// Inspects a prompt starting with `/cmd ` at `cursor` and computes:
/// - Signature strip tokens with active-slot highlighting & already-provided tracking
/// - Live typed `CompletionItem` suggestions for the current argument token (hiding already-set
///   unordered tokens/flags so you never get redundant suggestions!).
pub fn inspect_command_at_cursor(
    prompt: &str,
    cursor: usize,
    rt: &CommandRuntimeContext<'_>,
) -> Option<ActiveSignatureHelp> {
    let cur = cursor.min(prompt.len());
    if !prompt.is_char_boundary(cur) {
        return None;
    }
    let trimmed_start = prompt.trim_start();
    if !trimmed_start.starts_with('/') {
        return None;
    }
    let leading_ws = prompt.len() - trimmed_start.len();
    // Only engage signature help once the user has typed whitespace after the command name!
    let ws_rel = trimmed_start.find(char::is_whitespace)?;
    let cmd_end = leading_ws + ws_rel;
    if cur <= cmd_end {
        return None;
    }
    let cmd_head = trimmed_start[..ws_rel].to_ascii_lowercase();
    let schema = find_command_schema(&cmd_head)?;
    let desc = SLASH_COMMANDS
        .iter()
        .find(|s| s.cmd == schema.cmd)
        .map(|s| s.description)
        .unwrap_or("");

    // Tokenize arguments before cursor to determine completed tokens vs the active token being typed
    let args_before = &prompt[cmd_end..cur];
    let trailing_ws = args_before
        .chars()
        .next_back()
        .is_some_and(char::is_whitespace);

    let mut completed_tokens: Vec<&str> = Vec::new();
    let mut tok_start_in_prompt = cur;
    let mut cur_prefix = "";

    let bytes = prompt.as_bytes();
    let mut i = cmd_end;
    let mut spans: Vec<(usize, usize)> = Vec::new();
    while i < cur {
        while i < cur && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= cur {
            break;
        }
        let s = i;
        while i < cur && !bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        spans.push((s, i));
    }

    if trailing_ws {
        for &(s, e) in &spans {
            completed_tokens.push(&prompt[s..e]);
        }
    } else if let Some(&(last_s, last_e)) = spans.last() {
        for &(s, e) in &spans[..spans.len() - 1] {
            completed_tokens.push(&prompt[s..e]);
        }
        tok_start_in_prompt = last_s;
        cur_prefix = &prompt[last_s..last_e];
    }

    let mut provided = vec![false; schema.params.len()];
    let all_unordered = !schema.params.is_empty() && schema.params.iter().all(|p| p.unordered_token);

    let mut next_positional = 0usize;
    for tok in &completed_tokens {
        // First try matching any unprovided unordered token (like `--story`, `16:9`, `2mp`, `x4`)
        let mut matched_unordered = false;
        for (pi, p) in schema.params.iter().enumerate() {
            if p.unordered_token && !provided[pi] && token_matches_param_kind(tok, p.kind, rt) {
                provided[pi] = true;
                matched_unordered = true;
                break;
            }
        }
        if matched_unordered {
            continue;
        }
        // Otherwise consume the next positional slot
        while next_positional < schema.params.len()
            && (schema.params[next_positional].unordered_token || provided[next_positional])
        {
            next_positional += 1;
        }
        if next_positional < schema.params.len() {
            provided[next_positional] = true;
            next_positional += 1;
        }
    }

    // Determine active parameter slot(s)
    let active_idx: Option<usize> = if all_unordered {
        provided.iter().position(|&p| !p)
    } else {
        // Find first unprovided positional param (or leading optional flag before first positional)
        let mut idx = next_positional;
        while idx < schema.params.len() && (schema.params[idx].unordered_token || provided[idx]) {
            idx += 1;
        }
        if idx < schema.params.len() {
            Some(idx)
        } else {
            None
        }
    };

    let param_chips: Vec<(String, bool, bool)> = schema
        .params
        .iter()
        .enumerate()
        .map(|(pi, p)| {
            let label = if p.required {
                format!("<{}>", p.name)
            } else {
                format!("[{}]", p.name)
            };
            let is_active = if all_unordered {
                !provided[pi]
            } else {
                active_idx == Some(pi)
            };
            (label, is_active, provided[pi])
        })
        .collect();

    let active_hint = if schema.params.is_empty() {
        desc.to_string()
    } else if all_unordered {
        let rem: Vec<&str> = schema
            .params
            .iter()
            .enumerate()
            .filter(|(pi, _)| !provided[*pi])
            .map(|(_, p)| p.hint)
            .collect();
        if rem.is_empty() {
            "All options set — press Ctrl+Enter to run".to_string()
        } else {
            rem.join(" • ")
        }
    } else if let Some(ai) = active_idx {
        schema.params[ai].hint.to_string()
    } else {
        "Ready — press Ctrl+Enter to run".to_string()
    };

    // Build live candidate list for active slot(s), hiding already-provided unordered options!
    let mut raw_cands: Vec<(String, SuggestionSource)> = Vec::new();
    let mut seen_cands = HashSet::new();
    let mut push_cands = |kind: ParamKind| {
        for c in candidates_for_param(kind, rt) {
            if seen_cands.insert(c.to_ascii_lowercase()) {
                let src = match kind {
                    ParamKind::WorkspaceFile => SuggestionSource::WorkspaceDoc,
                    ParamKind::DataspaceAddress => {
                        if !c.contains("::")
                            && rt.workspace_files.iter().any(|f| f.eq_ignore_ascii_case(&c))
                        {
                            SuggestionSource::WorkspaceDoc
                        } else {
                            SuggestionSource::DocStructure
                        }
                    }
                    ParamKind::TableColumn | ParamKind::TableSheet => {
                        SuggestionSource::DocStructure
                    }
                    ParamKind::Enum(_)
                    | ParamKind::ComfyWorkflow
                    | ParamKind::ComfyAspect
                    | ParamKind::ComfyMp
                    | ParamKind::ComfyBatch
                    | ParamKind::FreeText => SuggestionSource::SlashCommand,
                };
                raw_cands.push((c, src));
            }
        }
    };

    if all_unordered {
        for (pi, p) in schema.params.iter().enumerate() {
            if !provided[pi] {
                push_cands(p.kind);
            }
        }
    } else {
        // Also surface unprovided leading flags (e.g. `--story`, `--go`, `--fast`) before positional text
        if completed_tokens.is_empty() || cur_prefix.starts_with('-') {
            for (pi, p) in schema.params.iter().enumerate() {
                if p.unordered_token && !provided[pi] {
                    push_cands(p.kind);
                }
            }
        }
        if let Some(ai) = active_idx {
            push_cands(schema.params[ai].kind);
            // Special polish: `/pin` first slot accepts BOTH `off`/`clear` AND a live `DataspaceAddress`!
            if schema.cmd == "/pin" && ai == 0 {
                push_cands(ParamKind::DataspaceAddress);
            }
        }
    }

    let prefix_low = cur_prefix.to_ascii_lowercase();
    let before = &prompt[..tok_start_in_prompt];
    let after = &prompt[cur..];
    let mut completions: Vec<CompletionItem> = Vec::new();
    for (cand, source) in raw_cands {
        let cand_low = cand.to_ascii_lowercase();
        if !prefix_low.is_empty() && !cand_low.contains(&prefix_low) {
            continue;
        }
        let starts = cand_low.starts_with(&prefix_low);
        let suffix_space = if after.is_empty() || !after.starts_with(char::is_whitespace) {
            " "
        } else {
            ""
        };
        let full_text = format!("{before}{cand}{suffix_space}{after}");
        let cursor_after = tok_start_in_prompt + cand.len() + suffix_space.len();
        let ghost_suffix = if starts && after.is_empty() && !prefix_low.is_empty() {
            cand[cur_prefix.len()..].to_string()
        } else {
            String::new()
        };
        completions.push(CompletionItem {
            label: cand,
            full_text,
            cursor_after,
            ghost_suffix,
            source,
        });
    }
    // Sort prefix matches before substring matches
    if !prefix_low.is_empty() {
        completions.sort_by_key(|it| {
            let l = it.label.to_ascii_lowercase();
            (u8::from(!l.starts_with(&prefix_low)), l.len())
        });
    }
    completions.truncate(12);

    Some(ActiveSignatureHelp {
        cmd: schema.cmd,
        description: desc,
        param_chips,
        active_hint,
        completions,
    })
}

/// A Rust-validated app action extracted from an LLM ```` ```jinrai-action ```` block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedLlmAction {
    /// Clean canonical slash command line ready to dispatch (e.g. `"/chart bar month revenue"`).
    pub command_line: String,
    pub cmd: &'static str,
    pub auto_executable: bool,
}

/// Extracts and validates safe app actions from ```` ```jinrai-action ```` fenced blocks in an LLM
/// reply. Rejects unknown commands, unsafe/destructive commands (`/comfy`, `/write`, `/save`, etc.),
/// missing required parameters, or invalid static enum values—zero brittle tool-calling loops.
pub fn extract_validated_llm_actions(
    reply: &str,
    rt: &CommandRuntimeContext<'_>,
) -> Vec<ValidatedLlmAction> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut in_action_fence = false;

    for raw_line in reply.lines() {
        let trimmed = raw_line.trim();
        if let Some(rest) = trimmed.strip_prefix("```") {
            let lang = rest.trim().to_ascii_lowercase();
            if in_action_fence {
                in_action_fence = false;
            } else if lang == "jinrai-action" || lang == "jinrai-actions" {
                in_action_fence = true;
            }
            continue;
        }
        if !in_action_fence || trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let line = trimmed
            .trim_start_matches(['-', '*', '•', ' '])
            .trim_matches('`')
            .trim();
        if !line.starts_with('/') {
            continue;
        }
        if let Some(act) = validate_single_llm_action(line, rt)
            && seen.insert(act.command_line.to_ascii_lowercase())
        {
            out.push(act);
            if out.len() >= 4 {
                break;
            }
        }
    }
    out
}

/// Validates one candidate slash command line against `COMMAND_SCHEMAS`.
pub fn validate_single_llm_action(
    command_line: &str,
    rt: &CommandRuntimeContext<'_>,
) -> Option<ValidatedLlmAction> {
    let clean = command_line.trim();
    if !clean.starts_with('/') || clean.contains('\n') || clean.len() > 240 {
        return None;
    }
    let mut parts = clean.split_whitespace();
    let head = parts.next()?.to_ascii_lowercase();
    let schema = find_command_schema(&head)?;
    if !schema.ai_safe_action {
        return None;
    }
    let args: Vec<&str> = parts.collect();
    // Enforce required positional parameters
    let required_count = schema.params.iter().filter(|p| p.required).count();
    if args.len() < required_count {
        return None;
    }
    // Validate static enum slots when provided (except `/pin` slot 0 which also accepts addresses
    // and `/filter` slot 0 which accepts filter expressions)
    for (idx, p) in schema.params.iter().enumerate() {
        if let Some(arg) = args.get(idx)
            && let ParamKind::Enum(vals) = p.kind
            && !matches!(schema.cmd, "/pin" | "/filter")
            && !vals.iter().any(|v| v.eq_ignore_ascii_case(arg))
        {
            return None;
        }
        // If `/chart` provides columns and live table columns are loaded, verify column exists
        if schema.cmd == "/chart"
            && let Some(arg) = args.get(idx)
            && p.kind == ParamKind::TableColumn
            && !rt.table_columns.is_empty()
            && !rt.table_columns.iter().any(|c| c.eq_ignore_ascii_case(arg))
        {
            return None;
        }
    }
    Some(ValidatedLlmAction {
        command_line: clean.to_string(),
        cmd: schema.cmd,
        auto_executable: schema.ai_auto_exec,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_schemas_cover_every_slash_command_one_to_one() {
        assert_eq!(COMMAND_SCHEMAS.len(), SLASH_COMMANDS.len());
        for spec in SLASH_COMMANDS {
            let schema = find_command_schema(spec.cmd)
                .unwrap_or_else(|| panic!("Missing CommandSchema for {}", spec.cmd));
            assert!(schema.format_signature().starts_with(spec.cmd));
        }
    }

    #[test]
    fn signature_help_highlights_active_slot_and_hides_provided_unordered_tokens() {
        let rt = CommandRuntimeContext {
            workspace_files: &["budget.xlsx".into(), "notes.md".into()],
            dataspace_addresses: &["budget.xlsx::Projections.column[revenue]".into()],
            table_columns: &["month".into(), "revenue".into(), "cost".into()],
            table_sheets: &["Projections".into()],
            comfy_workflows: &["moss-t2i".into(), "qwen-image".into()],
        };

        // 1. `/export ` highlights slot 0 `<format>` and suggests docx/pdf/html/md
        let sig1 = inspect_command_at_cursor("/export ", 8, &rt).unwrap();
        assert_eq!(sig1.cmd, "/export");
        assert!(sig1.param_chips[0].1, "slot 0 <format> must be active");
        assert!(sig1.completions.iter().any(|c| c.label == "docx"));
        assert!(sig1.completions.iter().any(|c| c.label == "pdf"));

        // 2. `/export pdf ` marks slot 0 provided and highlights slot 1 `[preset]`
        let sig2 = inspect_command_at_cursor("/export pdf ", 12, &rt).unwrap();
        assert!(sig2.param_chips[0].2, "slot 0 must be marked provided");
        assert!(sig2.param_chips[1].1, "slot 1 [preset] must be active");
        assert!(sig2.completions.iter().any(|c| c.label == "business"));
        assert!(!sig2.completions.iter().any(|c| c.label == "docx"));

        // 3. `/chart bar ` resolves live active table columns!
        let sig3 = inspect_command_at_cursor("/chart bar ", 11, &rt).unwrap();
        assert!(sig3.completions.iter().any(|c| c.label == "revenue"));
        assert!(sig3.completions.iter().any(|c| c.label == "month"));

        // 4. `/render 16:9 ` hides aspect ratios (already provided!) and offers mp/batch/workflows
        let sig4 = inspect_command_at_cursor("/render 16:9 ", 13, &rt).unwrap();
        assert!(sig4.param_chips[0].2, "aspect must be marked provided");
        assert!(!sig4.completions.iter().any(|c| c.label == "16:9" || c.label == "4:3"));
        assert!(sig4.completions.iter().any(|c| c.label == "2mp" && c.badge() == "option"));
        assert!(sig4.completions.iter().any(|c| c.label == "moss-t2i" && c.badge() == "option"));

        // 5. Semantic full-word badges across `/go ` (never generic `[node]` for documents/axes!)
        let rt_badges = CommandRuntimeContext {
            workspace_files: &["notes.md".into()],
            dataspace_addresses: &[
                "notes.md".into(),
                "section[opening]".into(),
                "paragraph[1]".into(),
                "sentence[1]".into(),
                "word[1]".into(),
                "budget.xlsx::Projections.column[revenue]".into(),
                "row[1]".into(),
                "cell[A1]".into(),
            ],
            ..Default::default()
        };
        let sig5 = inspect_command_at_cursor("/go ", 4, &rt_badges).unwrap();
        let badge_of = |lbl: &str| {
            sig5.completions
                .iter()
                .find(|c| c.label == lbl)
                .map(|c| c.badge())
        };
        assert_eq!(badge_of("notes.md"), Some("document"));
        assert_eq!(badge_of("section[opening]"), Some("section"));
        assert_eq!(badge_of("paragraph[1]"), Some("paragraph"));
        assert_eq!(badge_of("sentence[1]"), Some("sentence"));
        assert_eq!(badge_of("word[1]"), Some("word"));
        assert_eq!(badge_of("budget.xlsx::Projections.column[revenue]"), Some("column"));
        assert_eq!(badge_of("row[1]"), Some("row"));
        assert_eq!(badge_of("cell[A1]"), Some("cell"));
    }

    #[test]
    fn llm_action_validator_accepts_safe_valid_actions_and_blocks_unsafe_or_invalid() {
        let rt = CommandRuntimeContext {
            table_columns: &["month".into(), "revenue".into()],
            ..Default::default()
        };
        let reply = r#"Here is your chart and export:
```jinrai-action
/chart bar month revenue
/deck gallery
/export pdf business
/comfy unsafe render attempt
/chart bogus_type month revenue
/chart bar month nonexistent_col
/write delete everything
```
"#;
        let actions = extract_validated_llm_actions(reply, &rt);
        assert_eq!(actions.len(), 3, "got {actions:?}");
        assert_eq!(actions[0].command_line, "/chart bar month revenue");
        assert!(actions[0].auto_executable);
        assert_eq!(actions[1].command_line, "/deck gallery");
        assert!(actions[1].auto_executable);
        assert_eq!(actions[2].command_line, "/export pdf business");
        assert!(!actions[2].auto_executable, "/export must require 1-click user run");
    }
}
