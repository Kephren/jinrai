use std::collections::HashSet;
use std::fmt::Write as _;

use crate::command_schema::{command_examples, command_schema_signature, find_command_schema};
use crate::prompt_engine::SLASH_COMMANDS;

/// Kind of entry stored in Jinrai's unified App Knowledge Index (`app_guide_fts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuideEntryKind {
    Playbook,
    Command,
    Control,
    Shortcut,
}

impl GuideEntryKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Playbook => "playbook",
            Self::Command => "command",
            Self::Control => "control",
            Self::Shortcut => "shortcut",
        }
    }

    pub fn from_str_tag(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "playbook" => Self::Playbook,
            "command" => Self::Command,
            "control" => Self::Control,
            _ => Self::Shortcut,
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            Self::Playbook => "Guide",
            Self::Command => "Command",
            Self::Control => "Control",
            Self::Shortcut => "Shortcut",
        }
    }
}

/// Single-source-of-truth metadata for a major UI control, mode toggle, or toolbar action.
/// Used both to power hover tooltips in `jinrai-app` and to populate SQLite `app_guide_fts`.
#[derive(Debug, Clone, Copy)]
pub struct ControlMeta {
    pub id: &'static str,
    pub display_name: &'static str,
    pub ui_location: &'static str,
    pub shortcut: &'static str,
    pub command: &'static str,
    pub tooltip: &'static str,
    pub aliases: &'static str,
    pub open_action: &'static str,
}

/// Single-source-of-truth registry of key UI controls across Jinrai's 3 toolbar tiers and modes.
pub const CONTROL_REGISTRY: &[ControlMeta] = &[
    ControlMeta {
        id: "toggle-sidebar",
        display_name: "Sessions Sidebar",
        ui_location: "Top Header (far left)",
        shortcut: "Ctrl+B",
        command: "",
        tooltip: "Toggle Sessions sidebar (Ctrl+B)",
        aliases: "sessions history list sidebar left panel",
        open_action: "sidebar",
    },
    ControlMeta {
        id: "global-online-switch",
        display_name: "Global Online Mode",
        ui_location: "Top Header (left)",
        shortcut: "",
        command: "",
        tooltip: "Unlock or lock external cloud LLM & ComfyUI endpoints (independent of session Search)",
        aliases: "privacy local offline cloud api remote online",
        open_action: "providers",
    },
    ControlMeta {
        id: "providers-btn",
        display_name: "Providers & ComfyUI Settings",
        ui_location: "Top Header (left)",
        shortcut: "Alt+A / Alt+G",
        command: "",
        tooltip: "Unified LLM Providers (Ollama, llama-server, LM Studio, vLLM, OpenAI, Anthropic, Gemini) & ComfyUI settings with per-provider Timeout, reorder, Default pin & Local/LAN discovery (Alt+A / Alt+G)",
        aliases: "ollama llama-server lmstudio vllm jan localai koboldcpp sglang mlx openai claude anthropic gemini api key oauth comfyui server reorder lan scan discover timeout timeouts unlimited slow isp",
        open_action: "providers",
    },
    ControlMeta {
        id: "skills-btn",
        display_name: "Skills Manager",
        ui_location: "Top Header (left)",
        shortcut: "Alt+K",
        command: "",
        tooltip: "Open Skills Manager (Alt+K)",
        aliases: "skills prompt instructions system extensions",
        open_action: "skills",
    },
    ControlMeta {
        id: "workspace-btn",
        display_name: "Planning Workspace",
        ui_location: "Top Header (left)",
        shortcut: "Alt+W",
        command: "",
        tooltip: "Open Planning Workspace settings & files (Alt+W)",
        aliases: "folder files directory attach workspace yolo approval diff",
        open_action: "workspace",
    },
    ControlMeta {
        id: "font-modal-btn",
        display_name: "Typography & Fonts",
        ui_location: "Top Header (right)",
        shortcut: "Ctrl+= / - / 0",
        command: "",
        tooltip: "Typography & Font settings (Ctrl+= / - / 0 zoom)",
        aliases: "font size scale ui mono document typography zoom",
        open_action: "font",
    },
    ControlMeta {
        id: "ws-doc-zen-btn",
        display_name: "Shosai (書斎) Mode",
        ui_location: "Top Header (between Theme & About)",
        shortcut: "Ctrl+Alt+Z / F11",
        command: "/shosai",
        tooltip: "Shosai (書斎) Writing Mode (Ctrl+Alt+Z / F11)",
        aliases: "shosai zen distraction free writing study manuscript fullscreen focus",
        open_action: "zen",
    },
    ControlMeta {
        id: "toggle-doc",
        display_name: "Document Panel",
        ui_location: "Top Header (between Theme & About)",
        shortcut: "Alt+D",
        command: "",
        tooltip: "Toggle Document panel (Alt+D) — open full-height or alongside Deck",
        aliases: "document viewer preview panel right column",
        open_action: "doc",
    },
    ControlMeta {
        id: "toggle-collage-btn",
        display_name: "Deck & Gallery Panel",
        ui_location: "Top Header (between Theme & About)",
        shortcut: "Alt+Shift+D",
        command: "/deck",
        tooltip: "Toggle Deck / Gallery panel (Alt+Shift+D) — open full-height or alongside Document for 2×2 Collage",
        aliases: "collage deck quadrant gallery compare matrix word-web spark split view",
        open_action: "collage",
    },
    ControlMeta {
        id: "toggle-find",
        display_name: "Find in Results",
        ui_location: "Results Header (right)",
        shortcut: "Ctrl+F",
        command: "",
        tooltip: "Find in Results (Ctrl+F • Global Search: Ctrl+Shift+F)",
        aliases: "find search regex transcript",
        open_action: "find",
    },
    ControlMeta {
        id: "compact-session-btn",
        display_name: "Compact Context",
        ui_location: "Results Header (right)",
        shortcut: "Ctrl+Shift+K",
        command: "/compact",
        tooltip: "Compact context now (Ctrl+Shift+K / /compact)",
        aliases: "compact summarize context window tokens memory",
        open_action: "compact",
    },
    ControlMeta {
        id: "doc-breadcrumb-pin-btn",
        display_name: "Pin to Context Tray",
        ui_location: "Document Breadcrumb Row",
        shortcut: "",
        command: "/pin",
        tooltip: "Pin focused file or node into the Context Pin Tray (/pin)",
        aliases: "pin unpin context tray multi-file attach include",
        open_action: "",
    },
    ControlMeta {
        id: "table-pluck-btn",
        display_name: "Yank Focused Slice",
        ui_location: "Document Action Bar (Hand)",
        shortcut: "Alt+Shift+E",
        command: "/yank",
        tooltip: "Yank focused snippet, row, column, cell, key, or section into Prompt — or double-click directly in Document (Alt+Shift+E • /yank)",
        aliases: "yank pluck pull extract snippet row column cell key value section double click hand",
        open_action: "",
    },
    ControlMeta {
        id: "ws-doc-edit-btn",
        display_name: "Edit Full Document / Table",
        ui_location: "Document Breadcrumb Row (FilePen)",
        shortcut: "Alt+E",
        command: "/edit-file",
        tooltip: "Edit full document or table in Prompt editor (Alt+E)",
        aliases: "yank edit full file table editor spreadsheet prompt",
        open_action: "",
    },
    ControlMeta {
        id: "table-filter-toggle-btn",
        display_name: "Table Filter",
        ui_location: "Document Header (tables)",
        shortcut: "",
        command: "/filter",
        tooltip: "Filter table rows non-destructively (/filter <query> • e.g. price > 20)",
        aliases: "filter search rows query csv excel sort table",
        open_action: "filter",
    },
    ControlMeta {
        id: "table-chart-toggle-btn",
        display_name: "Interactive Table Chart",
        ui_location: "Document Header (tables)",
        shortcut: "",
        command: "/chart",
        tooltip: "Toggle interactive table chart (/chart [bar|line|area|pie|scatter])",
        aliases: "chart graph plot visualize bar line area pie scatter svg png",
        open_action: "chart",
    },
    ControlMeta {
        id: "ws-doc-history-btn",
        display_name: "Time-Travel Backup History",
        ui_location: "Document Header (RotateCcw)",
        shortcut: "",
        command: "/history",
        tooltip: "Time-Travel Backup History (.jinrai-backups/ • /history • /history undo • or type 'roll back <file>')",
        aliases: "history backup snapshot rollback revert restore undo ai edit diff recover broken",
        open_action: "history",
    },
    ControlMeta {
        id: "ws-doc-export-btn",
        display_name: "Unified Export (DOCX / CSV / Excel / PDF / HTML)",
        ui_location: "Document Header (Download)",
        shortcut: "",
        command: "/export",
        tooltip: "Export document (DOCX / CSV / Excel / PDF / HTML — /export)",
        aliases: "export docx word pdf html csv xlsx excel download publish print",
        open_action: "",
    },
    ControlMeta {
        id: "lexicon-popover",
        display_name: "Offline Dictionary, Synonyms & Reverse Lookup",
        ui_location: "Prompt Cursor Popover",
        shortcut: "Alt+L / Vim K",
        command: "",
        tooltip: "Open offline Dictionary, Synonyms & Reverse Lookup for word under cursor or tip-of-the-tongue description (Alt+L / Vim K)",
        aliases: "dictionary thesaurus synonyms lexicon reverse lookup tip of tongue description word definitions register",
        open_action: "lexicon",
    },
    ControlMeta {
        id: "ai-drawer",
        display_name: "Floating Smart Command Popup",
        ui_location: "Floating Overlay above Prompt",
        shortcut: "Alt+I",
        command: "",
        tooltip: "Open target-aware Smart Companion / Command Popup (Alt+I — targets Selection, Prompt draft, or Active Document; /proofread, /grammar, /radar & rewrites open Approve/Reject diffs without cluttering chat)",
        aliases: "drawer scratchpad assistant command popup inline edit target proofread tighten reword prompt diff",
        open_action: "ai_drawer",
    },
    ControlMeta {
        id: "rail-vim-btn",
        display_name: "Prompt Vim Mode",
        ui_location: "Prompt Rail (top button)",
        shortcut: "Alt+Shift+V",
        command: "",
        tooltip: "Toggle Prompt Vim mode (Alt+Shift+V • Esc=Normal block, i=Insert bar, ?=Help)",
        aliases: "vim normal insert visual modal editing keybindings hjkl",
        open_action: "",
    },
    ControlMeta {
        id: "rail-spell-btn",
        display_name: "Live Hunspell Spellcheck",
        ui_location: "Prompt Rail (middle button)",
        shortcut: "Alt+Shift+S",
        command: "",
        tooltip: "Toggle live Hunspell spellcheck (Alt+Shift+S • right-click for fixes)",
        aliases: "spell spellcheck hunspell spelling typos dictionary red underline",
        open_action: "",
    },
    ControlMeta {
        id: "rail-grammar-btn",
        display_name: "Quiet Local Grammar Check",
        ui_location: "Prompt Rail (below SpellCheck) & Shosai Mode",
        shortcut: "Alt+Shift+G / Alt+Shift+M",
        command: "/grammar",
        tooltip: "Toggle quiet offline Grammar, Consistency, Confusables & Echo check (Alt+Shift+G • Alt+Shift+M cycles mode • /grammar • /proofread)",
        aliases: "grammar proofread harper consistency confusables homophones echo radar punctuation agreement clarity writing style check",
        open_action: "",
    },
    ControlMeta {
        id: "rail-autocorrect-btn",
        display_name: "Safe Auto-Correct",
        ui_location: "Prompt Rail (below Grammar) & Shosai Writing Ladder",
        shortcut: "",
        command: "/grammar",
        tooltip: "Toggle opt-in Safe Auto-Correct for unambiguous typos & 3x learned personal pairs (immediate Backspace reverts verbatim; /grammar autocorrect on|off)",
        aliases: "autocorrect typo fix backspace undo personal analytics voice fingerprint",
        open_action: "",
    },
    ControlMeta {
        id: "model-bar-mode-btn",
        display_name: "Top Bar Mode Switcher (LLM / Create / Edit / Pose / Upscale)",
        ui_location: "Model Bar (far left)",
        shortcut: "Alt+X",
        command: "",
        tooltip: "Cycle top configuration bar between LLM, ComfyUI Create, ComfyUI Image Edit, ComfyUI Image Pose, and ComfyUI Image Upscale controls (Alt+X)",
        aliases: "comfy bar swap mode switcher llm create edit pose upscale workflow steps cfg sampler scheduler resolution aspect ratio scale",
        open_action: "comfy_bar",
    },
    ControlMeta {
        id: "jinrai-vision-attach-bar",
        display_name: "Multimodal Vision Attachment Strip & Quick Actions",
        ui_location: "Strip above Prompt (when image(s) attached)",
        shortcut: "Ctrl+V",
        command: "/describe",
        tooltip: "Attach up to 4 images via Ctrl+V paste, drag & drop, Prompt rail, or Active Image 👁; run 1-click Describe (/describe), Critique (/critique), Reverse-Prompt (/reverse-prompt), Compare (/compare), or flip ✎ into ComfyUI Image Edit",
        aliases: "vision multimodal image attach paste screenshot describe critique reverse prompt reverse-prompt compare ab diff ocr flip edit",
        open_action: "",
    },
    ControlMeta {
        id: "rail-attach-image-btn",
        display_name: "Attach Image(s) for Vision Chat",
        ui_location: "Prompt Rail (bottom button)",
        shortcut: "Ctrl+V",
        command: "/describe",
        tooltip: "Pick up to 4 image files for Multimodal Vision chat, or paste screenshots with Ctrl+V / drag & drop onto Prompt",
        aliases: "attach image photo screenshot vision multimodal paste upload drop prompt rail",
        open_action: "",
    },
    ControlMeta {
        id: "jinrai-edit-image-bar",
        display_name: "Chained ComfyUI Image Edit Strip",
        ui_location: "Strip above Prompt (when editing an image)",
        shortcut: "",
        command: "/edit-image",
        tooltip: "Shows the active source image, Edit workflow, and MP resolution for chained ComfyUI Image Edit, plus 1-click 👁 flip back to Vision LLM chat",
        aliases: "edit image comfyui qwen-edit chained source flip vision resolution mp",
        open_action: "comfy_bar",
    },
    ControlMeta {
        id: "jinrai-pose-image-bar",
        display_name: "ComfyUI Image Pose Subject Strip",
        ui_location: "Strip above Prompt (when posing subject image(s))",
        shortcut: "",
        command: "/pose-image",
        tooltip: "Stages one or more subject reference images for ComfyUI Pose workflows with live `{SUBJECT}` status/insert chip, workflow/AR/MP pickers, and auto-prepend `{SUBJECT}` safety net",
        aliases: "pose subject character object image comfyui qwen-pose {SUBJECT} placeholder reference flip vision edit",
        open_action: "comfy_bar",
    },
    ControlMeta {
        id: "deck-import-btn",
        display_name: "Import External Images into Gallery",
        ui_location: "Deck Gallery Header & Empty State",
        shortcut: "",
        command: "/deck",
        tooltip: "Multi-file import external images into the session Gallery (or drag & drop files/folders straight onto Deck, Prompt, Document, or ComfyUI Providers)",
        aliases: "import images gallery drag drop external files folder deck photos",
        open_action: "collage",
    },
    ControlMeta {
        id: "jinrai-active-prompt-bar",
        display_name: "Active Directive",
        ui_location: "Row above Prompt (Diffusion ON)",
        shortcut: "",
        command: "/render",
        tooltip: "Tracks the active Studio image directive with automatic 3-back Chat context folding, Yank, Negative Prompt, and Clear (set from Prompt via Compass button)",
        aliases: "active directive active prompt image prompt folding sync yank comfyui studio diffusion context",
        open_action: "comfy_bar",
    },
    ControlMeta {
        id: "comfy-neg-btn",
        display_name: "Negative Prompt Popover",
        ui_location: "Studio Bar & Active Directive Row",
        shortcut: "Alt+Shift+N",
        command: "",
        tooltip: "Edit workflow baseline or per-session ComfyUI negative prompt (Alt+Shift+N)",
        aliases: "negative prompt comfyui studio workflow baseline override avoid artifacts",
        open_action: "negative_prompt",
    },
    ControlMeta {
        id: "results-expand-btn",
        display_name: "Expand / Restore Active Pane",
        ui_location: "Top-Right Corner of Results, Deck, Document, Prompt & Timeline",
        shortcut: "Alt+F",
        command: "",
        tooltip: "Expand the active pane to fill the workspace or restore split layout (Alt+F)",
        aliases: "maximize expand contract fullscreen pane resize layout focus",
        open_action: "",
    },
    ControlMeta {
        id: "toggle-timeline",
        display_name: "Foldable Timeline & Queue Strip",
        ui_location: "Top Header (beside Sessions) & Bottom Strip",
        shortcut: "Ctrl+Shift+B",
        command: "",
        tooltip: "Toggle foldable horizontal Timeline & ComfyUI Queue strip (Ctrl+Shift+B)",
        aliases: "timeline queue history milestones playhead render queue pause drop fork scrub",
        open_action: "timeline",
    },
    ControlMeta {
        id: "help-guides",
        display_name: "Workflow Guides & Setup Playbooks",
        ui_location: "Help Modal (F1 → Guides)",
        shortcut: "F1",
        command: "/guide",
        tooltip: "Browse interactive Workflow Guides, First-Time Setup, and step-by-step Playbooks (F1 → Guides • /guide)",
        aliases: "guide guides help handbook docs documentation manual walkthrough tutorials playbooks setup onboarding first time getting started quickstart meta app",
        open_action: "help:guides",
    },
    ControlMeta {
        id: "help-shortcuts",
        display_name: "Keyboard Shortcuts Reference",
        ui_location: "Help Modal (Ctrl+/ • F1 → Shortcuts)",
        shortcut: "Ctrl+/",
        command: "",
        tooltip: "Browse searchable Keyboard Shortcuts cheatsheet across every pane and mode (Ctrl+/ • F1)",
        aliases: "shortcuts keybindings hotkeys keys cheatsheet help reference meta",
        open_action: "help:shortcuts",
    },
    ControlMeta {
        id: "help-commands",
        display_name: "Slash Commands & Examples Reference",
        ui_location: "Help Modal (F1 → Commands) & Prompt `/` Popup (?)",
        shortcut: "F1",
        command: "",
        tooltip: "Browse every slash command by category with live search and 1-click Yank multiline examples (F1 → Commands • /commands • /help)",
        aliases: "slash commands reference help examples syntax parameters usage /commands /help popover cheatsheet meta",
        open_action: "help:commands",
    },
    ControlMeta {
        id: "help-vim",
        display_name: "Prompt Vim Reference Guide",
        ui_location: "Help Modal (F1 → Prompt Vim)",
        shortcut: "F1",
        command: "",
        tooltip: "Browse Prompt Vim Normal/Insert/Visual motions and Ex commands (F1 → Prompt Vim)",
        aliases: "vim reference guide cheatsheet motions normal insert visual ex commands help",
        open_action: "help:vim",
    },
    ControlMeta {
        id: "help-lexicon",
        display_name: "Lexicon, Dictionary & Reverse Lookup Guide",
        ui_location: "Help Modal (F1 → Lexicon)",
        shortcut: "F1",
        command: "",
        tooltip: "Learn offline Dictionary, Synonyms, Reverse Lookup, Word Web, and Spark Deck workflows (F1 → Lexicon)",
        aliases: "lexicon guide dictionary thesaurus synonyms reverse lookup word web spark deck help",
        open_action: "help:lexicon",
    },
    ControlMeta {
        id: "help-whats-new",
        display_name: "What's New Changelog",
        ui_location: "Help Modal (F1 → What's New) & About Modal",
        shortcut: "F1",
        command: "",
        tooltip: "Browse searchable release highlights, new features, and fixes (F1 → What's New)",
        aliases: "changelog release notes updates whats new version history fixes help meta",
        open_action: "help:whats_new",
    },
    ControlMeta {
        id: "about-jinrai",
        display_name: "About Jinr.ai",
        ui_location: "Top Header (far right logo)",
        shortcut: "",
        command: "",
        tooltip: "View Jinr.ai version, build info, license, and links to What's New & Workflow Guides",
        aliases: "about jinrai version license credits info build app meta help",
        open_action: "about",
    },
];

/// Looks up the single-source-of-truth tooltip string for a registered control ID.
pub fn control_tooltip(id: &str) -> &'static str {
    CONTROL_REGISTRY
        .iter()
        .find(|c| c.id == id)
        .map(|c| c.tooltip)
        .unwrap_or("")
}

/// High-level workflow journey used to organize `F1 → Guides` and `/guide` into cohesive tracks
/// instead of an undifferentiated feature catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuideJourney {
    All,
    Planning,
    Writing,
    Visual,
    Data,
    Core,
}

impl GuideJourney {
    pub const ALL: [Self; 6] = [
        Self::All,
        Self::Planning,
        Self::Writing,
        Self::Visual,
        Self::Data,
        Self::Core,
    ];

    pub fn id_slug(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Planning => "planning",
            Self::Writing => "writing",
            Self::Visual => "visual",
            Self::Data => "data",
            Self::Core => "core",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Planning => "Planning",
            Self::Writing => "Writing",
            Self::Visual => "Visual",
            Self::Data => "Data",
            Self::Core => "Core",
        }
    }

    pub fn tagline(self) -> &'static str {
        match self {
            Self::All => "Progressive guides organized by workflow — Beginner -> Intermediate -> Advanced.",
            Self::Planning => "Planning a project: instant workspaces, FTS5 search, pin tray, surgical 2D editing, and time-travel backups.",
            Self::Writing => "Writing & manuscripts: offline lexicon, quiet grammar, creative divergence, Shosai Mode, and editorial redlines.",
            Self::Visual => "Kōbō (ComfyUI): Active Directive, negative prompts, Inpaint/Outpaint/Cutout/Crop, Collage/Deck sweeps, and the Timeline render queue.",
            Self::Data => "Data & reporting: spreadsheet sorting/filtering, GPU charts, live formulas, Mermaid diagrams, and Word/PDF/HTML export.",
            Self::Core => "Core setup & speed: local-first privacy, cloud providers & preflight, model profiles, branching, and Vim keyboard flow.",
        }
    }
}

/// Usage maturity tier so users can progress naturally from first launch into advanced workflows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum GuideStage {
    Beginner,
    Intermediate,
    Advanced,
}

impl GuideStage {
    pub fn label(self) -> &'static str {
        match self {
            Self::Beginner => "Beginner",
            Self::Intermediate => "Intermediate",
            Self::Advanced => "Advanced",
        }
    }

    pub fn rank(self) -> u8 {
        match self {
            Self::Beginner => 0,
            Self::Intermediate => 1,
            Self::Advanced => 2,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PlaybookAction {
    pub label: &'static str,
    /// Either `"yank:<command>"` (loads into Prompt) or `"open:<target>"` (opens UI panel/modal).
    pub target: &'static str,
}

/// Curated "Connect-the-Dots" workflow guide linking UI locations, shortcuts, commands, maturity stage, and next steps.
#[derive(Debug, Clone, Copy)]
pub struct Playbook {
    pub id: &'static str,
    pub title: &'static str,
    pub journey: GuideJourney,
    pub stage: GuideStage,
    pub category: &'static str,
    pub goal: &'static str,
    pub steps: &'static [&'static str],
    pub next_step: &'static str,
    pub commands: &'static [&'static str],
    pub shortcuts: &'static [&'static str],
    pub aliases: &'static str,
    pub actions: &'static [PlaybookAction],
}

pub const PLAYBOOKS: &[Playbook] = &[
    // --- CORE SETUP & KEYBOARD ---
    Playbook {
        id: "playbook-first-run-setup",
        title: "First-Time Setup: From Fresh Install to First Chat, Doc & Render",
        journey: GuideJourney::Core,
        stage: GuideStage::Beginner,
        category: "Core · Quick Start",
        goal: "Get Jinr.ai running in under 2 minutes with a local or cloud LLM, optional ComfyUI image rendering, workspaces, and offline dictionary.",
        steps: &[
            "Local LLM (zero API keys): Start Ollama (`ollama pull qwen3:8b`), LM Studio, or llama-server, then press `F5` (or open Providers `Alt+A` → `Scan LAN` to find servers on your network).",
            "Cloud LLM (opt-in): Toggle Global `Online` ON at top-left (Jinr.ai blocks external hosts by default), open Providers (`Alt+A`), pick OpenAI / Anthropic / Google Gemini / OpenRouter from `+ Add Preset…`, click Get Key (or Sign in with Browser), Paste, set Timeout if desired, and click Test → Use in Session.",
            "Workspaces & Documents: Every session automatically creates `<Documents>/jinrai/<session>/`—use `/new-file notes.md`, `/scaffold business`, or `/scaffold novel`, or press `Alt+W` to attach an existing folder or open Workspace Trash (`.jinrai-trash/`).",
            "Optional Add-Ons: Open ComfyUI settings (`Alt+G`) and click `Import…` to load any ComfyUI workflow exported via File → Export (API); press `Alt+L` in Prompt to 1-click install the offline Dictionary & Reverse Lookup pack.",
        ],
        next_step: "Send your first prompt (`Ctrl+Enter`), type `/` for commands, or press `F1` anytime to explore Workflow Guides.",
        commands: &["/new-file", "/scaffold", "/guide"],
        shortcuts: &["Alt+A", "Alt+G", "Alt+W", "Alt+L", "Ctrl+Enter"],
        aliases: "first time setup install getting started quickstart onboarding welcome how to setup configure ollama cloud api key global online comfyui import workflow lexicon dictionary",
        actions: &[
            PlaybookAction { label: "Open Providers", target: "open:providers" },
            PlaybookAction { label: "Open ComfyUI", target: "open:comfy" },
            PlaybookAction { label: "Open Workspace", target: "open:workspace" },
        ],
    },
    Playbook {
        id: "playbook-privacy-providers",
        title: "Stay Local-First or Add Cloud Providers with 4-Step Preflight",
        journey: GuideJourney::Core,
        stage: GuideStage::Beginner,
        category: "Core · Setup",
        goal: "Discover & run local/LAN servers (Ollama, llama-server, LM Studio, vLLM, ComfyUI) with zero setup, configure per-provider Timeouts, reorder & pin your default, or unlock cloud providers safely.",
        steps: &[
            "Global Online (top-left) defaults to Local Only—loopback, LAN, and Tailscale work immediately while external hosts stay blocked.",
            "Open Providers (`Alt+A` for Chat/LLM or `Alt+G` for Studio / ComfyUI) to check localhost automatically, click `Scan LAN` (100% offline) to discover servers on your subnet, or pick any server from `+ Add Preset…` with accurate default ports and `localhost` / `LAN` host chips.",
            "Adjust each provider's Timeout dropdown (`Auto ✦`, presets, `Unlimited ∞`, or custom seconds) + `−`/`+` steppers to match your hardware or ISP, reorder with `↑`/`↓`, pin your Default with Star, and use Paste + Test for the 4-step preflight check (`Network -> Server -> Credentials -> Models`). Session Search (`Ctrl+Shift+W`) stays independent for `/search-web` and `/search-picture` (with inline cached Wikimedia thumbnails).",
        ],
        next_step: "Once connected, tune per-model Ctx/Temp/Rep or branch threads with [Fork].",
        commands: &["/search-web", "/search-picture"],
        shortcuts: &["Alt+A", "Alt+G", "Ctrl+Shift+W"],
        aliases: "start beginner setup privacy local offline online cloud api key oauth preflight timeout unlimited slow isp paste mismatch ollama llama-server lmstudio vllm jan koboldcpp sglang mlx lan scan discover reorder default openai claude gemini openrouter comfyui search",
        actions: &[
            PlaybookAction { label: "Open Providers", target: "open:providers" },
            PlaybookAction { label: "Open ComfyUI Settings", target: "open:comfy" },
        ],
    },
    Playbook {
        id: "playbook-context-models-branch",
        title: "Tune Per-Model Profiles, Auto-Thinking, Compact & Branch Sessions",
        journey: GuideJourney::Core,
        stage: GuideStage::Intermediate,
        category: "Core · Context",
        goal: "Keep local and cloud models fast, coherent, and loop-free with per-model profiles, model-aware Thinking detection, StreamGuard, compaction, and non-destructive branching.",
        steps: &[
            "Tune Ctx (`Alt+C`), Temp (`Alt+T`), and Rep (`Alt+R`) in the Model Bar—each model saves its own profile automatically; click any parameter icon to reset to Auto. Thinking auto-disables for non-thinking models and restores your saved per-session preference on thinking models.",
            "Watch the live `tk` context meter in Results and press `Ctrl+Shift+K` (`/compact`) to summarize older turns when context grows large.",
            "Click `[Fork]` on any assistant turn (or right-click a milestone in the Timeline) and confirm in the Fork modal to branch a clean copy from that exact point without losing your original thread.",
        ],
        next_step: "Move faster with Modal Vim, Ctrl+Space completions, and Alt+F pane expansion.",
        commands: &["/compact"],
        shortcuts: &["Alt+C", "Alt+T", "Alt+R", "Alt+P", "Ctrl+Shift+K"],
        aliases: "context tokens tk temperature repeat penalty profile thinking capability auto compact fork branch streamguard gemma",
        actions: &[
            PlaybookAction { label: "Yank /compact", target: "yank:/compact" },
        ],
    },
    Playbook {
        id: "playbook-vim-prompt-power",
        title: "Master Prompt Editing, Pane Expand & Keyboard Navigation",
        journey: GuideJourney::Core,
        stage: GuideStage::Advanced,
        category: "Core · Keyboard",
        goal: "Drive the entire workstation hands-on-keyboard with Modal Vim, reverse history, Fish ghost text, and instant full-area pane expansion.",
        steps: &[
            "Toggle Vim mode (`Alt+Shift+V`): `Esc` enters Normal (block cursor), `i` enters Insert, `:` runs Ex commands (`:w`, `:wq`, `:%s/a/b/g`) with `Tab`/`Shift+Tab` autocomplete across both Vim built-ins and all Jinr.ai slash commands (priming the docked `/cmd` header without clobbering your draft), and `F1` cycles Shortcuts -> Vim -> Lexicon -> Commands -> Guides -> What's New via `Tab`.",
            "Press `Ctrl+R` for reverse session history (slash entries enter command mode cleanly), `Ctrl+Up/Down` to step drafts, `Tab` to accept dimmed Fish predictions, `Ctrl+Space` for text/spelling/grammar/doc/image completions, and `Ctrl+L` to clear/restore.",
            "Press `Alt+F` (or click any pane's top-right expand icon) to expand Results, Deck, Document, Prompt, or Timeline to full window area and restore with zero drift.",
        ],
        next_step: "Explore specialized tracks above: Planning, Writing, Visual, or Data.",
        commands: &[],
        shortcuts: &["Alt+Shift+V", "Alt+F", "Ctrl+R", "Ctrl+Space", "Ctrl+L", "F1"],
        aliases: "power vim motions ex command history spellcheck hunspell autocomplete ghost predictive expand maximize pane shortcuts",
        actions: &[
            PlaybookAction { label: "Open Shortcuts (Ctrl+/)", target: "open:help:shortcuts" },
            PlaybookAction { label: "Open What's New", target: "open:help:whats_new" },
        ],
    },

    // --- PLANNING A PROJECT ---
    Playbook {
        id: "playbook-pin-tray-search",
        title: "Instant Session Workspaces, Global Search & Context Pin Tray",
        journey: GuideJourney::Planning,
        stage: GuideStage::Beginner,
        category: "Planning · Workspace",
        goal: "Organize project files with zero folder-setup friction, search everything in milliseconds, and pin exact slices into LLM context.",
        steps: &[
            "Every session auto-creates and attaches `<Documents>/jinrai/<session>/` (migrating cleanly on session rename), or attach any existing folder via `Alt+W`. Right-click inside any open Document (or Workspace modal file row) for Document actions and recoverable `Move to Trash` (`.jinrai-trash/`).",
            "Press `Ctrl+Shift+F` to search across **All**, **Guides**, **Workspace**, **Sessions**, and **Meta** scope filter tabs (press `Tab` / `Shift+Tab` to cycle tabs, or type `ws:`, `concept:`, `chat:`, `meta:`, `guide:`) with exact filename/title ranking boosts. Switch docs quickly with `Ctrl+P` or `Alt+[` / `Alt+]`.",
            "Click Pin on any search hit or Document header (or run `/pin file.md::section[intro]`) to add it to the Context Pin Tray, watching the live `tk` budget pill; run `/pin clear` when done.",
        ],
        next_step: "Next, navigate inside files with 2D Alt+Arrows and surgically yank just one slice.",
        commands: &["/new-file", "/save-file", "/pin"],
        shortcuts: &["Alt+W", "Ctrl+Shift+F", "Ctrl+P", "Alt+[ / ]"],
        aliases: "start project planning workspace folder auto documents search fts5 pin context tray multi-file attach reference",
        actions: &[
            PlaybookAction { label: "Open Workspace", target: "open:workspace" },
            PlaybookAction { label: "Yank /pin", target: "yank:/pin " },
        ],
    },
    Playbook {
        id: "playbook-typed-commands",
        title: "Cursor Command Popover (`/` & `Ctrl+K`), Docked Command Mode & Smart Actions",
        journey: GuideJourney::Core,
        stage: GuideStage::Intermediate,
        category: "Core · Command Mode",
        goal: "Prime any command cleanly in a docked `/cmd` header with typed parameter dropdowns while keeping Prompt pure plain text—no quoting or inline syntax clutter.",
        steps: &[
            "Press `/` (at whitespace boundaries) or `Ctrl+K` anywhere in Prompt (or run `:cmd` in Prompt Vim) to open the cursor-anchored Command Popover. Browse alphabetically with `↓`, type with automatic `Space → -` hyphen completion, and press `Enter` to prime the docked `/cmd` horizontal function header above Prompt.",
            "Pick parameters via razor-thin arrowless dropdowns (including 2-row `image:` items with thumbnails + filenames for `/edit-image`, `/pose-image`, `/upscale-image`), press `Enter` to jump to plain-text Prompt below, `Shift+Tab` to adjust parameters, `Ctrl+Enter` to run, or `Esc` to cancel.",
            "Clicking `[✎ Edit]`, `[◈ Re-render]` (inheriting your current top-row settings), `Ctrl+R` history commands, `F1 → Commands`, or `F1 → Guides` yanks all enter docked command mode automatically. `Ctrl+Space` stays dedicated exclusively to text, spelling, grammar, document, and image completions.",
            "Ask the assistant to plot, filter, jump, pin, or export—Rust-validated `jinrai-action` blocks auto-run read-only view commands (`/chart`, `/filter`, `/go`, `/pin`, `/deck`) and show a 1-click confirmation button for file-writing commands (`/export`, `/moodboard`).",
        ],
        next_step: "Combine typed `/go` & `/yank` commands with 2D Dataspace breadcrumbs.",
        commands: &["/go", "/yank", "/export", "/chart", "/filter", "/render"],
        shortcuts: &["/", "Ctrl+K", "Ctrl+Space", "Alt+I", "F1", "Tab"],
        aliases: "typed command schema signature help autocomplete badges parameter strip slash commands examples popover jinrai-action safe ai actions popover drawer",
        actions: &[
            PlaybookAction { label: "Open Slash Commands", target: "open:help:commands" },
            PlaybookAction { label: "Yank /export", target: "yank:/export " },
            PlaybookAction { label: "Yank /chart", target: "yank:/chart " },
        ],
    },
    Playbook {
        id: "playbook-surgical-yank",
        title: "2D Dataspace v2: Prose Depth, Range Slicing & Surgical Editing",
        journey: GuideJourney::Planning,
        stage: GuideStage::Intermediate,
        category: "Planning · Dataspace",
        goal: "Jump to an exact heading, paragraph, sentence, word, key, column, row, cell, or multi-item range and edit just that slice without blowing context.",
        steps: &[
            "Click per-level `file ▾ :: section ▾ . paragraph[1] ▾ . sentence[1] ▾ . word[1] ▾` (or `column[revenue] ▾`) breadcrumbs, press `Alt+/` to open the active crumb dropdown, step breadth with `Alt+Left/Right` and depth with `Alt+Up/Down`, or jump directly with `/go <file::path>`.",
            "Double-click any editable cell/row/column, JSON/YAML/TOML/XML field, or Markdown section in Document—or press `Alt+Shift+E` / `/yank` with single nodes or ranges (`paragraph[1..3]`, `word[1..4]`, `row[2..5]`, `column[1..3]`)—to pull only that slice into Prompt, or press `Alt+.` (`Alt+Shift+.`) to drop its full-word address at cursor.",
            "Press `Ctrl+Enter` (`:wq`) to validate and splice back—or click `Commit & Ask…` to pre-fill the canonical `file::path` address for AI follow-ups. AI edit snippets start collapsed in Results and expand on click alongside unified diffs (`Alt+Y` approve, `Alt+Shift+Y` approve all, `Alt+N` reject).",
        ],
        next_step: "Made a bold edit? Inspect and roll back any change with Time-Travel Backup History.",
        commands: &["/go", "/yank", "/edit-file", "/format"],
        shortcuts: &["Alt+← / →", "Alt+↑ / ↓", "Alt+/", "Alt+.", "Alt+Shift+E", "Alt+Y"],
        aliases: "surgical splice json xml yaml toml markdown section paragraph sentence word range slicing key value cell row column breadcrumb double click commit ask dataspace approval diff",
        actions: &[
            PlaybookAction { label: "Yank /go example", target: "yank:/go " },
            PlaybookAction { label: "Yank /yank example", target: "yank:/yank " },
        ],
    },
    Playbook {
        id: "playbook-time-travel-history",
        title: "Zero-LLM Rollback & Time-Travel Backup History",
        journey: GuideJourney::Planning,
        stage: GuideStage::Intermediate,
        category: "Planning · Safety",
        goal: "Compare `.jinrai-backups/` snapshots with colored diffs (including `.xlsx` workbooks), roll back naturally with 0 LLM tokens, and recover broken files in one click.",
        steps: &[
            "Every manual save, table edit, AI approval, and YOLO write automatically writes an integrity-verified snapshot in `.jinrai-backups/` (up to 30 per file).",
            "Type natural rollback commands like `roll back budget.xlsx`, `undo the last edit`, or `revert notes.md` to restore directly in Rust (0 LLM tokens)—or click History (`/history`) to inspect colored diffs before restoring.",
            "If a spreadsheet or JSON/YAML/TOML/XML file ever has a syntax/corruption error, use the 1-click `Restore Last Backup`, `Browse History…`, or `Smart Fix` buttons directly on the Document error banner—every restore saves a `Pre-Restore` snapshot first.",
        ],
        next_step: "Need to bring in external Word docs, PDFs, or slide decks? See the Read-Only Docs guide.",
        commands: &["/history"],
        shortcuts: &["Esc"],
        aliases: "undo rollback revert restore backup snapshot natural language zero llm broken corrupt xlsx recover version history diff",
        actions: &[
            PlaybookAction { label: "Open History", target: "open:history" },
            PlaybookAction { label: "Yank /history undo", target: "yank:/history undo" },
        ],
    },
    Playbook {
        id: "playbook-word-odt-docs",
        title: "Read, Query & Convert Word (.docx), ODT, PDF & Slide Decks",
        journey: GuideJourney::Planning,
        stage: GuideStage::Advanced,
        category: "Planning · Multi-Format",
        goal: "Inspect read-only office documents and decks offline with budgeted page/slide/section LLM context—and export polished deliverables.",
        steps: &[
            "Open any `.docx`, `.odt`, `.pdf`, `.html`, `.pptx`, or `.odp` file in Document (`Ctrl+P`)—pure-Rust parsers extract headings, tables, speaker notes, comments, and tracked changes cleanly offline.",
            "Step pages, slides, or sections with `Alt+Left/Right` or `/go page[2]` / `/go slide[3]` and drop references with `Alt+.` so the LLM sees only the cited pages/slides instead of dumping 100 pages into VRAM.",
            "Click Edit as .md copy on `.docx`/`.odt` files to turn a read-only brief into an editable Markdown draft, or run `/export docx` / `/export pdf business` when ready to share.",
        ],
        next_step: "Pair your project docs with Data charts or Export presets for client-ready handoffs.",
        commands: &["/go", "/export"],
        shortcuts: &["Ctrl+P", "Alt+← / →", "Alt+.", "Ctrl+Shift+R"],
        aliases: "power docx word odt pdf html pptx odp slides presentation comments tracked changes read-only convert",
        actions: &[
            PlaybookAction { label: "Open Workspace", target: "open:workspace" },
            PlaybookAction { label: "Yank /export docx", target: "yank:/export docx clean" },
        ],
    },

    Playbook {
        id: "playbook-semantic-search",
        title: "Offline CPU Search by Meaning (Workspace Concepts & Lexicon Tier 3)",
        journey: GuideJourney::Planning,
        stage: GuideStage::Intermediate,
        category: "Planning · Semantic Search",
        goal: "Find workspace notes by concept and tip-of-the-tongue words by feeling or metaphor—100% offline on local CPU with strictly 0 MB VRAM (never touches Ollama or external APIs).",
        steps: &[
            "Open Providers (`Alt+A` → **Semantic Search** tab) and toggle Offline Semantic Search ON.",
            "Choose your local CPU engine mode: **Fast (Model2Vec)** (`potion-retrieval-32M`, `< 1 s` full index, `< 1 ms` queries), **Hybrid Cascade** (Model2Vec instant recall + Candle CPU `bge-small-en-v1.5` deep reranking with self-warming cache), or **Precision (Candle CPU)**, and click **Download** once to save the offline model pack.",
            "Click **Index Workspace** or **Build Lexicon Index** whenever you're ready—both models maintain independent SQLite + RAM caches permanently on disk and never run automatically.",
            "In Global Search (`Ctrl+Shift+F`), type any concept (or `concept: pricing risk` / `meaning: misty dock`) for **Workspace (By Meaning)** hits; in Lexicon (`Alt+L`), type a feeling or description (*\"bittersweet ache of missing home\"*) for live FTS5 + **`Meaning`** matches—insert directly with `Enter`.",
        ],
        next_step: "Pin top concept matches into your Context Pin Tray to ground your next prompt.",
        commands: &["/pin"],
        shortcuts: &["Alt+A", "Ctrl+Shift+F", "Alt+L"],
        aliases: "semantic embeddings vector concept meaning search offline cpu model2vec potion candle bge workspace reverse lookup tip of tongue index zero vram",
        actions: &[
            PlaybookAction { label: "Open Semantic Search", target: "open:semantic" },
            PlaybookAction { label: "Open Global Search", target: "open:global_search" },
            PlaybookAction { label: "Open Lexicon", target: "open:lexicon" },
        ],
    },

    // --- WRITING & MANUSCRIPTS ---
    Playbook {
        id: "playbook-lexicon-lookup",
        title: "Offline Dictionary, Reverse Lookup & Register Lenses",
        journey: GuideJourney::Writing,
        stage: GuideStage::Beginner,
        category: "Writing · Lexicon",
        goal: "Look up definitions, tip-of-the-tongue reverse descriptions (FTS5 + opt-in Meaning Tier 3 + Smart Lookup), and register-tuned synonyms in milliseconds offline.",
        steps: &[
            "Place your cursor on any word in Prompt (or blank space for scratch lookup) and press `Alt+L` (or `K` in Vim Normal mode) to open the resizable Lexicon popover.",
            "Type a description like `the sound a frog makes` (or enable Semantic Search in `Alt+A` for abstract feelings like `bittersweet ache of missing home`) for instant FTS5 + **`Meaning`** matches—drill in via `Define ->`, insert with `Enter`, or press `Alt+Enter` for `Smart Lookup` (`Smart ✓`).",
            "Press `Ctrl+E` to expand full definitions, `Alt+R` to cycle Register (`Prose`, `Ideation`, `Literary`, `Technical`), `->` to synonym-hop, or click `Word-Web` to open the 2D constellation in Deck.",
        ],
        next_step: "Keep prose clean without distraction using Triage Mode (`F8`), `/preflight`, & `/proofread`.",
        commands: &["/deck"],
        shortcuts: &["Alt+L", "Alt+R", "Ctrl+E", "Alt+←"],
        aliases: "start dictionary thesaurus synonym reverse lookup tip of tongue meaning semantic definition register prose literary lexicon",
        actions: &[
            PlaybookAction { label: "Open Lexicon", target: "open:lexicon" },
            PlaybookAction { label: "Open Word-Web", target: "open:deck:web" },
        ],
    },
    Playbook {
        id: "playbook-grammar-proofread",
        title: "Triage Walk Bar (F8), Pre-Flight Checklist & Editorial Craft",
        journey: GuideJourney::Writing,
        stage: GuideStage::Intermediate,
        category: "Writing · Proofing",
        goal: "Catch typos, project-name slips, style-guide rules, undefined acronyms, wordy phrasing, echoes, and broken Markdown locally—then triage hands-free or run voice-preserving AI proofreading.",
        steps: &[
            "Toggle quiet live Grammar (`Alt+Shift+G`, cycle `Light`/`Standard`/`Strict` with `Alt+Shift+M`), Spellcheck (`Alt+Shift+S`), and Safe Auto-Correct on the Prompt rail; hover over any red spelling or amber/blue grammar underline for a persistent interactive card with vertically stacked high-contrast suggestion rows, `+ Project Dict`, `+ Global Dict`, `Ignore`, `Lexicon`, and `Mute Rule`. Project names from `characters.md`/`glossary.md`/headings are auto-harvested and code/YAML/JSON/XML/formulas are skipped automatically.",
            "Press `F8` to open focused **Triage Mode** (`1-3` fix, `d` Project Dict `.jinrai/dictionary.txt`, `D` Global Dict, `i` Session Ignore, `r` Mute rule, `l` Lexicon, `a` Smart Rewrite, `n`/`p` step, `e`/`Esc` back to typing)—Project Dict & Session Ignore are also in right-click menus and `Ctrl+Space`.",
            "Run `/preflight` (or click the ShieldCheck button) for an instant 0-tk **Pre-Flight Proofread Checklist** (`typos • grammar • acronyms • clarity • echoes • style-guide • structure`) with clickable line jumps.",
            "Press `Alt+I` to run `/proofread`, `/grammar`, `/radar`, or a rewrite against your Selection, Prompt, or Active Document—reviewed with per-change cherry-picking (`✓`/`×`, `All`/`None`, `Apply (N/M)`, live preview) in Normal Mode's Document panel or inline Editorial Redlines in Shosai Mode (`Alt+Y`/`Alt+N`).",
        ],
        next_step: "Stuck on a scene or angle? Break out with /diverge, Spark, and Moodboard.",
        commands: &["/grammar", "/proofread", "/preflight", "/radar"],
        shortcuts: &["F8", "Alt+I", "Alt+Y", "Alt+N", "Alt+Shift+G", "Alt+Shift+M", "Ctrl+Space"],
        aliases: "grammar proofread preflight triage walk bar harper spellcheck project dictionary scoped style-guide pov acronym clarity consistency confusables homophone echo radar voice fingerprint autocorrect writing zen editor quiet style prompt diff approve reject",
        actions: &[
            PlaybookAction { label: "Yank /preflight", target: "yank:/preflight" },
            PlaybookAction { label: "Open Smart Popup", target: "open:ai_drawer" },
            PlaybookAction { label: "Yank /grammar", target: "yank:/grammar" },
            PlaybookAction { label: "Yank /proofread", target: "yank:/proofread " },
        ],
    },
    Playbook {
        id: "playbook-creative-ideation",
        title: "Break Writer's Block with Diverge, Sparks, Word-Web & Moodboard",
        journey: GuideJourney::Writing,
        stage: GuideStage::Intermediate,
        category: "Writing · Ideation",
        goal: "Generate contrasting creative angles, roll offline constraint cards, walk associative word webs, and collect winners in `moodboard.md`.",
        steps: &[
            "Run `/diverge --story <idea>` (or `--visual` / `--product`) for 4 contrasting angles with 1-click `[Yank]`, `[Branch]`, and `[+ Board]` actions.",
            "Open Deck -> Spark (`/deck spark`) for the 2x2 offline Constraint/Visual/Story/Palette board (press `1`-`4` to pin favorites and `r` to reroll), or Deck -> Word-Web (`/deck web <word>`).",
            "Run `/storyboard <concept>` for a 3-frame storyboard and collect winners into `moodboard.md` via `[+ Board]` or `/moodboard open`.",
        ],
        next_step: "Ready to draft chapters? Move into Shosai Mode with a Manuscript scaffold.",
        commands: &["/diverge", "/spark", "/storyboard", "/moodboard", "/deck"],
        shortcuts: &["Alt+Shift+D", "Alt+Shift+[ / ]"],
        aliases: "brainstorm ideation creative inspire spark constraint word-web constellation moodboard storyboard",
        actions: &[
            PlaybookAction { label: "Open Deck Spark", target: "open:deck:spark" },
            PlaybookAction { label: "Open Deck Word-Web", target: "open:deck:web" },
            PlaybookAction { label: "Yank /diverge", target: "yank:/diverge " },
        ],
    },
    Playbook {
        id: "playbook-manuscript-zen",
        title: "Write Long-Form Books in Shosai (書斎) Mode with Smart Companion & Redline",
        journey: GuideJourney::Writing,
        stage: GuideStage::Advanced,
        category: "Writing · Manuscript",
        goal: "Scaffold a structured book or story with KV-cache Context Pack and write distraction-free alongside a Reference Pane and in-place editorial redlines.",
        steps: &[
            "Run `/scaffold novel` or `/scaffold story` (auto-creates a session workspace if needed) to set up `bible/`, `outline/`, and `chapters/` with automatic KV-cache Context Pack.",
            "Press `Ctrl+Alt+Z` (`F11` / Shosai leaf icon) to enter Shosai Mode; toggle a live Preview or side-by-side Reference doc with `Alt+D` / `Alt+Shift+P` and save in place with `Ctrl+S`.",
            "Press `Alt+I` to open the docked Smart Companion (with live `Selection / Draft / File` target awareness) for zero-token `/radar` prose checks, `/continuity <name>`, `/summarize`, or `/proofread` & rewrite passes reviewed as cherry-pickable word-level redlines (`Alt+Y` / `Alt+Shift+Y`) across both workspace files and Shosai scratchpads.",
        ],
        next_step: "Compile your finished manuscript to submission PDF or Word via `/export pdf manuscript`.",
        commands: &["/scaffold", "/shosai", "/radar", "/continuity", "/summarize"],
        shortcuts: &["Ctrl+Alt+Z", "Alt+I", "Alt+D", "Alt+Shift+P", "Ctrl+S", "Alt+Y"],
        aliases: "power novel book story manuscript writing shosai zen focus study companion reference redline prose radar continuity summarize chapter",
        actions: &[
            PlaybookAction { label: "Toggle Shosai Mode", target: "open:zen" },
            PlaybookAction { label: "Open Smart Popup", target: "open:ai_drawer" },
            PlaybookAction { label: "Yank /radar", target: "yank:/radar" },
        ],
    },

    // --- VISUAL STUDIO & COMFYUI ---
    Playbook {
        id: "playbook-comfy-active-prompt",
        title: "Active Directive, Negative Prompts & Top Bar Swap",
        journey: GuideJourney::Visual,
        stage: GuideStage::Beginner,
        category: "Visual · Prompting",
        goal: "Iterate smoothly between Chat prompt drafting and direct manual edits without the model undoing your tweaks or flooding context.",
        steps: &[
            "Enable Diffusion (`Ctrl+Shift+G`) and press `Alt+X` (or click the far-left top bar button) to cycle **Chat → Create → Edit → Pose → Upscale** controls (Server, Workflow, AR, MP, Batch, Steps, CFG, Sampler, Scheduler, Negative).",
            "Use `/draft-image-prompt` to iterate on Create wording without rendering, `/render-image-prompt` to craft & render once, `/draft-image-edit` to let your Vision LLM rewrite a targeted Edit prompt for review, or `/render-image-edit` to rewrite & run Edit in one step. Your current Create prompt stays synced in the **Active Directive** row above Prompt (older prompt cards auto-fold after 3 turns).",
            "Yank the Active Directive to hand-edit, hold `Alt` to preview direct routing and press `Alt+Enter` to render (or click the Prompt bar `Compass` button to set your Prompt as Active Directive without rendering), and press `Alt+Shift+N` to set workflow/session Negative Prompts.",
        ],
        next_step: "Switch to Collage layout (`Alt+Shift+D`) to run Matrix sweeps and A/B Compare.",
        commands: &[
            "/draft-image-prompt",
            "/render-image-prompt",
            "/draft-image-edit",
            "/render-image-edit",
            "/render",
            "/create-image",
        ],
        shortcuts: &["Ctrl+Shift+G", "Alt+X", "Alt+Enter", "Alt+Shift+N"],
        aliases: "start comfyui image diffusion active prompt folding negative prompt bar swap alt enter render caption",
        actions: &[
            PlaybookAction { label: "Swap to Comfy Bar", target: "open:comfy_bar" },
            PlaybookAction { label: "Edit Negative Prompt", target: "open:negative_prompt" },
            PlaybookAction { label: "Open ComfyUI Settings", target: "open:comfy" },
        ],
    },
    Playbook {
        id: "playbook-vision-multimodal",
        title: "Multimodal Vision Chat: Paste, Describe, Critique & Reverse-Prompt",
        journey: GuideJourney::Visual,
        stage: GuideStage::Intermediate,
        category: "Visual · Multimodal Vision",
        goal: "Attach screenshots or renders into Vision-capable LLMs (Ollama, OpenAI, Anthropic, Gemini) to describe, critique, OCR, or reverse-engineer ready-to-render ComfyUI prompts.",
        steps: &[
            "Attach up to 4 images via `Ctrl+V` paste in Prompt, drag & drop onto Prompt (in Chat mode), the Prompt rail Image button, the `👁` button on Active Image / Lightbox, or right-click → **Vision → Attach to Prompt**. The Vision row shows a live capability badge (`👁 Vision` vs `No Vision` warning without swapping your model).",
            "Type any question, or trigger 1-click quick actions / slash commands: `/describe [focus]` for detailed visual analysis or OCR, `/critique [focus]` for flaw detection & concrete edit advice, `/compare [focus]` to compare Deck A/B (or 2+ staged images) with Vision, or `/reverse-prompt [qwen|moss|flux|sdxl|general]` to craft a ```` ```prompt ```` card that auto-syncs straight into your Active Directive.",
            "Click the `✎` flip button on the Vision strip to move a single image straight into ComfyUI Image Edit (or `👁` on the Edit strip to flip back), or click `👁` in Deck Compare to compare A & B in one click. Images auto-downscale to `1536px` max edge and stay visually in context for the last 2 vision turns, with up to `256k` context support.",
        ],
        next_step: "Flip a critiqued image into ComfyUI Image Edit (`✎`) or hit `Alt+Enter` on a reverse-engineered prompt.",
        commands: &["/describe", "/critique", "/reverse-prompt", "/compare", "/edit-image"],
        shortcuts: &["Ctrl+V", "Alt+Enter", "Alt+X"],
        aliases: "vision multimodal image chat paste screenshot describe critique reverse prompt reverse-prompt compare ab diff ocr active image eye flip edit qwen3.5 256k context",
        actions: &[
            PlaybookAction { label: "Yank /describe", target: "yank:/describe" },
            PlaybookAction { label: "Yank /critique", target: "yank:/critique" },
            PlaybookAction { label: "Yank /compare", target: "yank:/compare" },
            PlaybookAction { label: "Yank /reverse-prompt", target: "yank:/reverse-prompt qwen" },
        ],
    },
    Playbook {
        id: "playbook-comfy-edit-upscale",
        title: "ComfyUI Image Edit, Pose ({SUBJECT}), Upscale & Prompt Linter",
        journey: GuideJourney::Visual,
        stage: GuideStage::Intermediate,
        category: "Visual · Edit, Pose & Upscale",
        goal: "Run chained ComfyUI Image Edits, `{SUBJECT}`-interpolated Image Poses, and Upscales from Active Image or Gallery, import image batches, and lint prompts before rendering.",
        steps: &[
            "Press `Alt+X` (or click the far-left top bar mode button) to cycle **Chat → Create → Edit → Pose → Inpaint → Cutout → Upscale** controls, and configure per-role workflows under Providers (`Alt+G` → **Kōbō (ComfyUI)**: Create / Edit / Pose / Inpaint / Cutout / Upscale).",
            "Import external images via Deck's **Import** button or drag & drop files/folders onto Deck or Prompt (dropping images onto Prompt while top bar is on **Edit** or **Pose** arms that workflow directly). Right-click any image for categorized **Kōbō** (`Re-render`, `Edit Image`, `Pose Subject`, `Inpaint`, `Outpaint`, `Cutout`, `Crop`, `Upscale`) and **Vision** actions.",
            "Use `/edit-image` (1–4 reference images), `/pose-image`, `/inpaint-image`, `/outpaint-image`, `/cutout-image`, `/crop-image`, `/upscale-image`, `/draft-image-edit`, and `/render-image-edit` via `/` or `Ctrl+K` command mode—or open any image in full-window **Kōbō (工房)** mode (`Ctrl+Alt+K`) with Mask Paint/Erase, Generative Object Removal, 8-Anchor Outpaint, BiRefNet Region Cutout, Local Crop, and branching Milestone Timeline.",
        ],
        next_step: "Pair Pose and Image Edit with `/critique` or `/compare` Vision reviews to iterate rapidly.",
        commands: &["/edit-image", "/pose-image", "/upscale-image", "/create-image", "/render"],
        shortcuts: &["Alt+X", "Alt+G", "Ctrl+Shift+G"],
        aliases: "edit image pose subject {SUBJECT} qwen-pose upscale seedvr2 hybrid qwen-edit active image import gallery drag drop linter comfyui studio",
        actions: &[
            PlaybookAction { label: "Open ComfyUI Settings", target: "open:comfy" },
            PlaybookAction { label: "Yank /pose-image", target: "yank:/pose-image\n{SUBJECT}, " },
            PlaybookAction { label: "Yank /edit-image", target: "yank:/edit-image\n" },
            PlaybookAction { label: "Yank /upscale-image", target: "yank:/upscale-image" },
        ],
    },
    Playbook {
        id: "playbook-comfy-matrix-compare",
        title: "Batch-Sweep Variations in Deck Matrix, Compare & Lightbox",
        journey: GuideJourney::Visual,
        stage: GuideStage::Intermediate,
        category: "Visual · Deck & Collage",
        goal: "Run multi-seed, multi-workflow, or multi-aspect sweeps in Collage layout, A/B compare parameter diffs, and inspect full-res with zoom/pan.",
        steps: &[
            "Press `Alt+Shift+D` to enter Collage layout (Deck beside Results & Document) and cycle Deck views with `Alt+Shift+[` / `Alt+Shift+]` (Gallery, Inspect, Compare, Matrix, Word-Web, Spark).",
            "In Matrix (or via `/deck matrix seeds 4`), edit or Yank your prompt and queue a sweep across seeds, workflows, or aspect ratios.",
            "Double-click any render in Results, Gallery, or Inspect to open the zoom/pan Lightbox (`+`/`-`/`0` Fit, `Esc` closes), expand Deck (`Alt+F`) or maximize the window for fluid full-resolution Inspect & A/B Compare scaling, or right-click any image for unified actions (Inspect, Compare A/B, Copy Image, Yank Prompt, Set Active, Queue Re-render).",
        ],
        next_step: "Keep rendering while you work using the non-blocking FIFO Queue & Foldable Timeline.",
        commands: &["/deck", "/render"],
        shortcuts: &["Alt+Shift+D", "Alt+Shift+[ / ]", "Alt+G"],
        aliases: "collage deck matrix seeds workflows aspect compare ab gallery inspect lightbox zoom pan copy image",
        actions: &[
            PlaybookAction { label: "Open Collage", target: "open:collage" },
            PlaybookAction { label: "Open Deck Matrix", target: "open:deck:matrix" },
            PlaybookAction { label: "Yank /deck matrix seeds 4", target: "yank:/deck matrix seeds 4" },
        ],
    },
    Playbook {
        id: "playbook-timeline-render-queue",
        title: "Queue Renders & Scrub History in the Foldable Timeline Strip",
        journey: GuideJourney::Visual,
        stage: GuideStage::Advanced,
        category: "Visual · Queue & Timeline",
        goal: "Stack multiple ComfyUI jobs without blocking chat, manage individual queued items, and scrub every prompt, render, and file backup on a horizontal timeline.",
        steps: &[
            "While ComfyUI is rendering, keep typing or queueing more jobs via `Alt+Enter` (Queue Comfy), image context menus, or Matrix—waiting items stream into the background FIFO queue.",
            "Press `Ctrl+Shift+B` (or click the bottom-panel icon / `+N queued` status pill) to unfold the horizontal Timeline strip: filter by All | Renders | Prompts | Files | Queue, bump (`Up`) or drop (`x`) individual jobs, Pause/Resume, or Skip Current.",
            "Click any past milestone to jump straight to that turn, render (Deck Inspect), or backup diff without clobbering your Prompt draft; right-click any card to Restore Settings, Re-render (Keep Original), or Fork Session from Here.",
        ],
        next_step: "Use `Alt+F` on Timeline or Deck anytime you want full-window visual review.",
        commands: &["/render", "/deck"],
        shortcuts: &["Ctrl+Shift+B", "Alt+F", "Alt+Enter"],
        aliases: "power timeline queue filmstrip milestones playhead pause resume skip drop bump fork scrub history",
        actions: &[
            PlaybookAction { label: "Toggle Timeline Strip", target: "open:timeline" },
            PlaybookAction { label: "Open Collage", target: "open:collage" },
        ],
    },

    // --- DATA & REPORTING ---
    Playbook {
        id: "playbook-table-filter-chart",
        title: "Sort, Filter & Plot Interactive Charts from CSV or Excel",
        journey: GuideJourney::Data,
        stage: GuideStage::Beginner,
        category: "Data · Exploration",
        goal: "Explore spreadsheets non-destructively with numeric sorting, live query filters, summary stats, and interactive GPU charts.",
        steps: &[
            "Open any `.csv`, `.tsv`, or `.xlsx` file in Document (`Ctrl+P`). Click any column header to cycle numeric-aware sort (`Asc -> Desc -> Reset`).",
            "Click Filter in the Document header (or run `/filter price > 20 region=west`) to narrow rows—live `sum/avg/min/max` stats update automatically while original row numbers stay intact.",
            "Click Chart (or run `/chart bar Product Revenue`) for the interactive GPU chart panel (`Bar`, `Line`, `Area`, `Pie`, `Scatter`) with hover tooltips, SVG save, and `+ Board` pinning.",
        ],
        next_step: "Need to edit cells or formulas? Press `Alt+E` to open the Prompt Table Grid.",
        commands: &["/filter", "/chart", "/table"],
        shortcuts: &["Ctrl+P", "Alt+E"],
        aliases: "start spreadsheet csv xlsx excel plot graph bar line area pie scatter visualize sort filter stats",
        actions: &[
            PlaybookAction { label: "Open Chart Panel", target: "open:chart" },
            PlaybookAction { label: "Yank /chart bar", target: "yank:/chart bar" },
            PlaybookAction { label: "Yank /filter example", target: "yank:/filter " },
        ],
    },
    Playbook {
        id: "playbook-table-editor-formulas",
        title: "Edit Spreadsheets in Prompt with Live Formulas & Paste",
        journey: GuideJourney::Data,
        stage: GuideStage::Intermediate,
        category: "Data · Formulas",
        goal: "Edit `.csv`/`.xlsx` grids directly from the keyboard with cross-sheet Excel formulas, multi-step undo, and universal delimited paste.",
        steps: &[
            "Open a table in Document and press `Alt+E` (or click Edit Full Table) to open the interactive Prompt Table Editor synced with the live preview.",
            "Navigate with Arrows/`Tab`, paste Excel/Calc/CSV/Markdown tables via `Ctrl+V`, undo with `Ctrl+Z`, and write formulas like `=Summary!B2`, `=SUMIF(...)`, `=IF(...)`, or `=IFERROR(...)`.",
            "Press `Alt+I` anytime while editing to ask AI about your live unsaved grid, or press `Ctrl+Enter` (`Ctrl+S` in place) to recalculate all sheets and save with a `.jinrai-backups/` snapshot.",
        ],
        next_step: "Pair data tables with inline Mermaid diagrams or compile a full Business Plan export.",
        commands: &["/edit-file", "/table"],
        shortcuts: &["Alt+E", "Alt+I", "Ctrl+V", "Ctrl+Z", "Ctrl+Enter"],
        aliases: "table editor grid paste tsv csv xlsx formula sumif countif averageif iferror cross-sheet",
        actions: &[
            PlaybookAction { label: "Yank /edit-file", target: "yank:/edit-file " },
        ],
    },
    Playbook {
        id: "playbook-mermaid-diagrams",
        title: "Render Inline Mermaid Diagrams & Declarative Charts",
        journey: GuideJourney::Data,
        stage: GuideStage::Intermediate,
        category: "Data · Diagrams",
        goal: "Turn fenced `mermaid` and `chart` blocks in chat replies or Markdown docs into crisp theme-matched vector diagrams.",
        steps: &[
            "Include (or ask the LLM for) a fenced ```` ```mermaid ```` block using `flowchart`, `sequenceDiagram`, `stateDiagram-v2`, `pie`, or `mindmap`—or a ```` ```chart ```` block.",
            "With Rich (`Ctrl+Shift+R`) ON, Jinrai renders them inline in both Results and Document using your active theme palette (toggle `Ctrl+Shift+R` OFF anytime to inspect raw source).",
            "Export with `/export html` (vector `<svg>`) or `/export pdf` (crisp 2x DPI raster) with zero external browser dependencies.",
        ],
        next_step: "Bundle tables, prose, and diagrams into a finished DOCX, PDF, or HTML deliverable.",
        commands: &["/export"],
        shortcuts: &["Ctrl+Shift+R"],
        aliases: "mermaid flowchart sequence state mindmap pie diagram svg chart markdown rich raw",
        actions: &[
            PlaybookAction { label: "Yank flowchart prompt", target: "yank:Create a Mermaid flowchart TD showing " },
        ],
    },
    Playbook {
        id: "playbook-export-publishing",
        title: "Publish Word (DOCX), Print-Ready PDF, HTML, Excel & CSV",
        journey: GuideJourney::Data,
        stage: GuideStage::Advanced,
        category: "Data · Publishing",
        goal: "Turn Markdown, spreadsheets, slide decks, or whole projects—including embedded Mermaid diagrams & charts—into polished deliverables offline.",
        steps: &[
            "Click the Export dropdown in the Document header for 1-click `.docx`, `.xlsx`, `.csv`, `PDF`, or `HTML` exports—generated outputs open straight in Document for instant review.",
            "Or run `/export docx business`, `/export pdf business` (cover page + TOC), `/export pdf manuscript` (submission serif), `/export html`, or `/export pdf all` to compile an entire project.",
            "Embedded ```` ```mermaid ```` and ```` ```chart ```` blocks render automatically as vector `<svg>` in HTML and crisp 2x DPI rasters in PDF.",
        ],
        next_step: "Use `/scaffold business` to combine assumptions, tables, charts, and 1-click exports.",
        commands: &["/export", "/scaffold"],
        shortcuts: &["Ctrl+Shift+R"],
        aliases: "power export publish print docx word odt pdf html excel xlsx csv report business plan manuscript diagram svg",
        actions: &[
            PlaybookAction { label: "Yank /export docx", target: "yank:/export docx clean" },
            PlaybookAction { label: "Yank /export pdf", target: "yank:/export pdf business" },
            PlaybookAction { label: "Yank /export html", target: "yank:/export html" },
        ],
    },
];

/// Flattened record persisted into SQLite `app_guide_entries` + `app_guide_fts`.
#[derive(Debug, Clone)]
pub struct GuideIndexEntry {
    pub id: String,
    pub kind: GuideEntryKind,
    pub title: String,
    pub ui_location: String,
    pub shortcut: String,
    pub command: String,
    pub summary: String,
    pub body: String,
    pub aliases: String,
    pub open_action: String,
}

/// Ranked FTS5 search hit returned from `JinraiStore::search_app_guide`.
#[derive(Debug, Clone)]
pub struct GuideSearchHit {
    pub id: String,
    pub kind: GuideEntryKind,
    pub title: String,
    pub ui_location: String,
    pub shortcut: String,
    pub command: String,
    pub summary: String,
    pub body: String,
    pub open_action: String,
    pub score: f64,
}

/// Shortcut row harvested from `jinrai-app::keybindings` (`SHORTCUTS_COLS`, `VIM_COLS`, `LEXICON_COLS`).
#[derive(Debug, Clone)]
pub struct HarvestedShortcut {
    pub section: String,
    pub combo: String,
    pub description: String,
}

/// Live UI & session state snapshot (~50–70 tk) injected into `/guide` so answers match what is on screen.
#[derive(Debug, Clone, Default)]
pub struct LiveAppStateSnapshot {
    pub layout_mode: String,
    pub active_doc: Option<String>,
    pub active_doc_kind: Option<String>,
    pub workspace_attached: bool,
    pub pin_count: usize,
    pub rich_view: bool,
    pub brief_mode: bool,
    pub diffusion_enabled: bool,
    pub search_enabled: bool,
    pub global_online: bool,
    pub vim_enabled: bool,
    pub deck_view: String,
    pub active_provider: String,
    pub active_model: String,
}

impl LiveAppStateSnapshot {
    pub fn format_compact(&self) -> String {
        let doc_str = match (&self.active_doc, &self.active_doc_kind) {
            (Some(d), Some(k)) => format!("{d} ({k})"),
            (Some(d), None) => d.clone(),
            _ => "none".to_string(),
        };
        format!(
            "Layout: {} (Deck: {}) | Workspace: {} | Active doc: {} | Pins: {} | Rich: {} | Diffusion: {} | Search: {} | Global Online: {} | Vim: {} | Model: {} ({})",
            self.layout_mode,
            self.deck_view,
            if self.workspace_attached { "attached" } else { "none" },
            doc_str,
            self.pin_count,
            if self.rich_view { "ON" } else { "OFF" },
            if self.diffusion_enabled { "ON" } else { "OFF" },
            if self.search_enabled { "ON" } else { "OFF" },
            if self.global_online { "ON" } else { "OFF" },
            if self.vim_enabled { "ON" } else { "OFF" },
            self.active_model,
            self.active_provider,
        )
    }
}

/// Builds the complete, deterministic catalog of App Knowledge entries from live registries
/// (`SLASH_COMMANDS`, `CONTROL_REGISTRY`, `PLAYBOOKS`, plus live shortcuts harvested from `jinrai-app`)
/// together with a fast 64-bit content fingerprint for zero-cost SQLite sync skipping.
pub fn build_app_guide_catalog(shortcuts: &[HarvestedShortcut]) -> (String, Vec<GuideIndexEntry>) {
    let mut entries = Vec::with_capacity(
        PLAYBOOKS.len() + CONTROL_REGISTRY.len() + SLASH_COMMANDS.len() + shortcuts.len(),
    );

    // 1. Curated Playbooks
    for pb in PLAYBOOKS {
        let mut body = String::new();
        let _ = writeln!(body, "{}", pb.goal);
        for (i, step) in pb.steps.iter().enumerate() {
            let _ = writeln!(body, "{}. {step}", i + 1);
        }
        if !pb.next_step.is_empty() {
            let _ = writeln!(body, "Next: {}", pb.next_step);
        }
        entries.push(GuideIndexEntry {
            id: pb.id.to_string(),
            kind: GuideEntryKind::Playbook,
            title: pb.title.to_string(),
            ui_location: format!("{} ({})", pb.category, pb.stage.label()),
            shortcut: pb.shortcuts.join(" • "),
            command: pb.commands.join(" "),
            summary: pb.goal.to_string(),
            body,
            aliases: format!(
                "{} {} guide guides playbook tutorial walkthrough help {}",
                pb.journey.label().to_ascii_lowercase(),
                pb.stage.label().to_ascii_lowercase(),
                pb.aliases
            ),
            open_action: pb
                .actions
                .first()
                .map(|a| a.target.to_string())
                .unwrap_or_default(),
        });
    }

    // 2. Typed UI Controls (single source of truth for tooltips + locations)
    for ctl in CONTROL_REGISTRY {
        entries.push(GuideIndexEntry {
            id: format!("ctl:{}", ctl.id),
            kind: GuideEntryKind::Control,
            title: ctl.display_name.to_string(),
            ui_location: ctl.ui_location.to_string(),
            shortcut: ctl.shortcut.to_string(),
            command: ctl.command.to_string(),
            summary: ctl.tooltip.to_string(),
            body: format!(
                "{} — Located in {}. {}",
                ctl.display_name, ctl.ui_location, ctl.tooltip
            ),
            aliases: ctl.aliases.to_string(),
            open_action: if ctl.open_action.is_empty() {
                String::new()
            } else {
                format!("open:{}", ctl.open_action)
            },
        });
    }

    // 3. Live Slash Commands (harvested directly from SLASH_COMMANDS + COMMAND_SCHEMAS + command_examples)
    for spec in SLASH_COMMANDS {
        let sig = command_schema_signature(spec.cmd).unwrap_or_else(|| spec.cmd.to_string());
        let param_details = find_command_schema(spec.cmd)
            .filter(|s| !s.params.is_empty())
            .map(|s| {
                let mut detail = String::from("\nParameters: ");
                for (idx, p) in s.params.iter().enumerate() {
                    if idx > 0 {
                        detail.push_str(" • ");
                    }
                    let _ = write!(detail, "`{}` ({})", p.name, p.hint);
                }
                detail
            })
            .unwrap_or_default();
        let examples = command_examples(spec.cmd);
        let mut example_body = String::new();
        let mut example_aliases = String::new();
        if !examples.is_empty() {
            example_body.push_str("\nExamples:");
            for ex in examples {
                let flat_snip = ex.snippet.replace('\n', " ↵ ");
                let _ = write!(example_body, "\n- `{}` — {}", flat_snip, ex.note);
                let _ = write!(example_aliases, " {} {}", flat_snip, ex.note);
            }
        }
        entries.push(GuideIndexEntry {
            id: format!("cmd:{}", spec.cmd),
            kind: GuideEntryKind::Command,
            title: sig.clone(),
            ui_location: format!("Prompt / Smart Popup (Alt+I) • F1 → Commands ({})", spec.category),
            shortcut: String::new(),
            command: spec.cmd.to_string(),
            summary: format!("{} — {}", sig, spec.description),
            body: format!(
                "Slash command `{}` [{}]: {}{}{}",
                sig, spec.category, spec.description, param_details, example_body
            ),
            aliases: format!(
                "slash command {} {} {}{}",
                spec.cmd.trim_start_matches('/'),
                spec.category.to_ascii_lowercase(),
                sig,
                example_aliases
            ),
            open_action: format!(
                "yank:{}{}",
                spec.cmd,
                if spec.needs_arg { " " } else { "" }
            ),
        });
    }

    // 4. Live Keyboard Shortcuts (harvested from keybindings.rs)
    let mut seen_combos = HashSet::new();
    for (idx, sc) in shortcuts.iter().enumerate() {
        let key = format!("{}|{}", sc.section, sc.combo);
        if !seen_combos.insert(key) {
            continue;
        }
        entries.push(GuideIndexEntry {
            id: format!("key:{idx}"),
            kind: GuideEntryKind::Shortcut,
            title: format!("{} — {}", sc.combo, sc.description),
            ui_location: sc.section.clone(),
            shortcut: sc.combo.clone(),
            command: String::new(),
            summary: sc.description.clone(),
            body: format!("Shortcut `{}` ({}): {}", sc.combo, sc.section, sc.description),
            aliases: format!("hotkey keybinding shortcut {} {}", sc.combo, sc.section),
            open_action: String::new(),
        });
    }

    // Deterministic FNV-1a 64-bit fingerprint so SQLite skips re-indexing when unchanged
    let mut h = 14695981039346656037u64;
    for e in &entries {
        for part in [
            e.id.as_str(),
            e.title.as_str(),
            e.ui_location.as_str(),
            e.shortcut.as_str(),
            e.command.as_str(),
            e.summary.as_str(),
            e.body.as_str(),
            e.aliases.as_str(),
            e.open_action.as_str(),
        ] {
            for b in part.as_bytes() {
                h ^= *b as u64;
                h = h.wrapping_mul(1099511628211);
            }
            h ^= 0xff;
            h = h.wrapping_mul(1099511628211);
        }
    }
    let fingerprint = format!("guide-v1-{h:016x}-{}", entries.len());
    (fingerprint, entries)
}

pub fn find_playbook(id: &str) -> Option<&'static Playbook> {
    PLAYBOOKS.iter().find(|p| p.id == id)
}

/// Encodes a string safely for `jinrai://guide-yank/<encoded>` links.
pub fn encode_guide_uri_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b'/' | b':') {
            out.push(b as char);
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// Decodes a percent-encoded `jinrai://guide-yank/<encoded>` payload.
pub fn decode_guide_uri_component(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(val) = u8::from_str_radix(hex, 16)
        {
            out.push(val);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// Formats an actionable Markdown link for a `PlaybookAction` or `GuideSearchHit::open_action`.
pub fn format_guide_action_link(label: &str, target: &str) -> Option<String> {
    if let Some(cmd) = target.strip_prefix("yank:") {
        let enc = encode_guide_uri_component(cmd);
        Some(format!("[↑ {label}](jinrai://guide-yank/{enc})"))
    } else if let Some(act) = target.strip_prefix("open:") {
        Some(format!("[▶ {label}](jinrai://guide-open/{act})"))
    } else {
        None
    }
}

/// Builds a compact (~350–550 tk) grounded system + context block for `/guide <question>` so even
/// small local LLMs answer accurately using ONLY verified live registries + current UI state.
pub fn build_guide_llm_system_prompt(
    hits: &[GuideSearchHit],
    live_state: &LiveAppStateSnapshot,
) -> String {
    let mut out = String::with_capacity(2400);
    out.push_str(
        "You are Jinrai's built-in interactive Guide. Answer the user's question about how to use Jinrai concisely (3-6 lines or short numbered steps) using ONLY the verified live app facts and current state below. Never invent shortcuts, buttons, or slash commands that are not listed below. Reference exact UI locations, shortcuts, and slash commands.\n\n",
    );
    let _ = writeln!(out, "LIVE APP STATE:\n{}\n", live_state.format_compact());
    out.push_str("VERIFIED MATCHING CAPABILITIES & PLAYBOOKS:\n");
    for hit in hits.iter().take(8) {
        let mut meta = Vec::new();
        if !hit.ui_location.is_empty() {
            meta.push(format!("Where: {}", hit.ui_location));
        }
        if !hit.shortcut.is_empty() {
            meta.push(format!("Shortcut: {}", hit.shortcut));
        }
        if !hit.command.is_empty() {
            meta.push(format!("Command: {}", hit.command));
        }
        let meta_s = if meta.is_empty() {
            String::new()
        } else {
            format!(" [{}]", meta.join(" | "))
        };
        let _ = writeln!(out, "- [{}] {}{}:", hit.kind.badge(), hit.title, meta_s);
        if hit.kind == GuideEntryKind::Playbook {
            for ln in hit.body.lines().take(6) {
                let _ = writeln!(out, "  {ln}");
            }
        } else {
            let _ = writeln!(out, "  {}", hit.summary);
        }
    }
    out
}

/// Formats an instant zero-token Markdown guide card (used by `/guide`, `/guide --fast <query>`,
/// or offline fallback when no LLM is connected) complete with clickable deep links.
pub fn format_instant_guide_markdown(
    query: &str,
    hits: &[GuideSearchHit],
    live_state: &LiveAppStateSnapshot,
) -> String {
    let mut out = String::with_capacity(2048);
    if query.trim().is_empty() {
        out.push_str("### Jinr.ai Interactive Guide — Progressive Workflows\n\n");
        let _ = writeln!(out, "> **Current State:** {}\n", live_state.format_compact());
        out.push_str("Ask `/guide <question>` for a tailored walkthrough, `/guide --fast <topic>` for instant zero-tk lookup, or press `F1` to filter **Guides** by journey (`Beginner` → `Intermediate` → `Advanced`).\n\n");
        for journey in [
            GuideJourney::Core,
            GuideJourney::Planning,
            GuideJourney::Writing,
            GuideJourney::Visual,
            GuideJourney::Data,
        ] {
            let _ = writeln!(out, "**{}** — {}", journey.label(), journey.tagline());
            let mut j_pbs: Vec<&Playbook> = PLAYBOOKS
                .iter()
                .filter(|p| p.journey == journey)
                .collect();
            j_pbs.sort_by_key(|p| p.stage.rank());
            for pb in j_pbs {
                let links: Vec<String> = pb
                    .actions
                    .iter()
                    .take(1)
                    .filter_map(|a| format_guide_action_link(a.label, a.target))
                    .collect();
                let link_tail = if links.is_empty() {
                    String::new()
                } else {
                    format!(" · {}", links.join(" · "))
                };
                let _ = writeln!(
                    out,
                    "- `[{}]` **{}** — {}{}",
                    pb.stage.label(),
                    pb.title,
                    pb.goal,
                    link_tail
                );
            }
            out.push('\n');
        }
        out.push_str("[▶ Browse All Guides (F1)](jinrai://guide-open/help:guides)\n");
        return out;
    }

    let _ = writeln!(out, "### Guide: `{}`\n", query.trim());
    if hits.is_empty() {
        out.push_str("No exact match found in Jinrai's capability index. Try broader words (e.g. `chart`, `backup`, `yank`, `pin`, `matrix`, `shosai`, `kobo`) or open [▶ All Guides (F1)](jinrai://guide-open/help:guides).\n");
        return out;
    }

    // Highlight top matching Playbook(s) with full numbered steps + actionable deep links
    let mut shown_playbooks = 0usize;
    for hit in hits {
        if hit.kind == GuideEntryKind::Playbook
            && shown_playbooks < 2
            && let Some(pb) = find_playbook(&hit.id)
        {
            shown_playbooks += 1;
            let _ = writeln!(out, "#### {}\n", pb.title);
            for (i, step) in pb.steps.iter().enumerate() {
                let _ = writeln!(out, "{}. {step}", i + 1);
            }
            let links: Vec<String> = pb
                .actions
                .iter()
                .filter_map(|a| format_guide_action_link(a.label, a.target))
                .collect();
            if !links.is_empty() {
                let _ = writeln!(out, "\n> {}", links.join(" · "));
            }
            out.push('\n');
        }
    }

    // Compact table of matched commands, controls & shortcuts
    let facts: Vec<&GuideSearchHit> = hits
        .iter()
        .filter(|h| h.kind != GuideEntryKind::Playbook)
        .take(6)
        .collect();
    if !facts.is_empty() {
        out.push_str("**Matched Controls, Commands & Shortcuts:**\n\n");
        for f in facts {
            let mut tags = Vec::new();
            if !f.shortcut.is_empty() {
                tags.push(format!("`{}`", f.shortcut));
            }
            if !f.command.is_empty() {
                tags.push(format!("`{}`", f.command));
            }
            if !f.ui_location.is_empty() {
                tags.push(f.ui_location.clone());
            }
            let act_link = format_guide_action_link("Try", &f.open_action)
                .map(|l| format!(" · {l}"))
                .unwrap_or_default();
            let _ = writeln!(
                out,
                "- **{}** ({}) — {}{}",
                f.title,
                tags.join(" · "),
                f.summary,
                act_link
            );
        }
    }
    out
}

/// Formats a compact grounded footer appended after an LLM-synthesized `/guide` answer so exact
/// shortcuts, UI locations, and clickable deep links are always 100% accurate.
pub fn format_guide_grounded_footer(hits: &[GuideSearchHit]) -> String {
    let mut actions: Vec<String> = Vec::new();
    let mut seen = HashSet::new();
    for hit in hits.iter().take(6) {
        if hit.kind == GuideEntryKind::Playbook
            && let Some(pb) = find_playbook(&hit.id)
        {
            for act in pb.actions {
                if seen.insert(act.target.to_string())
                    && let Some(link) = format_guide_action_link(act.label, act.target)
                {
                    actions.push(link);
                }
            }
        } else if !hit.open_action.is_empty()
            && seen.insert(hit.open_action.clone())
            && let Some(link) = format_guide_action_link(&hit.title, &hit.open_action)
        {
            actions.push(link);
        }
        if actions.len() >= 4 {
            break;
        }
    }
    if seen.insert("open:help:guides".to_string())
        && let Some(link) = format_guide_action_link("All Guides (F1)", "open:help:guides")
    {
        actions.push(link);
    }
    format!("\n\n> **Quick Actions:** {}", actions.join(" · "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drift_guard_verifies_all_playbook_and_control_commands_exist_in_live_registry() {
        let live_cmds: HashSet<&str> = SLASH_COMMANDS.iter().map(|s| s.cmd).collect();
        for ctl in CONTROL_REGISTRY {
            assert!(
                !ctl.tooltip.is_empty(),
                "Control {} must have a non-empty tooltip",
                ctl.id
            );
            if !ctl.command.is_empty() {
                assert!(
                    live_cmds.contains(ctl.command),
                    "Control {} references unknown slash command {}",
                    ctl.id,
                    ctl.command
                );
            }
        }
        for pb in PLAYBOOKS {
            assert!(!pb.steps.is_empty(), "Playbook {} must have steps", pb.id);
            assert_ne!(
                pb.journey,
                GuideJourney::All,
                "Playbook {} must belong to a concrete journey",
                pb.id
            );
            assert!(
                !pb.next_step.is_empty(),
                "Playbook {} must define a next_step progression hint",
                pb.id
            );
            for &cmd in pb.commands {
                assert!(
                    live_cmds.contains(cmd),
                    "Playbook {} references unknown slash command {}",
                    pb.id,
                    cmd
                );
            }
        }
        // Every concrete journey must have at least one Beginner playbook so newcomers have an entry point
        for j in [
            GuideJourney::Core,
            GuideJourney::Planning,
            GuideJourney::Writing,
            GuideJourney::Visual,
            GuideJourney::Data,
        ] {
            assert!(
                PLAYBOOKS
                    .iter()
                    .any(|p| p.journey == j && p.stage == GuideStage::Beginner),
                "Journey {:?} must have at least one Beginner playbook",
                j
            );
        }
        assert_eq!(
            control_tooltip("toggle-doc"),
            "Toggle Document panel (Alt+D) — open full-height or alongside Deck"
        );
    }

    #[test]
    fn catalog_builds_deterministically_and_uri_roundtrips() {
        let sc = vec![HarvestedShortcut {
            section: "Workspace".into(),
            combo: "Alt + D".into(),
            description: "Toggle Document".into(),
        }];
        let (fp1, entries1) = build_app_guide_catalog(&sc);
        let (fp2, entries2) = build_app_guide_catalog(&sc);
        assert_eq!(fp1, fp2);
        assert_eq!(entries1.len(), entries2.len());
        assert!(entries1.len() >= PLAYBOOKS.len() + CONTROL_REGISTRY.len() + SLASH_COMMANDS.len());

        let export_entry = entries1
            .iter()
            .find(|e| e.id == "cmd:/export")
            .expect("export command indexed");
        assert!(
            export_entry.title.contains("/export <format>"),
            "guide catalog should include live typed signature, got: {}",
            export_entry.title
        );

        let sample = "/chart bar Product Revenue";
        assert_eq!(
            decode_guide_uri_component(&encode_guide_uri_component(sample)),
            sample
        );
    }
}
