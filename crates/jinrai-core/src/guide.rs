use std::collections::HashSet;
use std::fmt::Write as _;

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
        tooltip: "Unified LLM Providers (Ollama, OpenAI, Anthropic, Gemini) & ComfyUI settings (Alt+A / Alt+G)",
        aliases: "ollama openai claude anthropic gemini api key oauth comfyui server",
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
        display_name: "Focus / Zen Mode",
        ui_location: "Top Header (between Theme & About)",
        shortcut: "Ctrl+Shift+Z / F11",
        command: "/zen",
        tooltip: "Focus / Zen Writing Mode (Ctrl+Shift+Z / F11)",
        aliases: "zen distraction free writing manuscript fullscreen focus",
        open_action: "zen",
    },
    ControlMeta {
        id: "toggle-doc",
        display_name: "Document View",
        ui_location: "Top Header (between Theme & About)",
        shortcut: "Alt+D",
        command: "",
        tooltip: "Toggle Document view (Alt+D)",
        aliases: "document viewer preview panel right column",
        open_action: "doc",
    },
    ControlMeta {
        id: "toggle-collage-btn",
        display_name: "Collage Layout & Deck",
        ui_location: "Top Header (between Theme & About)",
        shortcut: "Alt+Shift+D",
        command: "/deck",
        tooltip: "Toggle Conversation ↔ Collage layout (Alt+Shift+D)",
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
        ui_location: "Document Breadcrumb Row (←|)",
        shortcut: "Alt+Shift+E",
        command: "/yank",
        tooltip: "Yank focused snippet, row, column, cell, key, or section into Prompt (Alt+Shift+E • /yank)",
        aliases: "yank pluck pull extract snippet row column cell key value section",
        open_action: "",
    },
    ControlMeta {
        id: "ws-doc-edit-btn",
        display_name: "Yank Full Document / Table",
        ui_location: "Document Breadcrumb Row ([←])",
        shortcut: "Alt+E",
        command: "/edit",
        tooltip: "Yank full document or table into Prompt editor (Alt+E)",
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
        tooltip: "Time-Travel Backup History (.jinrai-backups/ • /history • /history undo)",
        aliases: "history backup snapshot rollback revert restore undo ai edit diff",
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
        display_name: "Offline Dictionary & Synonyms",
        ui_location: "Prompt Cursor Popover",
        shortcut: "Alt+L / Vim K",
        command: "",
        tooltip: "Open offline Dictionary & Synonyms for word under cursor (Alt+L / Vim K)",
        aliases: "dictionary thesaurus synonyms lexicon word definitions register",
        open_action: "lexicon",
    },
    ControlMeta {
        id: "ai-drawer",
        display_name: "Floating AI & Command Drawer",
        ui_location: "Floating Overlay above Prompt",
        shortcut: "Alt+I",
        command: "",
        tooltip: "Open AI Companion / Command Drawer while editing (Alt+I)",
        aliases: "drawer scratchpad assistant command popup inline edit",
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
        ui_location: "Prompt Rail (below SpellCheck) & Zen Mode",
        shortcut: "Alt+Shift+G / Alt+Shift+M",
        command: "/grammar",
        tooltip: "Toggle quiet offline Grammar check (Alt+Shift+G • Alt+Shift+M cycles mode • /grammar • /proofread)",
        aliases: "grammar proofread harper punctuation agreement clarity writing style check",
        open_action: "",
    },
    ControlMeta {
        id: "model-bar-mode-btn",
        display_name: "LLM ↔ ComfyUI Config Bar Swap",
        ui_location: "Model Bar (swap icon)",
        shortcut: "Alt+X",
        command: "",
        tooltip: "Swap top configuration bar between LLM Model controls and ComfyUI render controls (Alt+X)",
        aliases: "comfy bar swap workflow steps cfg sampler scheduler resolution aspect ratio",
        open_action: "comfy_bar",
    },
    ControlMeta {
        id: "jinrai-active-prompt-bar",
        display_name: "Living Active Image Prompt",
        ui_location: "Strip above Prompt (Diffusion ON)",
        shortcut: "",
        command: "/render",
        tooltip: "Tracks the active ComfyUI image prompt with automatic 3-back LLM context folding, Yank, Pin/Sync, and Negative Prompt",
        aliases: "active prompt image prompt folding sync yank comfyui diffusion context",
        open_action: "comfy_bar",
    },
    ControlMeta {
        id: "comfy-neg-btn",
        display_name: "Negative Prompt Popover",
        ui_location: "ComfyUI Bar & Active Prompt Strip",
        shortcut: "Alt+Shift+N",
        command: "",
        tooltip: "Edit workflow baseline or per-session ComfyUI negative prompt (Alt+Shift+N)",
        aliases: "negative prompt comfyui workflow baseline override avoid artifacts",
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
        id: "help-whats-new",
        display_name: "What's New Changelog",
        ui_location: "Help Modal (F1) & About Modal",
        shortcut: "F1",
        command: "",
        tooltip: "Browse searchable release highlights, new features, and fixes (F1 → What's New)",
        aliases: "changelog release notes updates whats new version history fixes",
        open_action: "help:whats_new",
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

#[derive(Debug, Clone, Copy)]
pub struct PlaybookAction {
    pub label: &'static str,
    /// Either `"yank:<command>"` (loads into Prompt) or `"open:<target>"` (opens UI panel/modal).
    pub target: &'static str,
}

/// Curated "Connect-the-Dots" workflow guide linking UI locations, shortcuts, commands, and examples.
#[derive(Debug, Clone, Copy)]
pub struct Playbook {
    pub id: &'static str,
    pub title: &'static str,
    pub category: &'static str,
    pub goal: &'static str,
    pub steps: &'static [&'static str],
    pub commands: &'static [&'static str],
    pub shortcuts: &'static [&'static str],
    pub aliases: &'static str,
    pub actions: &'static [PlaybookAction],
}

pub const PLAYBOOKS: &[Playbook] = &[
    Playbook {
        id: "playbook-surgical-yank",
        title: "Surgically Edit One Section, Key, or Table Row",
        category: "Dataspace & Editing",
        goal: "Jump to an exact node in JSON/YAML/TOML/XML/Markdown/CSV/XLSX and edit just that slice without blowing LLM context.",
        steps: &[
            "Navigate in Document using `Alt+←/→` (sibling files/sections/keys) and `Alt+↑/↓` (parent/child depth), or run `/go <file::path>`.",
            "Click the **Yank Slice (`←|`)** icon in the Document Breadcrumb row (or press `Alt+Shift+E` / `/yank <address>`) to yank only that slice into Prompt.",
            "Edit directly and press `Ctrl+Enter` (`:wq`) to validate and splice back cleanly—or ask the LLM to update the canonical address and approve with `Alt+Y`.",
        ],
        commands: &["/go", "/yank", "/edit"],
        shortcuts: &["Alt+← / →", "Alt+↑ / ↓", "Alt+Shift+E", "Alt+Y"],
        aliases: "surgical splice json xml yaml toml markdown section key value node breadcrumb dataspace",
        actions: &[
            PlaybookAction { label: "Yank /go example", target: "yank:/go " },
            PlaybookAction { label: "Yank /yank example", target: "yank:/yank " },
        ],
    },
    Playbook {
        id: "playbook-table-filter-chart",
        title: "Sort, Filter & Chart a CSV or Excel Spreadsheet",
        category: "Tables & Charts",
        goal: "Explore a spreadsheet non-destructively, plot interactive charts, and save SVG/PNG visuals or export to PDF.",
        steps: &[
            "Open any `.csv`, `.tsv`, or `.xlsx` file in Document (`Ctrl+P`). Click any column header to cycle numeric-aware sort (`Asc ▲ → Desc ▼ → Reset`).",
            "Click the **Filter** icon in the Document header (or run `/filter price > 20 region=west`) to narrow rows—live `sum/avg/min/max` stats update automatically while original row numbers stay intact.",
            "Click the **Chart** icon in the Document header (or run `/chart bar Product Revenue`) to open the interactive GPU chart panel (`Bar`, `Line`, `Area`, `Pie`, `Scatter`) with hover tooltips, SVG save, and `+ Board` pinning.",
        ],
        commands: &["/filter", "/chart", "/export"],
        shortcuts: &["Ctrl+P", "Alt+E"],
        aliases: "spreadsheet csv xlsx excel plot graph bar line area pie scatter visualize sort filter formulas sumif",
        actions: &[
            PlaybookAction { label: "Open Chart Panel", target: "open:chart" },
            PlaybookAction { label: "Yank /chart bar", target: "yank:/chart bar" },
            PlaybookAction { label: "Yank /filter example", target: "yank:/filter " },
        ],
    },
    Playbook {
        id: "playbook-time-travel-history",
        title: "Roll Back an Edit with Time-Travel Backup History",
        category: "Workspace & Safety",
        goal: "Inspect `.jinrai-backups/` snapshots with colored diffs (including `.xlsx` workbooks) and safely restore any earlier version.",
        steps: &[
            "Every manual save, table edit, AI approval, and YOLO write automatically creates a provenance-tagged snapshot in `.jinrai-backups/` (up to 30 per file).",
            "Click the **History (`RotateCcw`)** icon in the Document header or run `/history` to pick any snapshot from the dropdown and view the live diff against disk.",
            "Click **Restore** (or run `/history undo` to immediately revert the latest edit). Restoring always saves a `Pre-Restore` snapshot first so even a restore is undoable.",
        ],
        commands: &["/history"],
        shortcuts: &["Esc"],
        aliases: "undo rollback revert restore backup snapshot ai edit mistake recover version history",
        actions: &[
            PlaybookAction { label: "Open History", target: "open:history" },
            PlaybookAction { label: "Yank /history undo", target: "yank:/history undo" },
        ],
    },
    Playbook {
        id: "playbook-export-publishing",
        title: "Export Tables, Reports & Diagrams to Word (DOCX), PDF, HTML, Excel or CSV",
        category: "Export & Publishing",
        goal: "Turn Markdown, spreadsheets, or whole projects—including embedded Mermaid diagrams & charts—into polished deliverables.",
        steps: &[
            "Click the **Export (`Download`)** dropdown in the Document header for 1-click `.docx` / `.xlsx` / `.csv` / `PDF` / `HTML` exports.",
            "Or run `/export docx business` (Word), `/export pdf business` (cover page + TOC), `/export pdf manuscript` (submission serif), `/export html`, or `/export docx all` to compile an entire project.",
            "Any ```` ```mermaid ```` or ```` ```chart ```` blocks automatically embed as crisp vector `<svg>` in HTML and 2× DPI PNGs in PDF.",
        ],
        commands: &["/export"],
        shortcuts: &["Ctrl+Shift+R"],
        aliases: "export publish print docx word odt pdf html excel xlsx csv report business plan manuscript diagram svg",
        actions: &[
            PlaybookAction { label: "Yank /export docx", target: "yank:/export docx clean" },
            PlaybookAction { label: "Yank /export pdf", target: "yank:/export pdf clean" },
            PlaybookAction { label: "Yank /export html", target: "yank:/export html" },
        ],
    },
    Playbook {
        id: "playbook-pin-tray-search",
        title: "Search Everything & Pin Multiple Files into LLM Context",
        category: "Workspace & Search",
        goal: "Find across Workspace files, chat history, and metadata in milliseconds, and pin exact sections/files for the LLM.",
        steps: &[
            "Press `Ctrl+Shift+F` to search Workspace chunks, Sessions, Metadata, and App Guides together (use `ws:`, `chat:`, `meta:`, or `guide:` to scope).",
            "Click the **Pin** icon on any search hit or in the Document Breadcrumb row (or run `/pin file.md::section`) to add it to the Context Pin Tray above Prompt.",
            "Watch the live `tk` budget pill in the Pin Tray (warns above 40% context) and click `×` or run `/pin clear` when done.",
        ],
        commands: &["/pin"],
        shortcuts: &["Ctrl+Shift+F"],
        aliases: "search fts5 pin context tray multi-file attach reference knowledge",
        actions: &[
            PlaybookAction { label: "Yank /pin", target: "yank:/pin " },
            PlaybookAction { label: "Open Workspace", target: "open:workspace" },
        ],
    },
    Playbook {
        id: "playbook-comfy-matrix-compare",
        title: "Draft, Batch-Sweep & A/B Compare ComfyUI Renders in Collage",
        category: "Visual & Deck",
        goal: "Go from rough concept to a multi-seed or multi-workflow comparison side by side in the Deck.",
        steps: &[
            "Enable **Diffusion** (`Ctrl+Shift+G`), then use `/draft <idea>` to refine a prompt without rendering, or `/draw <idea>` to draft & auto-render once.",
            "Switch to **Collage** layout (`Alt+Shift+D` — Top Header grid icon) so **Deck** sits above Document while Prompt stays on the bottom-left.",
            "Run `/deck matrix seeds 4` or `/deck matrix workflows 1,2,3` (or use `Deck → Matrix`) to sweep variations, then inspect changed parameters side by side in `Deck → Compare` (`Alt+Shift+[ / ]` cycles views).",
        ],
        commands: &["/draft", "/draw", "/render", "/deck"],
        shortcuts: &["Ctrl+Shift+G", "Alt+Shift+D", "Alt+Shift+[ / ]", "Alt+G"],
        aliases: "comfyui image diffusion render seed matrix batch compare ab gallery collage deck",
        actions: &[
            PlaybookAction { label: "Open Collage", target: "open:collage" },
            PlaybookAction { label: "Open Deck Matrix", target: "open:deck:matrix" },
            PlaybookAction { label: "Yank /deck matrix seeds 4", target: "yank:/deck matrix seeds 4" },
        ],
    },
    Playbook {
        id: "playbook-creative-ideation",
        title: "Break Writer's Block with Diverge, Sparks, Word-Web & Moodboard",
        category: "Creative Studio",
        goal: "Explore contrasting angles, roll offline creative constraints, walk associative word webs, and collect winners on a living Moodboard.",
        steps: &[
            "Run `/diverge --story <idea>` (or `--visual` / `--product`) for 4 contrasting perspectives with 1-click `[↑ Yank]`, `[⑂ Branch]`, and `[+ Board]` actions.",
            "Open **Deck → Spark** (`/deck spark`) for the 2×2 offline constraint/visual/story/palette board (pin favorites and re-roll the rest), or **Deck → Word-Web** (`/deck web <word>`) for a 2D associative constellation.",
            "Run `/mood <concept>` for a 3-frame storyboard and save winners to `moodboard.md` with `/board open` or `[+ Board]`.",
        ],
        commands: &["/diverge", "/spark", "/mood", "/board", "/deck"],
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
        title: "Write Long-Form Stories or Books in Zen Mode with Context Pack",
        category: "Writing & Manuscripts",
        goal: "Scaffold a structured book/story, keep continuity tight, and write distraction-free with instant Prose Radar & AI revisions.",
        steps: &[
            "Attach a folder (`Alt+W`) and run `/scaffold novel`, `/scaffold story`, or `/scaffold business` to create `bible/`, `outline/`, and `chapters/` with automatic KV-cache Context Pack.",
            "Press `Ctrl+Shift+Z` (or `F11` / Top Header Zen icon) to enter Focus / Zen Mode; toggle live preview split with `Alt+D` and save in place with `Ctrl+S`.",
            "Press `Alt+I` (`Cmd+Opt+I` on macOS) anywhere to open the AI Companion / Drawer for instant zero-tk `/radar` prose checks, `/continuity <name>`, `/summarize`, or targeted AI rewrites with in-place editorial redline.",
        ],
        commands: &["/scaffold", "/zen", "/radar", "/continuity", "/summarize"],
        shortcuts: &["Ctrl+Shift+Z", "Alt+I", "Ctrl+S", "Alt+D", "Alt+Y"],
        aliases: "novel book story manuscript writing zen focus prose radar continuity summarize chapter",
        actions: &[
            PlaybookAction { label: "Toggle Zen Mode", target: "open:zen" },
            PlaybookAction { label: "Open AI Drawer", target: "open:ai_drawer" },
            PlaybookAction { label: "Yank /radar", target: "yank:/radar" },
        ],
    },
    Playbook {
        id: "playbook-mermaid-diagrams",
        title: "Render Inline Mermaid Diagrams & Declarative Charts",
        category: "Diagrams & Rich View",
        goal: "Turn fenced `mermaid` and `chart` blocks in chat replies or Markdown docs into crisp theme-matched diagrams.",
        steps: &[
            "Include (or ask the LLM for) a fenced ```` ```mermaid ```` block using `flowchart`, `sequenceDiagram`, `stateDiagram-v2`, `pie`, or `mindmap`—or a ```` ```chart ```` block.",
            "With **Rich** (`Ctrl+Shift+R`) ON, Jinrai renders them inline in both Results and Document using your active theme palette (toggle `Ctrl+Shift+R` OFF anytime to inspect raw source).",
            "Export with `/export html` (vector `<svg>`) or `/export pdf` (crisp 2× DPI raster) with zero external browser dependencies.",
        ],
        commands: &["/export"],
        shortcuts: &["Ctrl+Shift+R"],
        aliases: "mermaid flowchart sequence state mindmap pie diagram svg chart markdown rich raw",
        actions: &[
            PlaybookAction { label: "Yank flowchart prompt", target: "yank:Create a Mermaid flowchart TD showing " },
        ],
    },
    Playbook {
        id: "playbook-privacy-providers",
        title: "Stay Local-First or Unlock Cloud Providers & Remote ComfyUI",
        category: "Providers & Privacy",
        goal: "Understand the separation between Global Online (external endpoints) and per-session Search (`/web` & `/pic`).",
        steps: &[
            "By default **Global Online** (top-left switch) is **OFF**—only localhost, LAN, and Tailscale (`100.64.0.0/10`) servers are permitted.",
            "Press `Alt+A` (LLM Providers) or `Alt+G` (ComfyUI Servers) to configure Ollama, OpenAI, Anthropic, Google Gemini, or remote ComfyUI presets (keys live in `0600 secrets.toml`).",
            "Toggle **Global Online ON** (with confirmation) to use cloud models; toggle **Search** (`Ctrl+Shift+W`) independently per session whenever you want `/web` or `/pic` lookups.",
        ],
        commands: &["/web", "/pic"],
        shortcuts: &["Alt+A", "Alt+G", "Ctrl+Shift+W"],
        aliases: "privacy local offline online cloud api key oauth ollama openai claude gemini comfyui search",
        actions: &[
            PlaybookAction { label: "Open Providers", target: "open:providers" },
            PlaybookAction { label: "Open ComfyUI Settings", target: "open:comfy" },
        ],
    },
    Playbook {
        id: "playbook-context-models-branch",
        title: "Tune Per-Model Settings, Compact Context & Branch Conversations",
        category: "LLM & Context",
        goal: "Keep local models fast and coherent with per-model sampling profiles, StreamGuard protection, compaction, and turn branching.",
        steps: &[
            "Adjust **Ctx** (`Alt+C`), **Temp** (`Alt+T`), and **Rep** (`Alt+R`) in the Model Bar—each model remembers its own profile automatically; click a parameter icon to reset to `Auto (✦)`.",
            "Watch the live `tk` context meter in the Results header and press `Ctrl+Shift+K` (`/compact`) to summarize older turns into a compact preamble when context grows large.",
            "Click `[⑂ Fork]` on any assistant turn header to branch the session from that exact point and explore an alternate direction without losing the original thread.",
        ],
        commands: &["/compact"],
        shortcuts: &["Alt+C", "Alt+T", "Alt+R", "Alt+P", "Ctrl+Shift+K"],
        aliases: "context tokens tk temperature repeat penalty profile compact fork branch streamguard gemma",
        actions: &[
            PlaybookAction { label: "Yank /compact", target: "yank:/compact" },
        ],
    },
    Playbook {
        id: "playbook-table-editor-formulas",
        title: "Edit Spreadsheets in Prompt with Live Formulas & Paste",
        category: "Tables & Charts",
        goal: "Edit `.csv`/`.xlsx` grids directly from the keyboard with multi-sheet formulas and universal delimited paste.",
        steps: &[
            "Open a table in Document and click **Yank Full Table (`[←]`)** in the Breadcrumb row (or press `Alt+E`) to open the interactive Prompt Table Editor.",
            "Navigate cells with Arrows/`Tab`, paste Excel/Calc/CSV/Markdown tables directly via `Ctrl+V`, undo with `Ctrl+Z`, and write cross-sheet formulas like `=Summary!B2`, `=SUMIF(...)`, `=IF(...)`, or `=IFERROR(...)`.",
            "Press `Ctrl+Enter` (`Ctrl+S` to save in place) to recalculate all sheets and write back cleanly with a rolling `.jinrai-backups/` snapshot.",
        ],
        commands: &["/edit", "/table"],
        shortcuts: &["Alt+E", "Ctrl+V", "Ctrl+Z", "Ctrl+Enter"],
        aliases: "table editor grid paste tsv csv xlsx formula sumif countif averageif iferror cross-sheet",
        actions: &[
            PlaybookAction { label: "Yank /edit", target: "yank:/edit " },
        ],
    },
    Playbook {
        id: "playbook-lexicon-lookup",
        title: "Instant Offline Dictionary, Synonyms & Register Lenses",
        category: "Writing & Lexicon",
        goal: "Look up definitions and curated synonyms in <1 ms offline, then hop into the 2D Word-Web when ideating.",
        steps: &[
            "Place your cursor on any word in Prompt and press `Alt+L` (or `K` in Vim Normal mode) to open the resizable Dictionary & Synonyms popover.",
            "Type immediately to search another word, press `Tab` to expand full definitions, `Ctrl+Tab` to cycle Register (`Prose`, `Ideation`, `Literary`, `Technical`), and `Enter` to replace in place.",
            "Click `Word-Web ↗` inside the popover to jump straight into the full-pane 2D radial constellation in Deck.",
        ],
        commands: &["/deck"],
        shortcuts: &["Alt+L", "Ctrl+Tab", "Alt+←"],
        aliases: "dictionary thesaurus synonym word meaning definition register prose literary lexicon",
        actions: &[
            PlaybookAction { label: "Open Lexicon", target: "open:lexicon" },
            PlaybookAction { label: "Open Word-Web", target: "open:deck:web" },
        ],
    },
    Playbook {
        id: "playbook-vim-prompt-power",
        title: "Master Prompt Editing: Vim Mode, History, Spellcheck & Predictive",
        category: "Prompt Ergonomics",
        goal: "Edit prompts at keyboard speed with modal Vim motions, reverse history, Hunspell spellcheck, and Fish-style ghost completions.",
        steps: &[
            "Toggle Vim mode (`Alt+Shift+V` or Prompt rail icon): `Esc` enters Normal mode, `i` enters Insert, `:` opens Ex commands (`:w`, `:wq`, `:%s/a/b/g`), and `?` opens the Prompt Vim cheatsheet.",
            "Press `Ctrl+R` for reverse prompt history search across the session, `Ctrl+Up/Down` to step drafts, and `Tab` to accept dimmed Fish-style inline predictions.",
            "Press `Ctrl+Space` for floating dictionary/dataspace completions and `Ctrl+L` to clear the prompt (press `Ctrl+L` again to restore).",
        ],
        commands: &[],
        shortcuts: &["Alt+Shift+V", "Alt+Shift+S", "Ctrl+R", "Ctrl+Space", "Ctrl+L", "F1"],
        aliases: "vim motions ex command history spellcheck hunspell autocomplete ghost predictive shortcuts",
        actions: &[
            PlaybookAction { label: "Open Shortcuts (Ctrl+/)", target: "open:help:shortcuts" },
        ],
    },
    Playbook {
        id: "playbook-grammar-proofread",
        title: "Quiet Offline Grammar Check & Voice-Preserving AI Proofread",
        category: "Writing & Lexicon",
        goal: "Catch mechanical grammar slips calmly offline without chirping while you draft, then invite a voice-preserving AI edit when you're ready.",
        steps: &[
            "Toggle quiet live Grammar ON/OFF anytime from the Prompt rail icon (below SpellCheck), Zen Mode, `/grammar on|off`, or Vim `:set grammar` / `:set nogrammar`.",
            "Choose a strictness profile (`/grammar light` for creative prompts, `standard` for docs, `strict` for publishing) — hover underlines to inspect, right-click or press `Ctrl+Space` for 1-click fixes or to mute a rule.",
            "Run `/grammar` for an instant 0-tk offline report with clickable jump/fix links, or `/proofread` (`/grammar --ai`) for a gentle, voice-preserving collaborative LLM review.",
        ],
        commands: &["/grammar", "/proofread"],
        shortcuts: &["Ctrl+Space", "Ctrl+Shift+Z"],
        aliases: "grammar proofread harper punctuation agreement clarity writing zen editor quiet style",
        actions: &[
            PlaybookAction { label: "Yank /grammar", target: "yank:/grammar" },
            PlaybookAction { label: "Yank /proofread", target: "yank:/proofread " },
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
        entries.push(GuideIndexEntry {
            id: pb.id.to_string(),
            kind: GuideEntryKind::Playbook,
            title: pb.title.to_string(),
            ui_location: pb.category.to_string(),
            shortcut: pb.shortcuts.join(" • "),
            command: pb.commands.join(" "),
            summary: pb.goal.to_string(),
            body,
            aliases: pb.aliases.to_string(),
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

    // 3. Live Slash Commands (harvested directly from SLASH_COMMANDS)
    for spec in SLASH_COMMANDS {
        entries.push(GuideIndexEntry {
            id: format!("cmd:{}", spec.cmd),
            kind: GuideEntryKind::Command,
            title: spec.cmd.to_string(),
            ui_location: "Prompt / AI Drawer (Alt+I)".to_string(),
            shortcut: String::new(),
            command: spec.cmd.to_string(),
            summary: spec.description.to_string(),
            body: format!("Slash command `{}`: {}", spec.cmd, spec.description),
            aliases: format!("slash command {}", spec.cmd.trim_start_matches('/')),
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
            e.aliases.as_str(),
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
        out.push_str("### Jinr.ai Interactive Guide\n\n");
        let _ = writeln!(out, "> **Current State:** {}\n", live_state.format_compact());
        out.push_str("Ask `/guide <question>` for a tailored walkthrough, `/guide --fast <topic>` for instant zero-tk lookup, or press `F1` to browse **Guides**.\n\n");
        out.push_str("**Popular Workflows:**\n\n");
        for pb in PLAYBOOKS.iter().take(6) {
            let links: Vec<String> = pb
                .actions
                .iter()
                .filter_map(|a| format_guide_action_link(a.label, a.target))
                .collect();
            let link_tail = if links.is_empty() {
                String::new()
            } else {
                format!(" · {}", links.join(" · "))
            };
            let _ = writeln!(
                out,
                "- **{}** — {}{}",
                pb.title, pb.goal, link_tail
            );
        }
        out.push_str("\n[▶ Browse All Guides (F1)](jinrai://guide-open/help:guides)\n");
        return out;
    }

    let _ = writeln!(out, "### Guide: `{}`\n", query.trim());
    if hits.is_empty() {
        out.push_str("No exact match found in Jinrai's capability index. Try broader words (e.g. `chart`, `backup`, `yank`, `pin`, `matrix`, `zen`) or open [▶ All Guides (F1)](jinrai://guide-open/help:guides).\n");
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
            for &cmd in pb.commands {
                assert!(
                    live_cmds.contains(cmd),
                    "Playbook {} references unknown slash command {}",
                    pb.id,
                    cmd
                );
            }
        }
        assert_eq!(
            control_tooltip("toggle-doc"),
            "Toggle Document view (Alt+D)"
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

        let sample = "/chart bar Product Revenue";
        assert_eq!(
            decode_guide_uri_component(&encode_guide_uri_component(sample)),
            sample
        );
    }
}
