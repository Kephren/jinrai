//! Phase 1.2: App-Wide Meta-Aware Typed Command & Parameter Schema.
//!
//! Single source of truth for all 42 slash commands powering:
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
    /// Installed ComfyUI Image Edit workflow stem (resolved live).
    ComfyEditWorkflow,
    /// Installed ComfyUI Image Pose workflow stem (resolved live).
    ComfyPoseWorkflow,
    /// Installed ComfyUI Image Inpaint/Outpaint workflow stem (resolved live).
    ComfyInpaintWorkflow,
    /// Installed ComfyUI Image Cutout workflow stem (resolved live).
    ComfyCutoutWorkflow,
    /// Installed ComfyUI Image Upscale workflow stem (resolved live).
    ComfyUpscaleWorkflow,
    /// ComfyUI aspect ratio (`16:9`, `1:1`, etc.).
    ComfyAspect,
    /// ComfyUI megapixel target (`1mp`, `2mp`, `3mp`).
    ComfyMp,
    /// ComfyUI Image Edit resolution (`native`, `0.5mp`, `1mp`..`4mp`).
    ComfyEditRes,
    /// ComfyUI Image Upscale factor (`1.5x`, `2x`, `3x`, `4x`).
    ComfyUpscaleScale,
    /// ComfyUI batch multiplier (`x1`..`x4`).
    ComfyBatch,
    /// Session gallery image target (slug / filename resolved live).
    ComfyImage,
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
    /// True for Studio prompt commands whose Line 1 holds optional typed settings only and
    /// whose prompt/instruction body strictly begins on Line 2+ (`\n`).
    pub fn body_on_newline(&self) -> bool {
        matches!(
            self.cmd,
            "/create-image"
                | "/edit-image"
                | "/pose-image"
                | "/render-image-prompt"
                | "/draft-image-prompt"
                | "/render-image-edit"
                | "/draft-image-edit"
        )
    }

    /// Formats a canonical usage signature (e.g. `"/export <format> [preset] [out]"` or
    /// `"/edit-image [workflow] [mp] [batch] ↵ <instruction>"`).
    pub fn format_signature(&self) -> String {
        if self.params.is_empty() {
            return self.cmd.to_string();
        }
        let body_nl = self.body_on_newline();
        let mut out = String::from(self.cmd);
        for p in self.params {
            out.push(' ');
            if body_nl && matches!(p.kind, ParamKind::FreeText) {
                out.push_str("↵ ");
            }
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
const COMFY_EDIT_RES_CHOICES: &[&str] = &["native", "0.5mp", "1mp", "1.5mp", "2mp", "3mp", "4mp"];
const COMFY_UPSCALE_SCALE_CHOICES: &[&str] = &["1.5x", "2x", "3x", "4x"];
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
        cmd: "/create-image",
        params: &[
            ParamSpec { name: "workflow", kind: ParamKind::ComfyWorkflow, required: false, unordered_token: true, hint: "Optional Create workflow (leave blank for configured default)" },
            ParamSpec { name: "aspect", kind: ParamKind::ComfyAspect, required: false, unordered_token: true, hint: "Optional aspect ratio (16:9, 1:1, 4:3…)" },
            ParamSpec { name: "mp", kind: ParamKind::ComfyMp, required: false, unordered_token: true, hint: "Optional resolution (1mp, 1.5mp, 2mp, 3mp)" },
            ParamSpec { name: "batch", kind: ParamKind::ComfyBatch, required: false, unordered_token: true, hint: "Optional batch count (x1..x4)" },
            ParamSpec { name: "prompt", kind: ParamKind::FreeText, required: true, unordered_token: false, hint: "Exact literal image prompt on Line 2+ sent directly to ComfyUI" },
        ],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/edit-image",
        params: &[
            ParamSpec { name: "workflow", kind: ParamKind::ComfyEditWorkflow, required: false, unordered_token: true, hint: "Optional Edit workflow (e.g. qwen-edit-quality, qwen-edit-turbo)" },
            ParamSpec { name: "mp", kind: ParamKind::ComfyEditRes, required: false, unordered_token: true, hint: "Optional resolution (native, 1mp, 2mp, 3mp, 4mp)" },
            ParamSpec { name: "batch", kind: ParamKind::ComfyBatch, required: false, unordered_token: true, hint: "Optional batch count (x1..x4)" },
            ParamSpec { name: "instruction", kind: ParamKind::FreeText, required: true, unordered_token: false, hint: "Describe the visual edit on Line 2+ for the Active Image" },
        ],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/pose-image",
        params: &[
            ParamSpec { name: "workflow", kind: ParamKind::ComfyPoseWorkflow, required: false, unordered_token: true, hint: "Optional Pose workflow (e.g. qwen-pose-turbo)" },
            ParamSpec { name: "aspect", kind: ParamKind::ComfyAspect, required: false, unordered_token: true, hint: "Optional aspect ratio (3:2, 16:9, 1:1, 3:4…)" },
            ParamSpec { name: "mp", kind: ParamKind::ComfyMp, required: false, unordered_token: true, hint: "Optional resolution (1mp, 1.5mp, 2mp, 3mp)" },
            ParamSpec { name: "batch", kind: ParamKind::ComfyBatch, required: false, unordered_token: true, hint: "Optional batch count (x1..x4)" },
            ParamSpec { name: "prompt", kind: ParamKind::FreeText, required: true, unordered_token: false, hint: "Pose scene prompt on Line 2+ — write SUBJECT in ALL CAPS where the reference belongs (auto-prepended if omitted)" },
        ],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/inpaint-image",
        params: &[
            ParamSpec { name: "workflow", kind: ParamKind::ComfyInpaintWorkflow, required: false, unordered_token: true, hint: "Optional Inpaint workflow (e.g. sdxl-fooocus-inpaint, lama-remove)" },
            ParamSpec { name: "image", kind: ParamKind::ComfyImage, required: false, unordered_token: true, hint: "Optional target image (defaults to Active Image)" },
            ParamSpec { name: "prompt", kind: ParamKind::FreeText, required: false, unordered_token: false, hint: "Optional inpaint prompt (pre-fills Kōbō Inpaint prompt bar)" },
        ],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/erase-image",
        params: &[
            ParamSpec { name: "image", kind: ParamKind::ComfyImage, required: false, unordered_token: true, hint: "Optional target image (defaults to Active Image)" },
        ],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/outpaint-image",
        params: &[
            ParamSpec { name: "workflow", kind: ParamKind::ComfyInpaintWorkflow, required: false, unordered_token: true, hint: "Optional Inpaint workflow (defaults to sdxl-fooocus-inpaint)" },
            ParamSpec { name: "aspect", kind: ParamKind::ComfyAspect, required: false, unordered_token: true, hint: "Optional target aspect ratio to pre-pad (e.g. 16:9, 4:3, 1:1)" },
            ParamSpec { name: "image", kind: ParamKind::ComfyImage, required: false, unordered_token: true, hint: "Optional target image (defaults to Active Image)" },
            ParamSpec { name: "prompt", kind: ParamKind::FreeText, required: false, unordered_token: false, hint: "Optional outpaint extension prompt" },
        ],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/cutout-image",
        params: &[
            ParamSpec { name: "workflow", kind: ParamKind::ComfyCutoutWorkflow, required: false, unordered_token: true, hint: "Optional Cutout workflow (e.g. birefnet-cutout)" },
            ParamSpec { name: "image", kind: ParamKind::ComfyImage, required: false, unordered_token: true, hint: "Optional target image (defaults to Active Image)" },
        ],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/crop-image",
        params: &[
            ParamSpec { name: "aspect", kind: ParamKind::ComfyAspect, required: false, unordered_token: true, hint: "Optional initial crop aspect ratio (16:9, 4:3, 1:1, 3:2, 9:16)" },
            ParamSpec { name: "image", kind: ParamKind::ComfyImage, required: false, unordered_token: true, hint: "Optional target image (defaults to Active Image)" },
        ],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/upscale-image",
        params: &[
            ParamSpec { name: "workflow", kind: ParamKind::ComfyUpscaleWorkflow, required: false, unordered_token: true, hint: "Optional Upscale workflow (e.g. seedvr2-upscale, hybrid-upscale)" },
            ParamSpec { name: "scale", kind: ParamKind::ComfyUpscaleScale, required: false, unordered_token: true, hint: "Optional scale factor (1.5x, 2x, 3x, 4x)" },
        ],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/render-image-prompt",
        params: &[
            ParamSpec { name: "workflow", kind: ParamKind::ComfyWorkflow, required: false, unordered_token: true, hint: "Optional Create workflow (leave blank for configured default)" },
            ParamSpec { name: "aspect", kind: ParamKind::ComfyAspect, required: false, unordered_token: true, hint: "Optional aspect ratio (16:9, 1:1, 4:3…)" },
            ParamSpec { name: "mp", kind: ParamKind::ComfyMp, required: false, unordered_token: true, hint: "Optional resolution (1mp, 1.5mp, 2mp, 3mp)" },
            ParamSpec { name: "batch", kind: ParamKind::ComfyBatch, required: false, unordered_token: true, hint: "Optional batch count (x1..x4)" },
            ParamSpec { name: "description", kind: ParamKind::FreeText, required: true, unordered_token: false, hint: "Describe the image on Line 2+ — LLM crafts the prompt and renders once" },
        ],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/draft-image-prompt",
        params: &[
            ParamSpec { name: "workflow", kind: ParamKind::ComfyWorkflow, required: false, unordered_token: true, hint: "Optional Create workflow context" },
            ParamSpec { name: "aspect", kind: ParamKind::ComfyAspect, required: false, unordered_token: true, hint: "Optional aspect ratio hint" },
            ParamSpec { name: "mp", kind: ParamKind::ComfyMp, required: false, unordered_token: true, hint: "Optional resolution hint" },
            ParamSpec { name: "description", kind: ParamKind::FreeText, required: true, unordered_token: false, hint: "Describe or refine an image prompt on Line 2+ (draft only — does not render)" },
        ],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/render-image-edit",
        params: &[
            ParamSpec { name: "workflow", kind: ParamKind::ComfyEditWorkflow, required: false, unordered_token: true, hint: "Optional Edit workflow (e.g. qwen-edit-quality, qwen-edit-turbo)" },
            ParamSpec { name: "mp", kind: ParamKind::ComfyEditRes, required: false, unordered_token: true, hint: "Optional resolution (native, 1mp, 2mp, 3mp, 4mp)" },
            ParamSpec { name: "batch", kind: ParamKind::ComfyBatch, required: false, unordered_token: true, hint: "Optional batch count (x1..x4)" },
            ParamSpec { name: "instruction", kind: ParamKind::FreeText, required: true, unordered_token: false, hint: "Describe the edit on Line 2+ — Vision LLM rewrites a precise edit prompt and runs ComfyUI Edit" },
        ],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/draft-image-edit",
        params: &[
            ParamSpec { name: "workflow", kind: ParamKind::ComfyEditWorkflow, required: false, unordered_token: true, hint: "Optional Edit workflow context (e.g. qwen-edit-quality, qwen-edit-turbo)" },
            ParamSpec { name: "mp", kind: ParamKind::ComfyEditRes, required: false, unordered_token: true, hint: "Optional resolution hint (native, 1mp, 2mp, 3mp)" },
            ParamSpec { name: "instruction", kind: ParamKind::FreeText, required: true, unordered_token: false, hint: "Describe the edit on Line 2+ — Vision LLM inspects the image(s) and drafts an Edit prompt card" },
        ],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/describe",
        params: &[
            ParamSpec { name: "focus", kind: ParamKind::FreeText, required: false, unordered_token: false, hint: "Optional focus (e.g. lighting, typography, OCR text, materials)" },
        ],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/critique",
        params: &[
            ParamSpec { name: "focus", kind: ParamKind::FreeText, required: false, unordered_token: false, hint: "Optional focus (e.g. anatomy, lighting, composition, UI hierarchy)" },
        ],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/reverse-prompt",
        params: &[
            ParamSpec { name: "target", kind: ParamKind::Enum(&["qwen", "moss", "flux", "sdxl", "general"]), required: false, unordered_token: true, hint: "Optional target generator style: qwen | moss | flux | sdxl | general" },
            ParamSpec { name: "notes", kind: ParamKind::FreeText, required: false, unordered_token: false, hint: "Optional twist or elements to emphasize/change" },
        ],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/compare",
        params: &[
            ParamSpec { name: "focus", kind: ParamKind::FreeText, required: false, unordered_token: false, hint: "Optional focus (e.g. lighting, detail, composition, which render wins)" },
        ],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/search-web",
        params: &[ParamSpec { name: "query", kind: ParamKind::FreeText, required: true, unordered_token: false, hint: "Live web search query" }],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/search-picture",
        params: &[ParamSpec { name: "subject", kind: ParamKind::FreeText, required: true, unordered_token: false, hint: "Real photo subject on Wikipedia/Wikimedia" }],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/write-file",
        params: &[ParamSpec { name: "change", kind: ParamKind::FreeText, required: true, unordered_token: false, hint: "Describe the edit to make in the active Workspace doc" }],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/new-file",
        params: &[ParamSpec { name: "files", kind: ParamKind::FreeText, required: true, unordered_token: false, hint: "One or more workspace filenames (e.g. notes.md budget.csv)" }],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/edit-file",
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
        cmd: "/save-file",
        params: &[ParamSpec { name: "file", kind: ParamKind::WorkspaceFile, required: true, unordered_token: false, hint: "Target filename in Workspace for latest reply" }],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/open-file",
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
            ParamSpec { name: "subcmd", kind: ParamKind::Enum(&["delim", "header", "quotes", "write-quotes", "sheet", "export"]), required: false, unordered_token: false, hint: "Table action: delim | header | quotes | write-quotes | sheet | export" },
            ParamSpec { name: "value", kind: ParamKind::TableSheet, required: false, unordered_token: false, hint: "Delimiter (, \\t | ;), on/off, minimal/always/never, sheet name, or xlsx/csv" },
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
        params: &[ParamSpec { name: "mode", kind: ParamKind::Enum(&["undo"]), required: false, unordered_token: false, hint: "Omit to browse snapshots, or `undo` to revert latest edit" }],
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
        params: &[
            ParamSpec { name: "view", kind: ParamKind::Enum(&["gallery", "inspect", "compare", "matrix", "web", "spark", "favorites", "all", "session", "trash"]), required: false, unordered_token: false, hint: "Deck view/scope: gallery | inspect | compare | matrix | web | spark | favorites | all | session | trash" },
            ParamSpec { name: "axis", kind: ParamKind::Enum(&["seeds", "workflows", "ar"]), required: false, unordered_token: false, hint: "For matrix: seeds | workflows | ar" },
        ],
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
        cmd: "/storyboard",
        params: &[
            ParamSpec { name: "flag", kind: ParamKind::Enum(&["--go"]), required: false, unordered_token: true, hint: "Pass --go to auto-render all 3 storyboard frames" },
            ParamSpec { name: "concept", kind: ParamKind::FreeText, required: true, unordered_token: false, hint: "Visual concept for 3-frame storyboard" },
        ],
        ai_safe_action: false,
        ai_auto_exec: false,
    },
    CommandSchema {
        cmd: "/moodboard",
        params: &[
            ParamSpec { name: "mode", kind: ParamKind::Enum(&["open", "add", "palette", "pin"]), required: false, unordered_token: false, hint: "Moodboard mode: open | add <note> | palette #hex,... | pin" },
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
        params: &[ParamSpec { name: "mode", kind: ParamKind::Enum(&["reset"]), required: false, unordered_token: false, hint: "Omit to run Prose Radar, or pass `reset` to clear baseline" }],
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
        params: &[ParamSpec { name: "option", kind: ParamKind::Enum(&["doc", "light", "standard", "strict", "on", "off", "--ai", "dialect", "ignore", "autocorrect", "reset-ignored", "reset-analytics"]), required: false, unordered_token: false, hint: "doc | light | standard | strict | on | off | --ai | dialect | ignore | autocorrect | reset-ignored | reset-analytics" }],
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
        cmd: "/shosai",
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

/// Looks up the typed `CommandSchema` for `cmd` (resolving silent aliases too, e.g. `/comfy`, `/read`).
pub fn find_command_schema(cmd: &str) -> Option<&'static CommandSchema> {
    let low = cmd.trim().to_ascii_lowercase();
    if let Some(found) = COMMAND_SCHEMAS.iter().find(|s| s.cmd == low) {
        return Some(found);
    }
    let canonical = match low.as_str() {
        "/comfy" => "/create-image",
        "/pose" => "/pose-image",
        "/inpaint" => "/inpaint-image",
        "/erase" => "/erase-image",
        "/outpaint" => "/outpaint-image",
        "/cutout" => "/cutout-image",
        "/crop" => "/crop-image",
        "/upscale" => "/upscale-image",
        "/mood" | "/board" => "/moodboard",
        "/edit" => "/edit-file",
        "/new" => "/new-file",
        "/open" => "/open-file",
        "/save" => "/save-file",
        "/write" => "/write-file",
        "/read" => "/go",
        "/unpin" => "/pin",
        "/undo-edit" => "/history",
        "/validate" => "/format",
        _ => return None,
    };
    COMMAND_SCHEMAS.iter().find(|s| s.cmd == canonical)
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
    pub comfy_edit_workflows: &'a [String],
    pub comfy_pose_workflows: &'a [String],
    pub comfy_inpaint_workflows: &'a [String],
    pub comfy_cutout_workflows: &'a [String],
    pub comfy_upscale_workflows: &'a [String],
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
    /// True when the user typed non-option prose on Line 1 of a multiline command (`/draw-image`,
    /// `/draft-prompt`, `/create-image`, `/edit-image`, `/pose-image`) instead of starting Line 2 with Enter.
    pub is_warning: bool,
    /// 1-click `(fixed_prompt_text, cursor_after)` that inserts `\n` right before the first
    /// non-option word on Line 1 so prose moves cleanly onto Line 2.
    pub newline_fix: Option<(String, usize)>,
}

fn token_matches_param_kind(tok: &str, kind: ParamKind, rt: &CommandRuntimeContext<'_>) -> bool {
    let low = tok.trim().to_ascii_lowercase();
    if low.is_empty() {
        return false;
    }
    match kind {
        ParamKind::Enum(vals) => vals.iter().any(|v| v.eq_ignore_ascii_case(&low)),
        ParamKind::ComfyAspect => {
            COMFY_ASPECT_CHOICES.iter().any(|v| *v == low)
                || matches!(low.as_str(), "portrait" | "landscape" | "square" | "wide" | "tall")
                || ((low.contains(':') || low.contains('/'))
                    && low
                        .split([':', '/'])
                        .all(|p| !p.is_empty() && p.parse::<u32>().is_ok()))
        }
        ParamKind::ComfyMp => low.ends_with("mp") && low[..low.len() - 2].parse::<f32>().is_ok(),
        ParamKind::ComfyEditRes => crate::comfy::parse_edit_res_token(&low).is_some(),
        ParamKind::ComfyUpscaleScale => {
            let trimmed = low.trim_end_matches('×').trim_end_matches('x');
            (low.ends_with('x') || low.ends_with('×'))
                && trimmed.parse::<f64>().is_ok_and(|v| (1.0..=8.0).contains(&v))
        }
        ParamKind::ComfyBatch => {
            (low.starts_with('x') && low[1..].parse::<u8>().is_ok_and(|n| (1..=8).contains(&n)))
                || (low.ends_with('x')
                    && low[..low.len() - 1]
                        .parse::<u8>()
                        .is_ok_and(|n| (1..=8).contains(&n)))
                || low
                    .strip_prefix("batch=")
                    .or_else(|| low.strip_prefix("count="))
                    .is_some_and(|v| v.parse::<u8>().is_ok_and(|n| (1..=8).contains(&n)))
        }
        ParamKind::ComfyWorkflow => rt
            .comfy_workflows
            .iter()
            .any(|w| w.eq_ignore_ascii_case(&low)),
        ParamKind::ComfyEditWorkflow => rt
            .comfy_edit_workflows
            .iter()
            .any(|w| w.eq_ignore_ascii_case(&low)),
        ParamKind::ComfyPoseWorkflow => rt
            .comfy_pose_workflows
            .iter()
            .any(|w| w.eq_ignore_ascii_case(&low)),
        ParamKind::ComfyInpaintWorkflow => rt
            .comfy_inpaint_workflows
            .iter()
            .any(|w| w.eq_ignore_ascii_case(&low)),
        ParamKind::ComfyCutoutWorkflow => rt
            .comfy_cutout_workflows
            .iter()
            .any(|w| w.eq_ignore_ascii_case(&low)),
        ParamKind::ComfyUpscaleWorkflow => rt
            .comfy_upscale_workflows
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
        ParamKind::ComfyImage | ParamKind::FreeText => true,
    }
}

pub fn candidates_for_param(kind: ParamKind, rt: &CommandRuntimeContext<'_>) -> Vec<String> {
    match kind {
        ParamKind::Enum(vals) => vals.iter().map(|v| (*v).to_string()).collect(),
        ParamKind::ComfyAspect => COMFY_ASPECT_CHOICES.iter().map(|v| (*v).to_string()).collect(),
        ParamKind::ComfyMp => COMFY_MP_CHOICES.iter().map(|v| (*v).to_string()).collect(),
        ParamKind::ComfyEditRes => COMFY_EDIT_RES_CHOICES.iter().map(|v| (*v).to_string()).collect(),
        ParamKind::ComfyUpscaleScale => COMFY_UPSCALE_SCALE_CHOICES
            .iter()
            .map(|v| (*v).to_string())
            .collect(),
        ParamKind::ComfyBatch => COMFY_BATCH_CHOICES.iter().map(|v| (*v).to_string()).collect(),
        ParamKind::ComfyWorkflow => rt.comfy_workflows.to_vec(),
        ParamKind::ComfyEditWorkflow => rt.comfy_edit_workflows.to_vec(),
        ParamKind::ComfyPoseWorkflow => rt.comfy_pose_workflows.to_vec(),
        ParamKind::ComfyInpaintWorkflow => rt.comfy_inpaint_workflows.to_vec(),
        ParamKind::ComfyCutoutWorkflow => rt.comfy_cutout_workflows.to_vec(),
        ParamKind::ComfyUpscaleWorkflow => rt.comfy_upscale_workflows.to_vec(),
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
        ParamKind::ComfyImage | ParamKind::FreeText => Vec::new(),
    }
}

/// Returns human-friendly title-case label for any command (e.g. `"/create-image"` → `"Create Image"`).
pub fn command_display_label(cmd: &str) -> String {
    match cmd.trim() {
        "/search-web" => "Search Web".to_string(),
        "/search-picture" => "Search Picture".to_string(),
        "/go" => "Go To".to_string(),
        "/new" => "New File".to_string(),
        "/edit" => "Edit File".to_string(),
        "/open" => "Open File".to_string(),
        "/save" => "Save Reply".to_string(),
        "/shosai" => "Shosai Mode".to_string(),
        "/radar" => "Prose Radar".to_string(),
        "/compact" => "Compact Session".to_string(),
        "/render" => "Re-Render".to_string(),
        other => other
            .trim_start_matches('/')
            .split(['-', '_'])
            .filter(|s| !s.is_empty())
            .map(|part| {
                let mut chars = part.chars();
                match chars.next() {
                    Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// Resolves live typed candidate values for a parameter slot in the Unified Hairline Action Row,
/// including context-dependent slots like `/table <subcmd> <value>` and `/pin <target|address>`.
pub fn candidates_for_command_slot(
    cmd: &str,
    slot_idx: usize,
    kind: ParamKind,
    prior_values: &[Option<String>],
    rt: &CommandRuntimeContext<'_>,
) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut push = |val: String| {
        if seen.insert(val.to_ascii_lowercase()) {
            out.push(val);
        }
    };
    if cmd == "/table" && slot_idx == 1 {
        if let Some(sub) = prior_values
            .first()
            .and_then(|v| v.as_deref())
            .map(str::to_ascii_lowercase)
        {
            match sub.as_str() {
                "delim" | "delimiter" => {
                    for c in [",", "tab", "pipe", "semi"] {
                        push(c.to_string());
                    }
                    return out;
                }
                "header" | "headers" | "quotes" | "quote" => {
                    for c in ["on", "off"] {
                        push(c.to_string());
                    }
                    return out;
                }
                "write-quotes" | "write_quotes" => {
                    for c in ["minimal", "always", "never"] {
                        push(c.to_string());
                    }
                    return out;
                }
                "export" => {
                    for c in ["out.xlsx", "out.csv", "out.tsv"] {
                        push(c.to_string());
                    }
                    return out;
                }
                "sheet" => {
                    for s in candidates_for_param(ParamKind::TableSheet, rt) {
                        push(s);
                    }
                    return out;
                }
                _ => {}
            }
        }
    }
    for c in candidates_for_param(kind, rt) {
        push(c);
    }
    if cmd == "/pin" && slot_idx == 0 {
        for c in candidates_for_param(ParamKind::DataspaceAddress, rt) {
            push(c);
        }
    }
    out
}

/// Finds the byte span `(start, end)` of the first line break in `s`, handling LF (`\n`),
/// Windows CRLF (`\r\n`), bare CR (`\r`), and Unicode Line/Paragraph Separators (`\u{2028}`/`\u{2029}`).
fn find_first_line_break(s: &str) -> Option<(usize, usize)> {
    for (idx, ch) in s.char_indices() {
        match ch {
            '\n' => return Some((idx, idx + 1)),
            '\r' => {
                let end = if s.as_bytes().get(idx + 1) == Some(&b'\n') {
                    idx + 2
                } else {
                    idx + 1
                };
                return Some((idx, end));
            }
            '\u{2028}' | '\u{2029}' => return Some((idx, idx + ch.len_utf8())),
            _ => {}
        }
    }
    None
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

    let body_nl = schema.body_on_newline();
    if body_nl {
        // Strict multiline header/body contract (cross-platform: LF, CRLF, CR, U+2028/U+2029):
        // Line 1 (`cmd_end..nl_start`) holds ONLY optional typed settings.
        // Line 2+ (`nl_end..`) holds the literal `<prompt>` / `<instruction>` / `<description>`.
        let first_nl = find_first_line_break(&prompt[cmd_end..])
            .map(|(s, e)| (cmd_end + s, cmd_end + e));
        let cursor_on_body = first_nl.is_some_and(|(_, nl_end)| cur >= nl_end);
        let header_end = first_nl.map(|(nl_start, _)| nl_start).unwrap_or(prompt.len());
        let scan_end = if cursor_on_body { header_end } else { cur.min(header_end) };

        let header_before = &prompt[cmd_end..scan_end];
        let trailing_ws = header_before
            .chars()
            .next_back()
            .is_some_and(|c| c == ' ' || c == '\t');
        let bytes = prompt.as_bytes();
        let mut i = cmd_end;
        let mut spans: Vec<(usize, usize)> = Vec::new();
        while i < scan_end {
            while i < scan_end && matches!(bytes[i], b' ' | b'\t' | b'\r') {
                i += 1;
            }
            if i >= scan_end {
                break;
            }
            let s = i;
            while i < scan_end && !matches!(bytes[i], b' ' | b'\t' | b'\r' | b'\n') {
                i += 1;
            }
            if i > s {
                spans.push((s, i));
            }
        }
        let mut completed_tokens: Vec<(&str, usize)> = Vec::new();
        let mut tok_start_in_prompt = cur;
        let mut cur_prefix = "";
        if cursor_on_body || trailing_ws {
            for &(s, e) in &spans {
                completed_tokens.push((&prompt[s..e], s));
            }
        } else if let Some(&(last_s, last_e)) = spans.last() {
            for &(s, e) in &spans[..spans.len() - 1] {
                completed_tokens.push((&prompt[s..e], s));
            }
            tok_start_in_prompt = last_s;
            cur_prefix = &prompt[last_s..last_e];
        }

        let mut provided = vec![false; schema.params.len()];
        let mut unknown_header_tok: Option<(&str, usize)> = None;
        for &(tok, tok_start) in &completed_tokens {
            let mut matched = false;
            for (pi, p) in schema.params.iter().enumerate() {
                if p.unordered_token && !provided[pi] && token_matches_param_kind(tok, p.kind, rt) {
                    provided[pi] = true;
                    matched = true;
                    break;
                }
            }
            if !matched {
                // Accept valid `parse_render_overrides` key=value flags (`seed=`, `steps=`, `cfg=`,
                // `workflow=`, `same-seed`) on Line 1 of non-edit Studio commands without warning!
                let low = tok.to_ascii_lowercase();
                let is_kv_override = schema.cmd != "/edit-image"
                    && (low.starts_with("seed=")
                        || low.starts_with("seed:")
                        || low.starts_with("steps=")
                        || low.starts_with("steps:")
                        || low.starts_with("cfg=")
                        || low.starts_with("cfg:")
                        || low.starts_with("workflow=")
                        || low.starts_with("workflow:"));
                if is_kv_override {
                    matched = true;
                }
            }
            if !matched && unknown_header_tok.is_none() {
                unknown_header_tok = Some((tok, tok_start));
            }
        }
        let body_has_text = first_nl
            .map(|(_, nl_end)| !prompt[nl_end..].trim().is_empty())
            .unwrap_or(false);
        let body_param = schema.params.last();
        let body_name = body_param.map(|p| p.name).unwrap_or("prompt");
        let body_idx = schema.params.len().saturating_sub(1);

        let mut completions: Vec<CompletionItem> = Vec::new();
        if !cursor_on_body && unknown_header_tok.is_none() {
            let mut raw_cands: Vec<(String, SuggestionSource)> = Vec::new();
            let mut seen_cands = HashSet::new();
            for (pi, p) in schema.params.iter().enumerate() {
                if p.unordered_token && !provided[pi] {
                    for c in candidates_for_param(p.kind, rt) {
                        if seen_cands.insert(c.to_ascii_lowercase()) {
                            raw_cands.push((c, SuggestionSource::SlashCommand));
                        }
                    }
                }
            }
            let prefix_low = cur_prefix.to_ascii_lowercase();
            let before = &prompt[..tok_start_in_prompt];
            let after = &prompt[cur..];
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
            if !prefix_low.is_empty() {
                completions.sort_by_key(|it| {
                    let l = it.label.to_ascii_lowercase();
                    (u8::from(!l.starts_with(&prefix_low)), l.len())
                });
            }
            completions.truncate(12);
        }

        // Detect prose typed on Line 1 either after a space (`unknown_header_tok`) OR mid-word
        // when `cur_prefix` doesn't match any remaining setting candidate.
        let split_start_opt: Option<(&str, usize)> = if cursor_on_body {
            None
        } else if let Some(u) = unknown_header_tok {
            Some(u)
        } else if !cur_prefix.is_empty() && completions.is_empty() {
            Some((cur_prefix, tok_start_in_prompt))
        } else {
            None
        };
        let is_warning = split_start_opt.is_some();
        let newline_fix = split_start_opt.map(|(_, split_at)| {
            let left = prompt[..split_at].trim_end_matches([' ', '\t']);
            let right = &prompt[split_at..];
            let fixed = format!("{left}\n{right}");
            let removed_spaces = split_at.saturating_sub(left.len());
            let new_cur = cur.saturating_sub(removed_spaces) + 1;
            let fixed_len = fixed.len();
            (fixed, new_cur.min(fixed_len))
        });

        let param_chips: Vec<(String, bool, bool)> = schema
            .params
            .iter()
            .enumerate()
            .map(|(pi, p)| {
                let is_body = pi == body_idx && matches!(p.kind, ParamKind::FreeText);
                let label = if is_body {
                    format!("↵ <{}>", p.name)
                } else {
                    format!("[{}]", p.name)
                };
                let is_active = if cursor_on_body || is_warning {
                    is_body
                } else {
                    !is_body && !provided[pi]
                };
                let is_done = if is_body { body_has_text } else { provided[pi] };
                (label, is_active, is_done)
            })
            .collect();

        let active_hint = if let Some((bad, _)) = split_start_opt {
            format!(
                "⚠ '{bad}' isn't a Line 1 setting — press Enter to put <{body_name}> on Line 2"
            )
        } else if cursor_on_body {
            let h = body_param.map(|p| p.hint).unwrap_or(desc);
            format!("{h} • Ctrl+Enter to submit")
        } else {
            format!(
                "Line 1: optional settings (or press Enter for <{body_name}> on Line 2)"
            )
        };

        return Some(ActiveSignatureHelp {
            cmd: schema.cmd,
            description: desc,
            param_chips,
            active_hint,
            completions,
            is_warning,
            newline_fix,
        });
    }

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
                    | ParamKind::ComfyEditWorkflow
                    | ParamKind::ComfyPoseWorkflow
                    | ParamKind::ComfyInpaintWorkflow
                    | ParamKind::ComfyCutoutWorkflow
                    | ParamKind::ComfyUpscaleWorkflow
                    | ParamKind::ComfyAspect
                    | ParamKind::ComfyMp
                    | ParamKind::ComfyEditRes
                    | ParamKind::ComfyUpscaleScale
                    | ParamKind::ComfyBatch
                    | ParamKind::ComfyImage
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
        // Also surface unprovided leading flags/options (e.g. `--story`, `--go`, `--fast`,
        // or `/edit-image` workflow/mp/batch tokens) while still before free-text positional input.
        if next_positional == 0 || cur_prefix.starts_with('-') {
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
            // Per-subcommand `/table` second-slot completions
            if schema.cmd == "/table" && ai == 1 {
                if let Some(sub) = completed_tokens.first().map(|s| s.to_ascii_lowercase()) {
                    match sub.as_str() {
                        "delim" | "delimiter" => {
                            for c in [",", "tab", "pipe", "semi"] {
                                if seen_cands.insert(c.to_string()) {
                                    raw_cands.push((c.to_string(), SuggestionSource::SlashCommand));
                                }
                            }
                        }
                        "header" | "headers" | "quotes" | "quote" => {
                            for c in ["on", "off"] {
                                if seen_cands.insert(c.to_string()) {
                                    raw_cands.push((c.to_string(), SuggestionSource::SlashCommand));
                                }
                            }
                        }
                        "write-quotes" | "write_quotes" => {
                            for c in ["minimal", "always", "never"] {
                                if seen_cands.insert(c.to_string()) {
                                    raw_cands.push((c.to_string(), SuggestionSource::SlashCommand));
                                }
                            }
                        }
                        "export" => {
                            for c in ["out.xlsx", "out.csv", "out.tsv"] {
                                if seen_cands.insert(c.to_string()) {
                                    raw_cands.push((c.to_string(), SuggestionSource::SlashCommand));
                                }
                            }
                        }
                        "sheet" => {
                            push_cands(ParamKind::TableSheet);
                        }
                        _ => {}
                    }
                }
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
        is_warning: false,
        newline_fix: None,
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
/// reply. Rejects unknown commands, unsafe/destructive commands (`/create-image`, `/write`, `/save`, etc.),
/// missing required parameters, or invalid static enum values—zero brittle tool-calling loops.
pub fn extract_validated_llm_actions(
    reply: &str,
    rt: &CommandRuntimeContext<'_>,
) -> Vec<ValidatedLlmAction> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut active_fence: Option<(char, usize)> = None;
    let mut in_action_fence = false;

    for raw_line in reply.lines() {
        let trimmed = raw_line.trim();
        let first_ch = trimmed.chars().next();
        if let Some(fch) = first_ch.filter(|&c| c == '`' || c == '~') {
            let flen = trimmed.chars().take_while(|&c| c == fch).count();
            if flen >= 3 {
                let rest = trimmed[flen..].trim();
                if let Some((open_ch, open_len)) = active_fence {
                    if fch == open_ch && flen >= open_len && rest.is_empty() {
                        active_fence = None;
                        in_action_fence = false;
                        continue;
                    }
                } else {
                    let lang = rest
                        .split_whitespace()
                        .next()
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    active_fence = Some((fch, flen));
                    in_action_fence = matches!(
                        lang.as_str(),
                        "jinrai-action" | "jinrai-actions" | "jinrai_action" | "jinrai_actions"
                    );
                    continue;
                }
            }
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
    // Validate static enum slots when provided (except `/pin` slot 0 which also accepts addresses,
    // `/filter` slot 0 which accepts filter expressions, and `/export` slot 1 which may be a filename
    // directly when the optional preset is omitted).
    for (idx, p) in schema.params.iter().enumerate() {
        if let Some(arg) = args.get(idx)
            && let ParamKind::Enum(vals) = p.kind
            && !matches!(schema.cmd, "/pin" | "/filter")
            && !(schema.cmd == "/export" && idx == 1 && arg.contains('.'))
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

/// A concrete, copy/yank-ready usage example for a slash command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandExample {
    /// Exact text to yank into the Prompt editor (may be multiline for Comfy prompt commands).
    pub snippet: &'static str,
    /// Brief human explanation of what this example does.
    pub note: &'static str,
}

/// Returns curated, practical usage examples for any slash command in `SLASH_COMMANDS`.
/// Every command in `SLASH_COMMANDS` is guaranteed to have at least one example (tested 1:1).
pub fn command_examples(cmd: &str) -> &'static [CommandExample] {
    match cmd.trim().to_ascii_lowercase().as_str() {
        "/render" => &[
            CommandExample {
                snippet: "/render",
                note: "Render the latest prompt card or Active Image Prompt with current defaults",
            },
            CommandExample {
                snippet: "/render 16:9 2mp x2",
                note: "Override aspect ratio, 2 MP resolution, and batch of 2 images",
            },
        ],
        "/create-image" => &[
            CommandExample {
                snippet: "/create-image 16:9 2mp\nA weathered Japanese coastal train station at golden hour, Kodak Portra 400",
                note: "Line 1 sets optional overrides; Line 2+ sends exact literal prompt to ComfyUI",
            },
            CommandExample {
                snippet: "/create-image\nEditorial studio portrait in soft window light, 85mm f/1.8",
                note: "Use configured workflow & aspect defaults with an exact prompt on Line 2+",
            },
        ],
        "/edit-image" => &[
            CommandExample {
                snippet: "/edit-image qwen-edit-quality 2mp\nChange the jacket to weathered olive canvas and add warm sunset rim light",
                note: "Edit the session's Active Image using a specific edit workflow and 2 MP target",
            },
            CommandExample {
                snippet: "/edit-image\nRemove the power lines in the sky and deepen the twilight clouds",
                note: "Edit the Active Image using your configured Image Edit workflow & resolution",
            },
        ],
        "/pose-image" => &[
            CommandExample {
                snippet: "/pose-image qwen-pose-turbo 3:2 2mp\n{SUBJECT}, seated at a rain-streaked jazz club counter holding an espresso cup, warm tungsten rim light",
                note: "Pose the Subject / Active Image in a new scene using `{SUBJECT}` interpolation",
            },
            CommandExample {
                snippet: "/pose-image\n{SUBJECT}, leaning over a wooden harbor railing at sunrise, sea breeze, candid 35mm photograph",
                note: "Use configured Pose workflow defaults (`{SUBJECT}` is auto-prepended if omitted)",
            },
        ],
        "/inpaint-image" => &[
            CommandExample {
                snippet: "/inpaint-image",
                note: "Open Kōbō Inpaint on the Active Image for masked ComfyUI inpainting",
            },
            CommandExample {
                snippet: "/inpaint-image sdxl-fooocus-inpaint an antique brass compass",
                note: "Open Kōbō Inpaint with SDXL Fooocus Inpaint and pre-filled prompt",
            },
        ],
        "/erase-image" => &[
            CommandExample {
                snippet: "/erase-image",
                note: "Open Kōbō Erase Object (LaMa) on the Active Image for 0-prompt object removal",
            },
        ],
        "/outpaint-image" => &[
            CommandExample {
                snippet: "/outpaint-image 16:9",
                note: "Open Kōbō Outpaint Frame pre-padded to 16:9 widescreen",
            },
            CommandExample {
                snippet: "/outpaint-image sdxl-fooocus-inpaint 16:9 Extend the wooden desk and sunlit window naturally",
                note: "Pre-pad to 16:9 with a custom extension prompt",
            },
        ],
        "/cutout-image" => &[
            CommandExample {
                snippet: "/cutout-image",
                note: "Remove background from the Active Image to a transparent RGBA PNG (BiRefNet)",
            },
            CommandExample {
                snippet: "/cutout-image birefnet-cutout",
                note: "Run a specific ComfyUI background-removal workflow on the Active Image",
            },
        ],
        "/crop-image" => &[
            CommandExample {
                snippet: "/crop-image",
                note: "Open Kōbō Local Crop (0-VRAM) on the Active Image",
            },
            CommandExample {
                snippet: "/crop-image 16:9",
                note: "Open Kōbō Local Crop locked to a 16:9 presentation aspect ratio",
            },
        ],
        "/upscale-image" => &[
            CommandExample {
                snippet: "/upscale-image",
                note: "Upscale the Active Image using your active Image Upscale workflow & scale",
            },
            CommandExample {
                snippet: "/upscale-image seedvr2-upscale 2x",
                note: "Upscale the Active Image with a specific workflow and 2× scale override",
            },
        ],
        "/render-image-prompt" => &[
            CommandExample {
                snippet: "/render-image-prompt 16:9 2mp\nA quiet rain-soaked Tokyo alley with warm paper lanterns and puddles",
                note: "Have the LLM craft an optimized prompt and render it once in ComfyUI",
            },
            CommandExample {
                snippet: "/render-image-prompt\nMinimalist mid-century coffee table book cover for an architecture monograph",
                note: "Use configured ComfyUI settings and describe the image on Line 2+",
            },
        ],
        "/draft-image-prompt" => &[
            CommandExample {
                snippet: "/draft-image-prompt 16:9\nBrutalist concrete lighthouse above dark Atlantic waves at dawn",
                note: "Collaborate with the LLM to draft/refine a Create prompt without rendering yet",
            },
        ],
        "/render-image-edit" => &[
            CommandExample {
                snippet: "/render-image-edit\nMake her pants olive green cargo pants and add warm coastal lifestyle details to the scene",
                note: "Vision LLM inspects the Active/attached image, rewrites a precise Edit prompt, and runs ComfyUI Edit",
            },
            CommandExample {
                snippet: "/render-image-edit qwen-edit-quality 2mp\nChange the jacket to weathered brown leather and shift the lighting to late golden hour",
                note: "Vision-grounded Edit prompt rewrite rendered with qwen-edit-quality at 2 MP",
            },
        ],
        "/draft-image-edit" => &[
            CommandExample {
                snippet: "/draft-image-edit\nMake her pants navy denim and add more personality to the scene while keeping her pose identical",
                note: "Vision LLM inspects the image and drafts a targeted Edit prompt card for review before running",
            },
        ],
        "/describe" => &[
            CommandExample {
                snippet: "/describe",
                note: "Describe attached Vision image(s) (or Active Image): subject, framing, lighting, and text",
            },
            CommandExample {
                snippet: "/describe transcribe all visible text and signage accurately",
                note: "Focus the Vision description on OCR, signage, or a specific visual aspect",
            },
        ],
        "/critique" => &[
            CommandExample {
                snippet: "/critique",
                note: "Critique attached Vision image(s) for anatomy, lighting, framing, and concrete edit fixes",
            },
            CommandExample {
                snippet: "/critique composition, lighting balance, and what to fix in ComfyUI Edit",
                note: "Target the critique on specific visual craft areas with actionable next steps",
            },
        ],
        "/reverse-prompt" => &[
            CommandExample {
                snippet: "/reverse-prompt qwen",
                note: "Reverse-engineer a ready-to-render Qwen-Image prompt card (auto-syncs to Active Directive)",
            },
            CommandExample {
                snippet: "/reverse-prompt moss keep the lighting and lens, shift palette to warm autumn",
                note: "Reverse-prompt for MOSS-Image with an optional stylistic twist",
            },
        ],
        "/compare" => &[
            CommandExample {
                snippet: "/compare",
                note: "Compare Deck Compare A & B images (or 2+ staged Vision images) side-by-side with Vision",
            },
            CommandExample {
                snippet: "/compare lighting, facial detail, and which render is stronger",
                note: "Compare Deck A/B or attached images focusing on specific visual criteria",
            },
        ],
        "/search-web" => &[
            CommandExample {
                snippet: "/search-web latest Rust GPUI release notes",
                note: "Search the live web and summarize findings (never triggers image generation)",
            },
        ],
        "/search-picture" => &[
            CommandExample {
                snippet: "/search-picture Fallingwater Frank Lloyd Wright",
                note: "Look up real reference photography on Wikipedia / Wikimedia",
            },
        ],
        "/write-file" | "/write" => &[
            CommandExample {
                snippet: "/write-file Tighten the opening paragraph and make the thesis punchier",
                note: "Ask the LLM to propose an inline diff edit to the active Workspace document",
            },
        ],
        "/new-file" | "/new" => &[
            CommandExample {
                snippet: "/new-file notes.md outline.md",
                note: "Create one or more empty Workspace files ready to edit",
            },
        ],
        "/edit-file" | "/edit" => &[
            CommandExample {
                snippet: "/edit-file notes.md",
                note: "Open a Workspace document directly in the Prompt editor",
            },
            CommandExample {
                snippet: "/edit-file config.yaml::server.port",
                note: "Yank a specific structured node into the editor to validate & splice back",
            },
        ],
        "/yank" => &[
            CommandExample {
                snippet: "/yank budget.xlsx::Projections.row[2]",
                note: "Jump to a dataspace address and pull that slice into the Prompt editor",
            },
            CommandExample {
                snippet: "/yank chapter1.md::section[opening].paragraph[1]",
                note: "Yank a single Markdown paragraph into the editor for surgical editing",
            },
        ],
        "/save-file" | "/save" => &[
            CommandExample {
                snippet: "/save-file summary.md",
                note: "Save the latest assistant reply directly to a Workspace file",
            },
        ],
        "/open-file" | "/open" => &[
            CommandExample {
                snippet: "/open-file notes.md",
                note: "Launch the Workspace file in your OS default external application",
            },
        ],
        "/go" => &[
            CommandExample {
                snippet: "/go chapter1.md::section[act-1].paragraph[2]",
                note: "Jump directly to a Markdown section, paragraph, sentence, or word",
            },
            CommandExample {
                snippet: "/go budget.xlsx::Projections.cell[B4]",
                note: "Jump to a specific spreadsheet sheet, row, column, or cell",
            },
        ],
        "/pin" => &[
            CommandExample {
                snippet: "/pin style-guide.md",
                note: "Pin a file or dataspace slice into the Context Pin Tray for LLM prompts",
            },
            CommandExample {
                snippet: "/pin clear",
                note: "Remove all items from the Context Pin Tray",
            },
        ],
        "/format" => &[
            CommandExample {
                snippet: "/format",
                note: "Pretty-format the active JSON, YAML, TOML, or XML document",
            },
            CommandExample {
                snippet: "/format check",
                note: "Validate syntax without modifying the file on disk",
            },
        ],
        "/table" => &[
            CommandExample {
                snippet: "/table",
                note: "Inspect column stats, delimiter, and structure of the active CSV/Excel sheet",
            },
            CommandExample {
                snippet: "/table export summary.csv",
                note: "Export the active table view (including filters) to a CSV file",
            },
        ],
        "/chart" => &[
            CommandExample {
                snippet: "/chart bar month revenue",
                note: "Render a bar chart from the active table's month and revenue columns",
            },
            CommandExample {
                snippet: "/chart line",
                note: "Auto-pick X/Y columns and render a line chart",
            },
        ],
        "/filter" => &[
            CommandExample {
                snippet: "/filter revenue > 5000",
                note: "Filter active table rows non-destructively with an expression",
            },
            CommandExample {
                snippet: "/filter clear",
                note: "Clear the active table filter and restore all rows",
            },
        ],
        "/history" => &[
            CommandExample {
                snippet: "/history",
                note: "Browse timestamped backup snapshots in .jinrai-backups/",
            },
            CommandExample {
                snippet: "/history undo",
                note: "Restore the active document to its latest backup snapshot",
            },
        ],
        "/export" => &[
            CommandExample {
                snippet: "/export pdf business",
                note: "Export the active document as a business-styled PDF",
            },
            CommandExample {
                snippet: "/export docx manuscript book.docx",
                note: "Export with the manuscript preset to a custom filename",
            },
        ],
        "/deck" => &[
            CommandExample {
                snippet: "/deck gallery",
                note: "Switch the Deck pane to the Gallery view",
            },
            CommandExample {
                snippet: "/deck matrix seeds 4",
                note: "Open the Deck Matrix sweep configured for 4 seed variations",
            },
        ],
        "/diverge" => &[
            CommandExample {
                snippet: "/diverge --visual Solarpunk ferry terminal in misty fjords",
                note: "Generate 4 contrasting visual directions for a creative concept",
            },
        ],
        "/spark" => &[
            CommandExample {
                snippet: "/spark all",
                note: "Roll 4 offline creative sparks (Constraint, Visual, Story, Palette)",
            },
            CommandExample {
                snippet: "/spark palette",
                note: "Roll a fresh color palette prompt card",
            },
        ],
        "/storyboard" => &[
            CommandExample {
                snippet: "/storyboard --go Quiet coastal bakery before sunrise",
                note: "Draft a 3-frame storyboard and queue all 3 renders in ComfyUI",
            },
        ],
        "/moodboard" => &[
            CommandExample {
                snippet: "/moodboard open",
                note: "Open the Workspace Mood & Idea Board",
            },
            CommandExample {
                snippet: "/moodboard palette #1E293B, #E2B857, #F8FAFC",
                note: "Append color swatches to the Workspace Moodboard",
            },
        ],
        "/scaffold" => &[
            CommandExample {
                snippet: "/scaffold novel",
                note: "Create a starter novel structure (chapters, outline, character bible)",
            },
            CommandExample {
                snippet: "/scaffold business",
                note: "Create a starter business workspace (brief, notes, budget)",
            },
        ],
        "/radar" => &[
            CommandExample {
                snippet: "/radar",
                note: "Run instant 0-token Prose Radar (echoes, filter words, adverbs, cadence)",
            },
        ],
        "/summarize" => &[
            CommandExample {
                snippet: "/summarize",
                note: "Summarize the active chapter into outline/summaries.md for continuity",
            },
        ],
        "/continuity" => &[
            CommandExample {
                snippet: "/continuity Mara",
                note: "Search every mention of a character, item, or phrase across your Workspace",
            },
        ],
        "/grammar" => &[
            CommandExample {
                snippet: "/grammar strict",
                note: "Switch live offline grammar checking to Strict mode",
            },
            CommandExample {
                snippet: "/grammar doc",
                note: "Run an offline grammar audit across the active document",
            },
        ],
        "/proofread" => &[
            CommandExample {
                snippet: "/proofread",
                note: "Run a voice-preserving proofread on your active prompt or document",
            },
            CommandExample {
                snippet: "/proofread pacing and dialogue clarity",
                note: "Focus the proofread review on specific editorial goals",
            },
        ],
        "/preflight" => &[
            CommandExample {
                snippet: "/preflight",
                note: "Open the 0-token Pre-Flight Checklist (spelling, grammar, Comfy lint, echoes)",
            },
        ],
        "/compact" => &[
            CommandExample {
                snippet: "/compact",
                note: "Summarize older turns in this session to reclaim context window",
            },
        ],
        "/shosai" => &[
            CommandExample {
                snippet: "/shosai",
                note: "Toggle distraction-free Shosai (書斎) Writing Mode",
            },
        ],
        "/guide" => &[
            CommandExample {
                snippet: "/guide how do I edit an image in ComfyUI?",
                note: "Search built-in guides and ask Jinr.ai how to use any workflow",
            },
            CommandExample {
                snippet: "/guide",
                note: "Open the interactive Workflow Guides tab in F1 Help",
            },
        ],
        _ => &[],
    }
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
            let examples = command_examples(spec.cmd);
            assert!(
                !examples.is_empty(),
                "Missing CommandExample(s) for {}",
                spec.cmd
            );
            for ex in examples {
                assert!(
                    ex.snippet.starts_with(spec.cmd),
                    "Example for {} must start with {}: {:?}",
                    spec.cmd,
                    spec.cmd,
                    ex.snippet
                );
                assert!(!ex.note.trim().is_empty());
            }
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
            comfy_edit_workflows: &["qwen-edit-quality".into(), "qwen-edit-turbo".into()],
            comfy_pose_workflows: &["qwen-pose-turbo".into()],
            comfy_inpaint_workflows: &["flux-inpaint-turbo".into(), "qwen-inpaint-turbo".into()],
            comfy_cutout_workflows: &["birefnet-cutout".into()],
            comfy_upscale_workflows: &["seedvr2-upscale".into(), "hybrid-upscale".into()],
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

        // 4b. `/edit-image ` offers Edit workflows + MP (`native`, `2mp`, `4mp`) + batch, and
        //     hides already-provided options while keeping remaining ones visible before `<instruction>`!
        let sig_edit1 = inspect_command_at_cursor("/edit-image ", 12, &rt).unwrap();
        assert!(sig_edit1.completions.iter().any(|c| c.label == "qwen-edit-quality"));
        assert!(sig_edit1.completions.iter().any(|c| c.label == "native"));
        assert!(sig_edit1.completions.iter().any(|c| c.label == "2mp"));
        assert!(sig_edit1.completions.iter().any(|c| c.label == "4mp"));
        let sig_edit2 =
            inspect_command_at_cursor("/edit-image qwen-edit-turbo ", 28, &rt).unwrap();
        assert!(sig_edit2.param_chips[0].2, "workflow must be marked provided");
        assert!(
            !sig_edit2
                .completions
                .iter()
                .any(|c| c.label == "qwen-edit-quality"),
            "Edit workflows must hide once workflow is already provided"
        );
        assert!(sig_edit2.completions.iter().any(|c| c.label == "native"));
        assert!(sig_edit2.completions.iter().any(|c| c.label == "2mp"));

        // 4c. `/upscale-image ` offers Upscale workflows + scale (`1.5x`..`4x`)
        let sig_up = inspect_command_at_cursor("/upscale-image ", 15, &rt).unwrap();
        assert!(sig_up.completions.iter().any(|c| c.label == "seedvr2-upscale"));
        assert!(sig_up.completions.iter().any(|c| c.label == "hybrid-upscale"));
        assert!(sig_up.completions.iter().any(|c| c.label == "2x"));
        assert!(sig_up.completions.iter().any(|c| c.label == "4x"));

        // 4d. `/reverse-prompt ` offers target generator presets (`qwen`, `moss`, `flux`, `sdxl`, `general`)
        let sig_rev = inspect_command_at_cursor("/reverse-prompt ", 16, &rt).unwrap();
        assert!(sig_rev.completions.iter().any(|c| c.label == "qwen"));
        assert!(sig_rev.completions.iter().any(|c| c.label == "moss"));
        assert!(sig_rev.completions.iter().any(|c| c.label == "flux"));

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
/create-image unsafe render attempt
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

    #[test]
    fn multiline_commands_handle_lf_crlf_cr_and_unicode_line_breaks_identically() {
        let rt = CommandRuntimeContext {
            comfy_workflows: &["qwen-turbo".into()],
            ..Default::default()
        };
        for sep in ["\n", "\r\n", "\r", "\u{2028}"] {
            let prompt = format!("/create-image qwen-turbo 16:9{sep}A golden lighthouse at dusk");
            // Cursor on Line 2+ (end of prompt) must recognize Line 1 settings & active body!
            let sig = inspect_command_at_cursor(&prompt, prompt.len(), &rt)
                .expect("signature help must activate for all OS line endings");
            assert!(!sig.is_warning, "line ending {sep:?} must not trigger Line-1 warning");
            assert!(sig.param_chips[0].2, "workflow slot should be marked provided ({sep:?})");
            assert!(sig.param_chips[1].2, "aspect slot should be marked provided ({sep:?})");
            assert!(sig.param_chips.last().unwrap().2, "body slot should be marked filled ({sep:?})");

            // Parser must extract identical settings and clean LF-only body
            let wfs = vec![crate::comfy::ComfyWorkflowSummary {
                stem: "qwen-turbo".into(),
                file_name: "qwen-turbo.json".into(),
                path: std::path::PathBuf::from("qwen-turbo.json"),
                info: Default::default(),
            }];
            let parsed = crate::comfy::parse_comfy_multiline_command(&prompt, "/create-image", &wfs)
                .unwrap_or_else(|e| panic!("line ending {sep:?} failed to parse: {e:?}"));
            assert_eq!(parsed.overrides.workflow.as_deref(), Some("qwen-turbo"));
            assert_eq!(parsed.overrides.aspect_ratio.as_deref(), Some("16:9"));
            assert_eq!(parsed.body, "A golden lighthouse at dusk");
        }

        // Multi-paragraph Windows CRLF body normalizes internal `\r\n` to `\n`
        let crlf_multi = "/create-image\r\nFirst paragraph.\r\n\r\nSecond paragraph.";
        let parsed = crate::comfy::parse_comfy_multiline_command(crlf_multi, "/create-image", &[])
            .expect("CRLF multi-paragraph body must parse");
        assert_eq!(parsed.body, "First paragraph.\n\nSecond paragraph.");
    }

    #[test]
    fn phase_1_4b_command_schema_aliases_table_slots_and_kv_overrides() {
        let rt = CommandRuntimeContext {
            table_sheets: &["Summary".into(), "RawData".into()],
            comfy_workflows: &["qwen-turbo".into()],
            ..Default::default()
        };

        // 1. Silent aliases resolve cleanly to canonical schemas
        assert_eq!(find_command_schema("/comfy").map(|s| s.cmd), Some("/create-image"));
        assert_eq!(find_command_schema("/read").map(|s| s.cmd), Some("/go"));
        assert_eq!(find_command_schema("/pose").map(|s| s.cmd), Some("/pose-image"));

        // 2. Line-1 key=value render overrides + aspect keywords do not trigger false warning
        let kv_prompt = "/create-image landscape seed=42 steps=20 cfg=4.5\nA lighthouse";
        let sig_kv = inspect_command_at_cursor(kv_prompt, kv_prompt.len(), &rt).unwrap();
        assert!(!sig_kv.is_warning, "valid Line-1 kv overrides must not warn");

        // 3. Per-subcommand `/table` slot-1 completions work in both signature help and Action Row helper
        let sig_delim = inspect_command_at_cursor("/table delim ", 13, &rt).unwrap();
        assert!(sig_delim.completions.iter().any(|c| c.label == "tab"));
        assert!(sig_delim.completions.iter().any(|c| c.label == "pipe"));

        let sig_wq = inspect_command_at_cursor("/table write-quotes ", 20, &rt).unwrap();
        assert!(sig_wq.completions.iter().any(|c| c.label == "minimal"));
        assert!(sig_wq.completions.iter().any(|c| c.label == "always"));

        let slot_sheets = candidates_for_command_slot(
            "/table",
            1,
            ParamKind::TableSheet,
            &[Some("sheet".into()), None],
            &rt,
        );
        assert_eq!(slot_sheets, vec!["Summary", "RawData"]);

        let slot_hdr = candidates_for_command_slot(
            "/table",
            1,
            ParamKind::TableSheet,
            &[Some("header".into()), None],
            &rt,
        );
        assert_eq!(slot_hdr, vec!["on", "off"]);

        // 4. Display labels are clean human-friendly titles
        assert_eq!(command_display_label("/create-image"), "Create Image");
        assert_eq!(command_display_label("/search-web"), "Search Web");
        assert_eq!(command_display_label("/search-picture"), "Search Picture");
        assert_eq!(command_display_label("/go"), "Go To");
        assert_eq!(command_display_label("/radar"), "Prose Radar");

        // 5. Phase 1.4C: 4-backtick, tilde (`~~~`), and `jinrai_action` underscore drift all parse!
        let fenced_variants = "\
````jinrai-action
/deck gallery
````
~~~jinrai_action
/preflight
~~~";
        let acts = extract_validated_llm_actions(fenced_variants, &rt);
        assert_eq!(acts.len(), 2, "expected both 4-backtick and tilde underscore actions: {acts:?}");
        assert_eq!(acts[0].cmd, "/deck");
        assert_eq!(acts[1].cmd, "/preflight");
    }
}
