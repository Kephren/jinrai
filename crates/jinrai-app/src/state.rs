use crate::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResizeKind {
    Sidebar,
    Prompt,
    Doc,
    ZenCompanion,
    ZenReference,
    Timeline,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ZenRefSource {
    /// File inside the attached Workspace (relative path).
    Workspace(String),
    /// External read-only file anywhere on disk (absolute path).
    External(PathBuf),
}

impl ZenRefSource {
    pub(crate) fn short_label(&self) -> String {
        match self {
            Self::Workspace(rel) => std::path::Path::new(rel)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(rel.as_str())
                .to_string(),
            Self::External(path) => path
                .file_name()
                .and_then(|n| n.to_str())
                .map(str::to_string)
                .unwrap_or_else(|| path.display().to_string()),
        }
    }

    pub(crate) fn display_path(&self) -> String {
        match self {
            Self::Workspace(rel) => rel.clone(),
            Self::External(path) => path.display().to_string(),
        }
    }

    pub(crate) fn workspace_rel(&self) -> Option<&str> {
        match self {
            Self::Workspace(rel) => Some(rel.as_str()),
            Self::External(_) => None,
        }
    }
}

#[derive(Clone)]
pub(crate) struct ZenReferenceTab {
    pub(crate) source: ZenRefSource,
    pub(crate) md_state: Entity<TextViewState>,
    pub(crate) raw_text: String,
    pub(crate) include_in_ai: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ActivePromptSource {
    #[default]
    Llm,
    User,
}

impl ActivePromptSource {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Llm => "llm",
            Self::User => "user",
        }
    }

    pub(crate) fn parse(s: Option<&str>) -> Self {
        match s.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
            Some("user") | Some("edited") => Self::User,
            _ => Self::Llm,
        }
    }

    pub(crate) fn badge_label(self) -> &'static str {
        match self {
            Self::Llm => "LLM",
            Self::User => "edited",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NegativePromptScope {
    Workflow,
    Session,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ZenCompanionTab {
    Assistant,
    WordWeb,
    Spark,
}

/// Single-source-of-truth priority owner for keyboard navigation (`↑`/`↓`/`←`/`→`/`Enter`/`Tab`/`Esc`)
/// whenever a transient popup, picker, or modal list is open—guaranteeing keys NEVER bleed through
/// to underlying editors or double-fire across capture layers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ActivePopover {
    Picker,
    CommandPalette,
    ActionRowDropdown,
    ArmedActionBar,
    HelpModal,
    GlobalSearch,
    Lexicon,
    SessionRename,
    HistoryPopup,
    PredictivePopup,
    SlashPopup,
    AiDrawerCompletions,
    AiDrawerSlash,
    ZenRedline,
    KoboSliders,
    KoboExport,
    KoboVisionReader,
}

/// A single parameter slot in the experimental Phase 1.4B Unified Hairline Action Row.
#[derive(Debug, Clone)]
pub(crate) struct ArmedActionParam {
    pub(crate) name: &'static str,
    pub(crate) kind: ParamKind,
    pub(crate) required: bool,
    pub(crate) hint: &'static str,
    /// `None` inherits the configured default (`✦`); `Some(v)` is an explicit override.
    pub(crate) value: Option<String>,
}

/// Active command armed in the Unified Hairline Action Row directly above Prompt.
#[derive(Debug, Clone)]
pub(crate) struct ArmedActionState {
    pub(crate) cmd: &'static str,
    pub(crate) label: String,
    pub(crate) takes_prompt_body: bool,
    pub(crate) body_on_newline: bool,
    pub(crate) params: Vec<ArmedActionParam>,
    /// Currently focused slot when navigating inside the cursor popover (`None` while typing in Prompt).
    pub(crate) focused_slot: Option<usize>,
    /// Whether the minimal arrowless parameter choice list is open for `focused_slot`.
    pub(crate) dropdown_open: bool,
    pub(crate) dropdown_items: Vec<String>,
    pub(crate) dropdown_idx: usize,
    pub(crate) dropdown_scroll: ScrollHandle,
    /// Live screen bounds of each horizontal parameter slot so clicking or opening any slot's
    /// vertical single-column dropdown anchors pixel-perfectly underneath that exact parameter.
    pub(crate) slot_bounds: Vec<Rc<Cell<Bounds<Pixels>>>>,
}

#[derive(Debug, Clone)]
pub(crate) struct WritingIssue {
    pub(crate) byte_range: std::ops::Range<usize>,
    pub(crate) message: String,
    pub(crate) rule_name: String,
    pub(crate) word: String,
    pub(crate) suggestions: Vec<String>,
    pub(crate) top_suggestion: Option<String>,
    pub(crate) is_spelling: bool,
    pub(crate) is_project_typo: bool,
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ApprovalTarget {
    WorkspaceFile,
    PromptDraft {
        selection: Option<std::ops::Range<usize>>,
        original_full: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DrawerTarget {
    PromptSelection,
    PromptDraft,
    ActiveDoc,
}

#[derive(Clone)]
pub(crate) struct PendingWsApproval {
    pub(crate) target: ApprovalTarget,
    pub(crate) rel_path: String,
    pub(crate) new_content: String,
    pub(crate) diff: DiffSummary,
    pub(crate) notes: Option<String>,
    pub(crate) workbook_write: Option<LoadedWorkbook>,
    pub(crate) focus_target: Option<String>,
    pub(crate) focus_line: Option<usize>,
    /// Word/phrase-level cherry-pickable redline for text & prompt draft approvals
    /// (every change starts `Accepted` so `Alt+Y` applies all in 1 step, while the user can
    /// toggle any individual change on/off before applying).
    pub(crate) redline: Option<EditorialRedline>,
}

impl PendingWsApproval {
    pub(crate) fn is_prompt_draft(&self) -> bool {
        matches!(self.target, ApprovalTarget::PromptDraft { .. })
    }

    pub(crate) fn build_initial_redline(
        rel_path: Option<String>,
        old: &str,
        new: &str,
    ) -> Option<EditorialRedline> {
        let mut rl = EditorialRedline::build(rel_path, old, new);
        if rl.change_count == 0 {
            return None;
        }
        for seg in &mut rl.segments {
            if let RedlineSegment::Change { decision, .. } = seg {
                *decision = RedlineDecision::Accepted;
            }
        }
        Some(rl)
    }

    pub(crate) fn redline_counts(&self) -> Option<(usize, usize)> {
        let rl = self.redline.as_ref()?;
        Some((rl.accepted_count(), rl.change_count))
    }

    pub(crate) fn effective_new_content(&self) -> String {
        if let Some(ref rl) = self.redline {
            rl.materialize()
        } else {
            self.new_content.clone()
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ZenRedlineState {
    pub(crate) redline: EditorialRedline,
    pub(crate) active_change: usize,
    pub(crate) scroll: ScrollHandle,
}

#[derive(Debug, Clone)]
pub(crate) enum WsWriteOutcome {
    QueuedForApproval {
        count: usize,
        primary_rel: String,
        added: usize,
        removed: usize,
    },
    AppliedYolo {
        files: Vec<(String, usize, usize)>,
    },
    NoChanges {
        rel_path: String,
    },
    Blocked(String),
    NoWorkspace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SessionSortBy {
    Recent,
    Name,
    Manual,
}


impl SessionSortBy {
    pub(crate) fn from_config_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "name" => Self::Name,
            "manual" => Self::Manual,
            _ => Self::Recent,
        }
    }

    pub(crate) fn as_config_str(self) -> &'static str {
        match self {
            Self::Recent => "recent",
            Self::Name => "name",
            Self::Manual => "manual",
        }
    }
}


#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HelpModalKind {
    Shortcuts,
    Vim,
    Lexicon,
    Commands,
    Guides,
    WhatsNew,
}

impl HelpModalKind {
    pub(crate) fn next(self) -> Self {
        match self {
            Self::Shortcuts => Self::Vim,
            Self::Vim => Self::Lexicon,
            Self::Lexicon => Self::Commands,
            Self::Commands => Self::Guides,
            Self::Guides => Self::WhatsNew,
            Self::WhatsNew => Self::Shortcuts,
        }
    }

    pub(crate) fn prev(self) -> Self {
        match self {
            Self::Shortcuts => Self::WhatsNew,
            Self::Vim => Self::Shortcuts,
            Self::Lexicon => Self::Vim,
            Self::Commands => Self::Lexicon,
            Self::Guides => Self::Commands,
            Self::WhatsNew => Self::Guides,
        }
    }
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ActiveSnippetEdit {
    Structured(String),
    LineRange {
        start_line: usize,
        end_line: usize,
    },
    MarkdownNode {
        path: String,
        byte_start: usize,
        byte_end: usize,
    },
    MarkdownProse {
        section_slug: Option<String>,
        para_range: Option<(usize, usize)>,
        sent_range: Option<(usize, usize)>,
        word_range: Option<(usize, usize)>,
        byte_start: usize,
        byte_end: usize,
    },
    Table(TableSnippetTarget),
}


impl ActiveSnippetEdit {
    pub(crate) fn display_label(&self, active_table: Option<&LoadedWorkbook>) -> String {
        match self {
            Self::Structured(path) => path.clone(),
            Self::LineRange {
                start_line,
                end_line,
            } => format!("lines {start_line}-{end_line}"),
            Self::MarkdownNode { path, .. } => path.clone(),
            Self::MarkdownProse {
                section_slug,
                para_range,
                sent_range,
                word_range,
                ..
            } => {
                let mut parts: Vec<String> = Vec::new();
                if let Some(slug) = section_slug {
                    parts.push(format!("section[{}]", slug.trim_start_matches('#')));
                }
                if let Some((a, b)) = *para_range {
                    if a == b {
                        parts.push(format!("paragraph[{a}]"));
                    } else {
                        parts.push(format!("paragraph[{a}..{b}]"));
                    }
                }
                if let Some((a, b)) = *sent_range {
                    if a == b {
                        parts.push(format!("sentence[{a}]"));
                    } else {
                        parts.push(format!("sentence[{a}..{b}]"));
                    }
                }
                if let Some((a, b)) = *word_range {
                    if a == b {
                        parts.push(format!("word[{a}]"));
                    } else {
                        parts.push(format!("word[{a}..{b}]"));
                    }
                }
                if parts.is_empty() {
                    "prose".to_string()
                } else {
                    parts.join(".")
                }
            }
            Self::Table(target) => active_table
                .map(|wb| target.display_label(wb))
                .unwrap_or_else(|| format!("{target:?}")),
        }
    }

    #[cfg(test)]
    pub(crate) fn as_structured_path(&self) -> Option<&str> {
        match self {
            Self::Structured(path) => Some(path.as_str()),
            _ => None,
        }
    }
}


/// Phase 14: Prompt-area interactive table editor state (Document Column stays copy-only preview).
#[derive(Debug, Clone)]
pub(crate) struct PromptTableEditor {
    pub(crate) rel_path: String,
    pub(crate) sheet_idx: usize,
    /// `None` = header row (when `has_header`), `Some(r)` = 0-based data row.
    pub(crate) active_row: Option<usize>,
    pub(crate) active_col: usize,
    /// True while typing inside the active cell bar; false = grid navigation mode.
    pub(crate) editing_cell: bool,
    pub(crate) original_sheet: TableSheet,
    pub(crate) undo_stack: Vec<TableSheet>,
    pub(crate) saved_prompt_height: f32,
}

impl PromptTableEditor {
    pub(crate) fn coord_label(&self, sheet: &TableSheet) -> String {
        let col_letter = excel_col_letter(self.active_col);
        let row_num = match self.active_row {
            None => 1,
            Some(r) => {
                if sheet.has_header {
                    r + 2
                } else {
                    r + 1
                }
            }
        };
        format!("{}!{col_letter}{row_num}", sheet.name)
    }
}


/// Destination mode for the upgraded `Ctrl+I` Unified Command & AI Popup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AiDrawerMode {
    /// Submits directly into the active Session chat stream (persisted in SQLite, visible in Results).
    Session,
    /// Ephemeral sidecar scratchpad inside the popup (doesn't clutter Session history; ideal in Zen mode).
    Scratchpad,
}


/// Phase 15 Region 1: Exclusive top modal/popup focus owner (at most ONE active at a time).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OverlayState {
    None,
    CommandPopup,
    Picker(PickerKind),
    Lexicon,
    GlobalSearch,
    FindBar,
    HelpModal,
    SettingsModal,
    ConfirmDelete,
}


/// Phase 15 Region 2: Bottom Prompt Workbench state (owns keyboard focus when OverlayState == None).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PromptWorkbenchState {
    Chat,
    MarkdownEditor,
    TableEditor,
    ZenEditor,
}


/// Phase 15 Region 3: Independent Document Column view state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DocumentViewState {
    Closed,
    Preview,
    ApprovalDiff,
}


/// In-memory unsaved draft preserved when switching files without saving or discarding.
#[derive(Debug, Clone)]
pub(crate) enum StashedDraft {
    Text {
        content: String,
        original: String,
        snippet: Option<ActiveSnippetEdit>,
    },
    Table {
        sheet_idx: usize,
        live_sheet: TableSheet,
        editor: PromptTableEditor,
    },
}


#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProvidersModalTab {
    Llm,
    ComfyUi,
    ComfyEdit,
    ComfyPose,
    ComfyInpaint,
    ComfyCutout,
    ComfyUpscale,
    Semantic,
}


#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum PickerKind {
    Session,
    Provider,
    ComfyBar,
    Model,
    ReasoningEffort,
    ProviderEditProfile,
    ProviderAddPreset,
    ProviderProtocol,
    ProviderTimeout,
    ComfyEditProfile,
    ComfyAddPreset,
    ComfyAuthMode,
    ComfyTimeout,
    WorkspaceDoc,
    ZenReferenceDoc,
    ComfyWorkflow,
    ComfyEditWorkflow,
    ComfyPoseWorkflow,
    ComfyInpaintWorkflow,
    ComfyOutpaintWorkflow,
    ComfyEraseWorkflow,
    ComfyCutoutWorkflow,
    ComfyUpscaleWorkflow,
    ComfyEditRes,
    ComfyUpscaleScale,
    ComfyAspect,
    PromptEditWorkflow,
    PromptEditRes,
    PromptPoseWorkflow,
    PromptPoseAspect,
    ComfySampler,
    ComfyScheduler,
    UiFont,
    MonoFont,
    DocFont,
    TableDelimiter,
    TableWriteQuotes,
    TableSheet,
    TableAxis,
    TableCell,
    StructuredPath,
    StructuredLevel(usize),
    PdfPage,
    HtmlSection,
    HtmlLevel(usize),
    WordSection,
    WordLevel(usize),
    DeckSlide,
    MarkdownSection,
    MarkdownLevel(usize),
    MarkdownPara,
    MarkdownSent,
    MarkdownWord,
    ExportDoc,
    DeckCompareA,
    DeckCompareB,
    TableChartType,
    TableChartX,
    TableChartY,
    DocHistorySnapshot,
    KoboBrushSize,
    KoboOutpaintAspect,
    KoboCropAspect,
    KoboCropApply,
    KoboGalleryScope,
    EditGalleryRef,
    PoseGalleryRef,
    VisionGalleryRef,
}


impl PickerKind {
    pub(crate) fn is_comfy_modal(self) -> bool {
        matches!(
            self,
            Self::ProviderEditProfile
                | Self::ProviderAddPreset
                | Self::ProviderProtocol
                | Self::ProviderTimeout
                | Self::ComfyEditProfile
                | Self::ComfyAddPreset
                | Self::ComfyAuthMode
                | Self::ComfyTimeout
        )
    }

    pub(crate) fn is_font_modal(self) -> bool {
        matches!(self, Self::UiFont | Self::MonoFont | Self::DocFont)
    }

    pub(crate) fn is_modal_picker(self) -> bool {
        self.is_comfy_modal() || self.is_font_modal()
    }

    pub(crate) fn opens_above(self) -> bool {
        matches!(
            self,
            Self::Session
                | Self::PromptEditWorkflow
                | Self::PromptEditRes
                | Self::PromptPoseWorkflow
                | Self::PromptPoseAspect
        )
    }

    pub(crate) fn search_placeholder(self) -> &'static str {
        match self {
            Self::Session => "Filter sessions…",
            Self::Provider => "Filter LLM providers…",
            Self::ComfyBar => "Filter ComfyUI servers…",
            Self::ProviderEditProfile => "Filter configured providers…",
            Self::ProviderAddPreset => "Search provider presets (OpenAI, Claude, Gemini, Groq…)",
            Self::ProviderProtocol => "Filter API protocol…",
            Self::ProviderTimeout => "Choose preset or type seconds (e.g. 45, 0 = Unlimited)…",
            Self::ComfyEditProfile => "Filter ComfyUI servers…",
            Self::ComfyAddPreset => "Search ComfyUI presets (Local, LAN, Tailscale, Remote…)",
            Self::ComfyAuthMode => "Filter ComfyUI auth method…",
            Self::ComfyTimeout => "Choose preset or type seconds (e.g. 900, 0 = Unlimited)…",
            Self::Model => "Filter models…",
            Self::ReasoningEffort => "Filter reasoning effort (Auto, Low, Medium, High, Max)…",
            Self::WorkspaceDoc => "Filter workspace files…",
            Self::ZenReferenceDoc => "Filter reference docs (Preview, Workspace, External)…",
            Self::ComfyWorkflow => "Filter Create workflows…",
            Self::ComfyEditWorkflow => "Filter Image Edit workflows…",
            Self::ComfyPoseWorkflow => "Filter Image Pose workflows…",
            Self::ComfyInpaintWorkflow => "Filter Inpaint workflows (Qwen 2.1 Edit / SDXL Inpaint)…",
            Self::ComfyOutpaintWorkflow => "Filter Outpaint workflows…",
            Self::ComfyEraseWorkflow => "Filter Erase Object workflows…",
            Self::ComfyCutoutWorkflow => "Filter Image Cutout workflows…",
            Self::ComfyUpscaleWorkflow => "Filter Image Upscale workflows…",
            Self::ComfyEditRes => "Filter edit resolutions…",
            Self::ComfyUpscaleScale => "Filter upscale factors…",
            Self::ComfyAspect => "Filter aspect ratios…",
            Self::PromptEditWorkflow => "Override Edit workflow for this image…",
            Self::PromptEditRes => "Override Edit resolution for this image…",
            Self::PromptPoseWorkflow => "Override Pose workflow for this subject…",
            Self::PromptPoseAspect => "Override Pose aspect ratio for this subject…",
            Self::ComfySampler => "Filter samplers…",
            Self::ComfyScheduler => "Filter schedulers…",
            Self::UiFont => "Filter UI fonts…",
            Self::MonoFont => "Filter monospace / prompt fonts…",
            Self::DocFont => "Filter document / prose fonts…",
            Self::TableDelimiter => "Filter or type any single delimiter…",
            Self::TableWriteQuotes => "Filter quote-on-write policy…",
            Self::TableSheet => "Filter worksheets…",
            Self::TableAxis => "Filter columns or rows (column[…], row[…])…",
            Self::TableCell => "Jump to cell along active row or column…",
            Self::StructuredPath => "Jump to key, path, tag, or line…",
            Self::StructuredLevel(0) => "Filter top-level keys…",
            Self::StructuredLevel(_) => "Filter sibling nodes at this level…",
            Self::PdfPage => "Jump to PDF page…",
            Self::HtmlSection => "Jump to HTML section…",
            Self::HtmlLevel(0) => "Filter top-level HTML headings…",
            Self::HtmlLevel(_) => "Filter HTML subheadings at this level…",
            Self::WordSection => "Jump to Word / ODT section…",
            Self::WordLevel(0) => "Filter top-level document headings…",
            Self::WordLevel(_) => "Filter document subheadings at this level…",
            Self::DeckSlide => "Jump to slide…",
            Self::MarkdownSection => "Jump to Markdown heading…",
            Self::MarkdownLevel(0) => "Filter top-level headings…",
            Self::MarkdownLevel(_) => "Filter subheadings at this level…",
            Self::MarkdownPara => "Jump to paragraph (paragraph[N])…",
            Self::MarkdownSent => "Jump to sentence (sentence[N])…",
            Self::MarkdownWord => "Jump to word (word[N])…",
            Self::ExportDoc => "Filter export format or preset…",
            Self::DeckCompareA => "Pick render for slot A (name, #, or workflow)…",
            Self::DeckCompareB => "Pick render for slot B (name, #, or workflow)…",
            Self::TableChartType => "Choose chart type (Bar, Line, Area, Pie, Scatter)…",
            Self::TableChartX => "Pick X-axis / category column…",
            Self::TableChartY => "Pick Y-axis numeric column…",
            Self::DocHistorySnapshot => "Filter .jinrai-backups/ snapshots…",
            Self::KoboBrushSize => "Pick brush diameter (px)…",
            Self::KoboOutpaintAspect => "Expand canvas to aspect ratio…",
            Self::KoboCropAspect => "Lock crop aspect ratio…",
            Self::KoboCropApply => "Apply crop action…",
            Self::KoboGalleryScope => "Switch Gallery scope (Session, Favorites, All, Trash)…",
            Self::EditGalleryRef => "Search Gallery to add Edit reference (<image1>–<image4>)…",
            Self::PoseGalleryRef => "Search Gallery to add Pose reference (up to 4)…",
            Self::VisionGalleryRef => "Search Gallery to attach image for Vision chat…",
        }
    }

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Session => "Sessions",
            Self::Provider => "LLM Provider",
            Self::ComfyBar => "ComfyUI Server",
            Self::ProviderEditProfile => "Configured Providers",
            Self::ProviderAddPreset => "Add Provider Preset",
            Self::ProviderProtocol => "API Protocol",
            Self::ProviderTimeout => "Request & Stream Timeout",
            Self::ComfyEditProfile => "ComfyUI Servers",
            Self::ComfyAddPreset => "Add ComfyUI Preset",
            Self::ComfyAuthMode => "ComfyUI Authentication",
            Self::ComfyTimeout => "Render & Request Timeout",
            Self::Model => "Models",
            Self::ReasoningEffort => "Reasoning Effort",
            Self::WorkspaceDoc => "Workspace Files",
            Self::ZenReferenceDoc => "Reference Document",
            Self::ComfyWorkflow => "Image Create Workflow",
            Self::ComfyEditWorkflow => "Image Edit Workflow",
            Self::ComfyPoseWorkflow => "Image Pose Workflow",
            Self::ComfyInpaintWorkflow => "Inpaint Workflow (Targeted Edit / Replace)",
            Self::ComfyOutpaintWorkflow => "Outpaint Workflow",
            Self::ComfyEraseWorkflow => "Erase Object Workflow",
            Self::ComfyCutoutWorkflow => "Image Cutout Workflow",
            Self::ComfyUpscaleWorkflow => "Image Upscale Workflow",
            Self::ComfyEditRes => "Edit Resolution",
            Self::ComfyUpscaleScale => "Upscale Scale",
            Self::ComfyAspect => "Aspect Ratio",
            Self::PromptEditWorkflow => "Edit Workflow Override",
            Self::PromptEditRes => "Edit Resolution Override",
            Self::PromptPoseWorkflow => "Pose Workflow Override",
            Self::PromptPoseAspect => "Pose Aspect Ratio Override",
            Self::ComfySampler => "Sampler",
            Self::ComfyScheduler => "Scheduler",
            Self::UiFont => "UI Font",
            Self::MonoFont => "Prompt / Mono Font",
            Self::DocFont => "Document / Prose Font",
            Self::TableDelimiter => "Delimiter",
            Self::TableWriteQuotes => "Quote on Write",
            Self::TableSheet => "Worksheets",
            Self::TableAxis => "Columns & Rows",
            Self::TableCell => "Cells",
            Self::StructuredPath => "Structural Outline",
            Self::StructuredLevel(0) => "Top-Level Keys",
            Self::StructuredLevel(_) => "Level Nodes",
            Self::PdfPage => "PDF Pages",
            Self::HtmlSection => "HTML Sections",
            Self::HtmlLevel(0) => "Top Headings",
            Self::HtmlLevel(_) => "Subheadings",
            Self::WordSection => "Document Sections",
            Self::WordLevel(0) => "Top Headings",
            Self::WordLevel(_) => "Subheadings",
            Self::DeckSlide => "Slides",
            Self::MarkdownSection => "Markdown Sections",
            Self::MarkdownLevel(0) => "Top Headings",
            Self::MarkdownLevel(_) => "Subheadings",
            Self::MarkdownPara => "Paragraphs",
            Self::MarkdownSent => "Sentences",
            Self::MarkdownWord => "Words",
            Self::ExportDoc => "Export Document",
            Self::DeckCompareA => "Compare Slot A",
            Self::DeckCompareB => "Compare Slot B",
            Self::TableChartType => "Chart Type",
            Self::TableChartX => "X Column",
            Self::TableChartY => "Y Column",
            Self::DocHistorySnapshot => "Backup Snapshots",
            Self::KoboBrushSize => "Brush Size",
            Self::KoboOutpaintAspect => "Outpaint Aspect",
            Self::KoboCropAspect => "Crop Aspect",
            Self::KoboCropApply => "Apply Crop",
            Self::KoboGalleryScope => "Gallery Scope",
            Self::EditGalleryRef => "Add from Gallery (Edit)",
            Self::PoseGalleryRef => "Add from Gallery (Pose)",
            Self::VisionGalleryRef => "Add from Gallery (Vision)",
        }
    }

    pub(crate) fn min_popup_width(self) -> f32 {
        match self {
            Self::Session => 260.0,
            Self::Provider => 260.0,
            Self::ComfyBar => 280.0,
            Self::ProviderEditProfile => 320.0,
            Self::ProviderAddPreset => 320.0,
            Self::ProviderProtocol => 260.0,
            Self::ProviderTimeout => 240.0,
            Self::ComfyEditProfile => 320.0,
            Self::ComfyAddPreset => 320.0,
            Self::ComfyAuthMode => 240.0,
            Self::ComfyTimeout => 240.0,
            Self::Model => 320.0,
            Self::ReasoningEffort => 220.0,
            Self::WorkspaceDoc => 300.0,
            Self::ZenReferenceDoc => 320.0,
            Self::ComfyWorkflow
            | Self::ComfyEditWorkflow
            | Self::ComfyPoseWorkflow
            | Self::ComfyInpaintWorkflow
            | Self::ComfyOutpaintWorkflow
            | Self::ComfyEraseWorkflow
            | Self::ComfyCutoutWorkflow
            | Self::ComfyUpscaleWorkflow
            | Self::ComfyAspect
            | Self::PromptEditWorkflow
            | Self::PromptPoseWorkflow
            | Self::PromptPoseAspect => 320.0,
            Self::ComfyEditRes | Self::ComfyUpscaleScale | Self::PromptEditRes => 220.0,
            Self::ComfySampler | Self::ComfyScheduler => 240.0,
            Self::UiFont | Self::MonoFont | Self::DocFont => 320.0,
            Self::TableDelimiter => 220.0,
            Self::TableWriteQuotes => 170.0,
            Self::TableSheet => 220.0,
            Self::TableAxis => 300.0,
            Self::TableCell => 300.0,
            Self::StructuredPath => 360.0,
            Self::StructuredLevel(_) => 300.0,
            Self::PdfPage => 320.0,
            Self::HtmlSection => 320.0,
            Self::HtmlLevel(_) => 300.0,
            Self::WordSection => 340.0,
            Self::WordLevel(_) => 300.0,
            Self::DeckSlide => 340.0,
            Self::MarkdownSection => 340.0,
            Self::MarkdownLevel(_) => 300.0,
            Self::MarkdownPara | Self::MarkdownSent | Self::MarkdownWord => 340.0,
            Self::ExportDoc => 320.0,
            Self::DeckCompareA | Self::DeckCompareB => 320.0,
            Self::TableChartType => 170.0,
            Self::TableChartX | Self::TableChartY => 220.0,
            Self::DocHistorySnapshot => 360.0,
            Self::KoboBrushSize => 140.0,
            Self::KoboOutpaintAspect => 160.0,
            Self::KoboCropAspect => 160.0,
            Self::KoboCropApply => 220.0,
            Self::KoboGalleryScope => 190.0,
            Self::EditGalleryRef | Self::PoseGalleryRef | Self::VisionGalleryRef => 360.0,
        }
    }

    pub(crate) fn tooltip(self) -> &'static str {
        match self {
            Self::Session => "Switch active session (Alt+S • Ctrl+Shift+[ / ])",
            Self::Provider => "Select active LLM provider (configure in Providers: Alt+A)",
            Self::ComfyBar => "Select active ComfyUI server (configure in ComfyUI: Alt+G)",
            Self::ProviderEditProfile => "Choose a configured LLM provider profile to edit",
            Self::ProviderAddPreset => "Add a new LLM provider from built-in presets",
            Self::ProviderProtocol => "Select wire API protocol for this LLM provider",
            Self::ProviderTimeout => "Select per-chunk stream & request timeout (or type custom seconds)",
            Self::ComfyEditProfile => "Choose a configured ComfyUI server profile to edit",
            Self::ComfyAddPreset => "Add a new ComfyUI server from built-in presets",
            Self::ComfyAuthMode => "Select authentication method for this ComfyUI server",
            Self::ComfyTimeout => "Select render & HTTP request timeout (or type custom seconds)",
            Self::Model => "Select active LLM model (Alt+M • F5 refreshes list)",
            Self::ReasoningEffort => "Reasoning effort for thinking models (per session: Auto ✦ / Low / Medium / High / Max)",
            Self::WorkspaceDoc => "Switch active Workspace file (Ctrl+P • Alt+←/→ cycles files)",
            Self::ZenReferenceDoc => "Pick read-only Reference document or current Preview (Alt+Shift+P)",
            Self::ComfyWorkflow => "Select ComfyUI Image Create workflow",
            Self::ComfyEditWorkflow => "Select ComfyUI Image Edit workflow",
            Self::ComfyPoseWorkflow => "Select ComfyUI Image Pose workflow",
            Self::ComfyInpaintWorkflow => "Select Inpaint workflow (Masked Qwen 2.1 Edit or Uncensored SDXL Inpaint)",
            Self::ComfyOutpaintWorkflow => "Select ComfyUI Outpaint workflow",
            Self::ComfyEraseWorkflow => "Select ComfyUI Erase Object workflow",
            Self::ComfyCutoutWorkflow => "Select ComfyUI Image Cutout workflow",
            Self::ComfyUpscaleWorkflow => "Select ComfyUI Image Upscale workflow",
            Self::ComfyEditRes => "Select Image Edit resolution override (✦ uses workflow default)",
            Self::ComfyUpscaleScale => "Select Image Upscale multiplier override (✦ uses workflow default)",
            Self::ComfyAspect => "Select output image aspect ratio",
            Self::PromptEditWorkflow => "Temporary Edit workflow override for this staged image\n(✦ inherits top bar default without changing saved settings)",
            Self::PromptEditRes => "Temporary Edit resolution override for this staged image\n(✦ inherits top bar default without changing saved settings)",
            Self::PromptPoseWorkflow => "Temporary Pose workflow override for this staged subject\n(✦ inherits top bar default without changing saved settings)",
            Self::PromptPoseAspect => "Temporary Pose aspect ratio override for this staged subject\n(✦ inherits top bar default without changing saved settings)",
            Self::ComfySampler => "Select diffusion sampler override (Auto uses workflow default)",
            Self::ComfyScheduler => "Select diffusion scheduler override (Auto uses workflow default)",
            Self::UiFont => "Choose font family for all UI chrome, buttons & menus",
            Self::MonoFont => "Choose monospace font family for Prompt & code blocks",
            Self::DocFont => "Choose font family for Document prose & Results",
            Self::TableDelimiter => "Change CSV/TSV column delimiter character",
            Self::TableWriteQuotes => "Control quoting behavior when saving delimited tables",
            Self::TableSheet => "Switch active spreadsheet worksheet (Alt+←/→)",
            Self::TableAxis => "Switch active column or row in this worksheet (Alt+←/→)",
            Self::TableCell => "Switch active cell along this row or column (Alt+←/→)",
            Self::StructuredPath => "Jump to structured key, tag, or node (Alt+←/→/↑/↓ • /go)",
            Self::StructuredLevel(_) => "Switch sibling node at this level (Alt+←/→)",
            Self::PdfPage => "Jump to PDF page (Alt+←/→ • /go)",
            Self::HtmlSection => "Jump to HTML heading or section (Alt+←/→ • /go)",
            Self::HtmlLevel(_) => "Switch HTML heading at this level (Alt+←/→)",
            Self::WordSection => "Jump to Word / ODT heading or section (Alt+←/→ • /go)",
            Self::WordLevel(_) => "Switch document heading at this level (Alt+←/→)",
            Self::DeckSlide => "Jump to presentation slide (Alt+←/→ • /go)",
            Self::MarkdownSection => "Jump to Markdown heading (Alt+←/→ • /go)",
            Self::MarkdownLevel(_) => "Switch Markdown heading at this level (Alt+←/→)",
            Self::MarkdownPara => "Switch paragraph at this level (Alt+←/→ • Alt+↓ for sentences)",
            Self::MarkdownSent => "Switch sentence in this paragraph (Alt+←/→ • Alt+↓ for words)",
            Self::MarkdownWord => "Switch word in this sentence (Alt+←/→ • Alt+↑ for sentences)",
            Self::ExportDoc => "Export active document (DOCX / CSV / Excel / PDF / HTML — /export)",
            Self::DeckCompareA => "Select render image for Compare slot A",
            Self::DeckCompareB => "Select render image for Compare slot B",
            Self::TableChartType => "Select chart type (Bar, Line, Area, Pie, Scatter — /chart)",
            Self::TableChartX => "Select X-axis / category column for chart",
            Self::TableChartY => "Select Y-axis value column for chart",
            Self::DocHistorySnapshot => "Choose a .jinrai-backups/ snapshot to diff & restore (/history)",
            Self::KoboBrushSize => "Mask brush / eraser diameter in source image pixels",
            Self::KoboOutpaintAspect => "Expand canvas automatically to target aspect ratio (or drag any edge)",
            Self::KoboCropAspect => "Lock crop frame aspect ratio (Free, 16:9, 4:3, 1:1, 3:2, 9:16)",
            Self::KoboCropApply => "Save non-destructive crop, Crop & Edit, Crop & Upscale, or Copy Cropped Image",
            Self::KoboGalleryScope => "Switch Kōbō Gallery view: Session, Favorites, All Galleries, or Trash",
            Self::EditGalleryRef => "Pick an image from the Session Gallery to add as an Edit reference (<image1>–<image4>)",
            Self::PoseGalleryRef => "Pick an image from the Session Gallery to add as a Pose reference (up to 4)",
            Self::VisionGalleryRef => "Pick an image from the Session Gallery to attach to Vision chat",
        }
    }
}


#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ValidatorRepairKind {
    StructuredSplice,
    TablePatch,
}


impl ValidatorRepairKind {
    pub(crate) fn block_tag(self) -> &'static str {
        match self {
            Self::StructuredSplice => "jinrai-splice",
            Self::TablePatch => "jinrai-table",
        }
    }
}


#[derive(Debug, Clone)]
pub(crate) struct PendingValidatorRepair {
    pub(crate) turn_id: String,
    pub(crate) rel_path: String,
    pub(crate) target: Option<String>,
    pub(crate) kind: ValidatorRepairKind,
    pub(crate) error_msg: String,
    pub(crate) failed_block: String,
    pub(crate) user_prompt: Option<String>,
    pub(crate) live_context: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ModelBarMode {
    Llm,
    /// ComfyUI Image Generator (Create workflows).
    Comfy,
    /// ComfyUI Image Editor (Edit / Img2Img workflows).
    ComfyEdit,
    /// ComfyUI Image Pose (Subject-preserving `{SUBJECT}` workflows).
    ComfyPose,
    /// ComfyUI Image Inpaint & Outpaint (Masked fill / expand workflows).
    ComfyInpaint,
    /// ComfyUI Image Cutout (Transparent RGBA PNG background removal workflows).
    ComfyCutout,
    /// ComfyUI Image Upscaler (Upscale workflows).
    ComfyUpscale,
}

impl ModelBarMode {
    pub(crate) fn is_comfy(self) -> bool {
        !matches!(self, Self::Llm)
    }

    pub(crate) fn short_label(self) -> &'static str {
        match self {
            Self::Llm => "Chat",
            Self::Comfy => "Create",
            Self::ComfyEdit => "Edit",
            Self::ComfyPose => "Pose",
            Self::ComfyInpaint => "Inpaint",
            Self::ComfyCutout => "Cutout",
            Self::ComfyUpscale => "Upscale",
        }
    }

    pub(crate) fn next(self) -> Self {
        match self {
            Self::Llm => Self::Comfy,
            Self::Comfy => Self::ComfyEdit,
            Self::ComfyEdit => Self::ComfyPose,
            Self::ComfyPose => Self::ComfyInpaint,
            Self::ComfyInpaint => Self::ComfyCutout,
            Self::ComfyCutout => Self::ComfyUpscale,
            Self::ComfyUpscale => Self::Llm,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TimelineFilter {
    All,
    Renders,
    Prompts,
    Files,
    Queue,
}

impl TimelineFilter {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Renders => "Renders",
            Self::Prompts => "Prompts",
            Self::Files => "Files",
            Self::Queue => "Queue",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MaximizedPane {
    Results,
    Deck,
    Document,
    Prompt,
    ZenCompanion,
    ZenReference,
    Timeline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ActivePane {
    #[default]
    Prompt,
    Results,
    Document,
    Deck,
    Timeline,
    Sidebar,
    ZenCompanion,
    ZenReference,
}

pub(crate) struct LayoutState {
    pub(crate) sidebar_open: bool,
    pub(crate) doc_col_open: bool,
    pub(crate) collage_mode: bool,
    pub(crate) dark_mode: bool,
    pub(crate) model_bar_mode: ModelBarMode,
    /// Top-bar mode active right before staging an image into Edit or Pose, restored when dismissed.
    pub(crate) pre_staged_bar_mode: Option<ModelBarMode>,
    pub(crate) sidebar_width: f32,
    pub(crate) doc_width: f32,
    pub(crate) prompt_height: f32,
    pub(crate) active_resize: Option<(ResizeKind, Point<Pixels>, f32)>,
    pub(crate) maximized_pane: Option<MaximizedPane>,
    pub(crate) active_pane: ActivePane,
    pub(crate) results_focus: FocusHandle,
    pub(crate) doc_focus: FocusHandle,
    pub(crate) sidebar_focus: FocusHandle,
    pub(crate) zen_ref_focus: FocusHandle,
    pub(crate) workspace_body_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub(crate) zen_body_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub(crate) zen_mode: bool,
    pub(crate) kobo_mode: bool,
    pub(crate) zen_preview_open: bool,
    pub(crate) zen_auto_opened_doc: bool,
    pub(crate) zen_companion_width: f32,
    pub(crate) zen_ref_width: f32,
    pub(crate) timeline_open: bool,
    pub(crate) timeline_height: f32,
    pub(crate) timeline_filter: TimelineFilter,
    pub(crate) timeline_scroll: ScrollHandle,
    pub(crate) sidebar_scroll: ScrollHandle,
    pub(crate) timeline_scroll_to_end: Rc<Cell<bool>>,
    pub(crate) timeline_focus: FocusHandle,
    pub(crate) timeline_selected_key: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum GlobalSearchScope {
    #[default]
    All,
    Guides,
    Workspace,
    Sessions,
    Meta,
}

impl GlobalSearchScope {
    pub(crate) const ALL: [Self; 5] = [
        Self::All,
        Self::Guides,
        Self::Workspace,
        Self::Sessions,
        Self::Meta,
    ];

    pub(crate) fn id_suffix(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Guides => "guides",
            Self::Workspace => "workspace",
            Self::Sessions => "sessions",
            Self::Meta => "meta",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Guides => "Guides",
            Self::Workspace => "Workspace",
            Self::Sessions => "Sessions",
            Self::Meta => "Meta",
        }
    }

    pub(crate) fn next(self) -> Self {
        match self {
            Self::All => Self::Guides,
            Self::Guides => Self::Workspace,
            Self::Workspace => Self::Sessions,
            Self::Sessions => Self::Meta,
            Self::Meta => Self::All,
        }
    }

    pub(crate) fn prev(self) -> Self {
        match self {
            Self::All => Self::Meta,
            Self::Guides => Self::All,
            Self::Workspace => Self::Guides,
            Self::Sessions => Self::Workspace,
            Self::Meta => Self::Sessions,
        }
    }
}

pub(crate) struct ResultsState {
    pub(crate) markdown_formatted: bool,
    pub(crate) brief_mode: bool,
    pub(crate) images_enabled: bool,
    pub(crate) scroll: ScrollHandle,
    pub(crate) autoscroll: bool,
    pub(crate) last_metrics: Rc<Cell<(f32, f32)>>,
    pub(crate) md_images: Entity<TextViewState>,
    pub(crate) md_links: Entity<TextViewState>,
    pub(crate) raw_state: Entity<TextareaState>,
    pub(crate) images_dirty: bool,
    pub(crate) links_dirty: bool,
    pub(crate) raw_dirty: bool,
    pub(crate) find_bar_open: bool,
    pub(crate) find_regex: bool,
    pub(crate) find_case: bool,
    pub(crate) find_match_count: usize,
    pub(crate) find_error: Option<SharedString>,
    pub(crate) find_input: Entity<InputState>,
    pub(crate) global_search_open: bool,
    pub(crate) global_search_scope: GlobalSearchScope,
    /// Per-scope match counts `[guides, workspace_fts, sessions, meta]` for live tab badges.
    pub(crate) global_search_scope_counts: [usize; 4],
    pub(crate) global_search_sort_newest: bool,
    pub(crate) global_search_hits: Vec<SearchHit>,
    pub(crate) global_search_ws_hits: Vec<WorkspaceSearchHit>,
    pub(crate) global_search_ws_semantic_hits: Vec<(WorkspaceSearchHit, f32)>,
    pub(crate) global_search_guide_hits: Vec<GuideSearchHit>,
    pub(crate) global_search_selected_idx: usize,
    pub(crate) global_search_scroll: ScrollHandle,
    pub(crate) global_search_input: Entity<InputState>,
    pub(crate) global_search_debounce_seq: u64,
    pub(crate) thinking_overrides: HashMap<String, bool>,
    pub(crate) error_details_expanded: std::collections::HashSet<String>,
    pub(crate) render_prompt_expanded: std::collections::HashSet<String>,
    pub(crate) edit_blocks_expanded: std::collections::HashSet<String>,
    pub(crate) pending_validator_repairs: HashMap<String, PendingValidatorRepair>,
    /// Phase 1.2: Validated LLM `jinrai-action` commands awaiting 1-click user confirmation
    /// (e.g. file-writing `/export`, `/moodboard`) or recently suggested by the assistant.
    pub(crate) pending_llm_actions: Vec<ValidatedLlmAction>,
    pub(crate) turn_actions_popover: Option<String>,
    pub(crate) cached_transcript_raw: String,
    pub(crate) cached_static_prefix_sig: u64,
    pub(crate) cached_static_prefix_md: String,
    pub(crate) streaming_flush_scheduled: bool,
}

/// Persistent interactive hover card target for either a Grammar/Style note or a Spelling typo
/// in the Prompt / Zen editor.
#[derive(Debug, Clone)]
pub(crate) enum EditorHoverIssue {
    Grammar {
        issue_idx: usize,
        byte_range: std::ops::Range<usize>,
        rule_name: String,
        anchor_bounds: Bounds<Pixels>,
    },
    Spelling {
        byte_range: std::ops::Range<usize>,
        word: String,
        suggestions: Vec<String>,
        anchor_bounds: Bounds<Pixels>,
    },
}

impl EditorHoverIssue {
    pub(crate) fn anchor_bounds(&self) -> Bounds<Pixels> {
        match self {
            Self::Grammar { anchor_bounds, .. } | Self::Spelling { anchor_bounds, .. } => {
                *anchor_bounds
            }
        }
    }

    pub(crate) fn same_target(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Grammar {
                    byte_range: a,
                    rule_name: ra,
                    ..
                },
                Self::Grammar {
                    byte_range: b,
                    rule_name: rb,
                    ..
                },
            ) => a == b && ra == rb,
            (
                Self::Spelling {
                    byte_range: a,
                    word: wa,
                    ..
                },
                Self::Spelling {
                    byte_range: b,
                    word: wb,
                    ..
                },
            ) => a == b && wa == wb,
            _ => false,
        }
    }
}

/// Tracks the most recent inline safe auto-correct so a single immediate `Backspace` reverts it
/// back to the exact original word without deleting it (#17).
#[derive(Debug, Clone)]
pub(crate) struct LastAutocorrect {
    pub(crate) word_start: usize,
    pub(crate) corrected_end: usize,
    pub(crate) trigger_len: usize,
    pub(crate) original: String,
    pub(crate) corrected: String,
    pub(crate) cursor_after: usize,
}

pub(crate) struct PromptState {
    pub(crate) input: Entity<EditorState>,
    pub(crate) history: Vec<String>,
    pub(crate) history_cursor: Option<usize>,
    pub(crate) history_saved_draft: String,
    pub(crate) history_popup_open: bool,
    pub(crate) history_search_input: Entity<InputState>,
    pub(crate) history_matches: Vec<String>,
    pub(crate) history_selected_idx: usize,
    pub(crate) history_scroll: ScrollHandle,
    pub(crate) history_size: (f32, f32),
    pub(crate) slash_matches: Vec<&'static SlashCommandSpec>,
    pub(crate) slash_selected_idx: usize,
    pub(crate) slash_scroll: ScrollHandle,
    pub(crate) predictive_popup_open: bool,
    pub(crate) predictive_items: Vec<CompletionItem>,
    pub(crate) predictive_selected_idx: usize,
    pub(crate) predictive_scroll: ScrollHandle,
    pub(crate) predictive_size: (f32, f32),
    pub(crate) ghost_suggestion: Option<CompletionItem>,
    pub(crate) session_vocab: Vec<String>,
    pub(crate) cached_workspace_docs: Vec<String>,
    pub(crate) cached_doc_structures: Vec<String>,
    pub(crate) cached_file_structures: HashMap<String, Vec<String>>,
    pub(crate) cached_comfy_images: Vec<String>,
    pub(crate) session_images: Vec<SessionImageDescriptor>,
    pub(crate) spell_enabled: bool,
    pub(crate) spell_checker: Arc<Mutex<JinraiSpellChecker>>,
    pub(crate) spell_decorations: TextDecorationCollection,
    pub(crate) grammar_decorations: TextDecorationCollection,
    pub(crate) last_underline_count: usize,
    pub(crate) last_underline_text: String,
    pub(crate) last_underline_cursor: usize,
    pub(crate) last_personal_word_count: usize,
    pub(crate) last_spell_ranges: Vec<std::ops::Range<usize>>,
    pub(crate) last_grammar_ranges: Vec<(std::ops::Range<usize>, GrammarSeverity)>,
    pub(crate) last_underline_dark_mode: bool,
    pub(crate) editor_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub(crate) doc_preview_debounce_seq: u64,
    pub(crate) grammar_enabled: bool,
    pub(crate) grammar_mode: GrammarMode,
    pub(crate) grammar_dialect: GrammarDialect,
    pub(crate) grammar_ignored_rules: Vec<String>,
    pub(crate) grammar_issues: Vec<GrammarIssue>,
    pub(crate) grammar_issues_shared: Arc<Mutex<Vec<GrammarIssue>>>,
    pub(crate) grammar_checker: Arc<Mutex<JinraiGrammarChecker>>,
    pub(crate) grammar_debounce_seq: u64,
    pub(crate) grammar_nav_idx: usize,
    pub(crate) grammar_hover: Option<EditorHoverIssue>,
    pub(crate) grammar_hover_card_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub(crate) grammar_hover_leave_seq: u64,
    /// #17 Opt-in inline safe auto-correct (undoable on Backspace).
    pub(crate) autocorrect_enabled: bool,
    pub(crate) last_autocorrect: Option<LastAutocorrect>,
    pub(crate) pending_autocorrect: Option<AutocorrectEdit>,
    pub(crate) suppress_next_autocorrect: bool,
    pub(crate) last_observed_prompt_text: String,
    /// #14 Shared local SQLite personal typo pairs (`from_lower -> (best_to, count)`):
    /// `count >= 1` promotes to spellcheck #1; `count >= 3` graduates to safe auto-correct.
    pub(crate) learned_typo_pairs: Arc<Mutex<HashMap<String, (String, usize)>>>,
    /// #2 Cross-workspace variant baseline for style consistency linting.
    pub(crate) workspace_style_baseline: Option<WorkspaceStyleBaseline>,
    /// Phase 1.1A #3: Parsed live `style-guide.md` rules (banned words, POV, tense, dialect).
    pub(crate) style_guide_rules: Option<StyleGuideRules>,
    /// Phase 1.1A #15: Compact keyboard-first Triage Walk Bar (`F8` / `Shift+F8` / `]s` / `[s`).
    pub(crate) triage_open: bool,
    pub(crate) triage_focused: bool,
    pub(crate) triage_idx: usize,
    pub(crate) triage_focus: FocusHandle,
    /// Phase 1.1A #18: Instant 0-tk Pre-Flight Proofread Checklist strip (`/preflight`).
    pub(crate) preflight_open: bool,
    pub(crate) preflight_report: Option<PreflightReport>,
    pub(crate) preflight_target_is_prompt: bool,
    /// Phase 1.2: Live IDE-style typed signature help for the slash command under cursor.
    pub(crate) active_signature_help: Option<ActiveSignatureHelp>,
    /// Phase 1.4B: Cursor-anchored `Ctrl+K` / whitespace-`Ctrl+Space` Command & Parameter Popover.
    pub(crate) command_palette_open: bool,
    pub(crate) command_palette_browse_all: bool,
    pub(crate) command_palette_opened_by_slash: bool,
    pub(crate) command_palette_in_params: bool,
    /// Frozen on open: `(anchor_point, max_body_height_px, open_below_cursor)` so typing/filtering
    /// never causes the popover or its input bar to jump around.
    pub(crate) command_palette_anchor: Option<(Point<Pixels>, f32, bool)>,
    pub(crate) command_palette_input: Entity<InputState>,
    pub(crate) command_palette_matches: Vec<&'static SlashCommandSpec>,
    pub(crate) command_palette_idx: usize,
    pub(crate) command_palette_scroll: ScrollHandle,
    /// Armed command parameters (edited inside the cursor popover; tiny badge next to Send).
    pub(crate) armed_action: Option<ArmedActionState>,
    pub(crate) armed_action_focus: FocusHandle,
    pub(crate) armed_action_dropdown_input: Entity<InputState>,
    pub(crate) vim_enabled: bool,
    pub(crate) vim: VimEngine,
    pub(crate) vim_cmd_input: Entity<InputState>,
    pub(crate) vim_cmd_tab_seed: Option<String>,
    pub(crate) vim_cmd_tab_matches: Vec<String>,
    pub(crate) vim_cmd_tab_idx: usize,
    pub(crate) vim_cmd_tab_applying: bool,
    pub(crate) vim_undo_stack: Vec<(String, usize)>,
    pub(crate) vim_redo_stack: Vec<(String, usize)>,
    pub(crate) editing_turn: Option<(String, i64, usize)>,
    pub(crate) in_place_streaming_turn_id: Option<String>,
    pub(crate) edit_saved_draft: String,
    pub(crate) last_cleared_prompt: String,
    pub(crate) intent_override: IntentOverride,
    pub(crate) alt_held: bool,
    /// Phase 1.3B: Up to `VISION_MAX_ATTACHMENTS_PER_TURN` local image paths staged for the next Vision LLM turn.
    pub(crate) vision_images: Vec<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LexiconMode {
    Synonyms,
    WordWeb,
    Spark,
}

impl LexiconMode {
    pub(crate) fn from_label(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "word-web" | "web" => Self::WordWeb,
            "spark" => Self::Spark,
            _ => Self::Synonyms,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LexiconResizeEdge {
    Right,
    Top,
    TopRight,
    Bottom,
    BottomRight,
}

pub(crate) struct LexiconState {
    pub(crate) db_path: PathBuf,
    pub(crate) store: Option<LexiconStore>,
    pub(crate) open: bool,
    pub(crate) mode: LexiconMode,
    pub(crate) tab_full_def: bool,
    pub(crate) web_mode: bool,
    pub(crate) web_texture: SensoryTexture,
    pub(crate) web_nodes: Vec<WordWebNode>,
    pub(crate) web_constellation: WordWebConstellation,
    pub(crate) web_shuffle_seed: u64,
    pub(crate) web_hover_word: Option<(String, Option<String>, Option<String>)>,
    pub(crate) syn_visible_limit: usize,
    pub(crate) gloss_cache: HashMap<String, Option<String>>,
    pub(crate) help_open: bool,
    pub(crate) list_viewport_h: Rc<Cell<f32>>,
    /// Exact direct-child index inside `jinrai-lexicon-list` where selectable rows start
    /// (recorded during render so `scroll_to_item` can never drift from header/definition blocks).
    pub(crate) list_row_offset: Rc<Cell<usize>>,
    pub(crate) spark_category: SparkCategory,
    pub(crate) spark_card: Option<CreativeSpark>,
    pub(crate) spark_board: Vec<CreativeSpark>,
    pub(crate) spark_pinned: [bool; 4],
    pub(crate) spark_counter: u64,
    pub(crate) register: LexiconRegister,
    pub(crate) span: Option<(usize, usize, String)>,
    pub(crate) replace_span: bool,
    pub(crate) scratch_word: Option<String>,
    pub(crate) history: Vec<String>,
    pub(crate) search_input: Entity<InputState>,
    pub(crate) mode_select: Entity<SelectState<SearchableVec<SharedString>>>,
    pub(crate) register_select: Entity<SelectState<SearchableVec<SharedString>>>,
    pub(crate) texture_select: Entity<SelectState<SearchableVec<SharedString>>>,
    pub(crate) spark_cat_select: Entity<SelectState<SearchableVec<SharedString>>>,
    pub(crate) selects_dirty: bool,
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) resize_drag: Option<(LexiconResizeEdge, Point<Pixels>, f32, f32)>,
    pub(crate) sentence: String,
    pub(crate) entry: Option<LexiconEntry>,
    pub(crate) candidates: Vec<LexiconSynonym>,
    pub(crate) suggestions: Vec<String>,
    /// Active Tier 1 + Tier 2 Reverse Dictionary query & results (`"the sound a frog makes"` -> `croak`).
    pub(crate) reverse_query: Option<String>,
    pub(crate) reverse_hits: Vec<ReverseLookupHit>,
    pub(crate) selected_idx: usize,
    pub(crate) scroll: ScrollHandle,
    pub(crate) ai_busy: bool,
    pub(crate) ai_picks: Vec<(String, String)>,
    pub(crate) ai_note: Option<String>,
    pub(crate) ai_note_md: Entity<TextViewState>,
    pub(crate) install_progress: Option<LexiconProgress>,
    pub(crate) install_error: Option<String>,
    pub(crate) last_install_pack: LexiconPack,
    /// Monotonic counter for debounced live typing inside `lexicon.search_input`.
    pub(crate) live_search_seq: u64,
}

pub(crate) struct AiDrawerState {
    pub(crate) open: bool,
    pub(crate) mode: AiDrawerMode,
    pub(crate) target_override: Option<DrawerTarget>,
    pub(crate) zen_tab: ZenCompanionTab,
    pub(crate) input: Entity<InputState>,
    pub(crate) slash_matches: Vec<&'static SlashCommandSpec>,
    pub(crate) slash_idx: usize,
    pub(crate) slash_scroll: ScrollHandle,
    /// Phase 1.2: Live IDE-style typed command signature help inside the AI / Prompt Popover.
    pub(crate) active_signature_help: Option<ActiveSignatureHelp>,
    /// Phase 1.2: Live Dataspace (`file::node`) & typed command argument completions inside the AI / Prompt Popover.
    pub(crate) completion_items: Vec<CompletionItem>,
    pub(crate) completion_idx: usize,
    pub(crate) completion_scroll: ScrollHandle,
    pub(crate) completion_open: bool,
    pub(crate) reply_raw: String,
    pub(crate) history: Vec<(String, String)>,
    pub(crate) pending_prompt: Option<String>,
    pub(crate) md_state: Entity<TextViewState>,
    pub(crate) scroll: ScrollHandle,
    pub(crate) busy: bool,
    pub(crate) cancel: Option<Arc<AtomicBool>>,
}

pub(crate) struct LlmState {
    pub(crate) models: Vec<OllamaModelInfo>,
    pub(crate) selected_model: String,
    pub(crate) api_base: String,
    pub(crate) api_input: Entity<InputState>,
    pub(crate) thinking_enabled: bool,
    /// User's saved session thinking preference (`sessions.thinking`). Auto-disabling thinking
    /// for a non-thinking model flips `thinking_enabled = false` without overwriting this, so
    /// switching back to a thinking model automatically restores the user's session preference.
    pub(crate) session_thinking_pref: bool,
    /// Per-session reasoning effort (`sessions.reasoning_effort`), mapped natively per provider/model.
    pub(crate) reasoning_effort: ReasoningEffort,
    pub(crate) online_enabled: bool,
    pub(crate) ctx_override: Option<u32>,
    pub(crate) temp_override: Option<f32>,
    pub(crate) repeat_penalty: Option<f32>,
    pub(crate) gpu_pct: Option<u8>,
    pub(crate) gpu_badge: SharedString,
    pub(crate) gpu_tooltip: SharedString,
    pub(crate) running_model_ctx: Option<u32>,
    pub(crate) last_tok_per_sec: Option<f64>,
    pub(crate) last_prompt_tokens: Option<u64>,
    pub(crate) ctx_select: Entity<SelectState<SearchableVec<SharedString>>>,
    pub(crate) temp_select: Entity<SelectState<SearchableVec<SharedString>>>,
    pub(crate) rep_select: Entity<SelectState<SearchableVec<SharedString>>>,
    pub(crate) param_selects_dirty: bool,
    pub(crate) busy: bool,
    pub(crate) compacting: bool,
    pub(crate) stream_guard_warning: Option<SharedString>,
    pub(crate) streaming_thinking: String,
    pub(crate) streaming_content: String,
    pub(crate) thinking_started_at: Option<Instant>,
    pub(crate) thinking_finished_elapsed: Option<Duration>,
    pub(crate) thinking_tick: usize,
    pub(crate) cancel_flag: Option<Arc<AtomicBool>>,
    pub(crate) secrets_path: Option<PathBuf>,
    pub(crate) secrets: SecretsStore,
    pub(crate) active_provider_id: String,
    pub(crate) session_provider_models: HashMap<String, String>,
    pub(crate) providers_modal_tab: ProvidersModalTab,
    pub(crate) provider_edit_id: String,
    pub(crate) provider_name_input: Entity<InputState>,
    pub(crate) provider_url_input: Entity<InputState>,
    pub(crate) provider_key_input: Entity<InputState>,
    pub(crate) provider_key_revealed: bool,
    pub(crate) provider_oauth_client_id_input: Entity<InputState>,
    pub(crate) provider_oauth_client_secret_input: Entity<InputState>,
    pub(crate) provider_oauth_cancel: Option<Arc<AtomicBool>>,
    pub(crate) provider_oauth_in_flight: bool,
    pub(crate) provider_advanced_open: bool,
    pub(crate) provider_preflight: Option<ProviderPreflightReport>,
    pub(crate) provider_test_status: SharedString,
    pub(crate) local_subnet: Option<LocalSubnetInfo>,
    pub(crate) discovery_busy: bool,
    pub(crate) discovery_kind: DiscoveryTargetKind,
    pub(crate) discovery_results: Vec<DiscoveredServer>,
    pub(crate) discovery_status: SharedString,
    pub(crate) discovery_cancel: Option<Arc<AtomicBool>>,
    pub(crate) discovery_scroll: ScrollHandle,
    pub(crate) providers_scroll: ScrollHandle,
    pub(crate) unavailable_models: std::collections::HashSet<(String, String)>,
    /// Cached live/catalog thinking support per `(provider_id, model_name)` from Ollama `/api/show`,
    /// OpenRouter `supported_parameters`, or local `llama-server /props`.
    pub(crate) thinking_caps_cache: HashMap<(String, String), bool>,
    /// Cached live/catalog vision support per `(provider_id, model_name)` from Ollama `/api/show`,
    /// OpenRouter `architecture.input_modalities`, or local `llama-server /props`.
    pub(crate) vision_caps_cache: HashMap<(String, String), bool>,
}

#[derive(Debug, Clone)]
pub(crate) enum QueuedComfyJob {
    Single {
        session_id: String,
        session_name: String,
        prompt_text: String,
        overrides: RenderOverrides,
        in_place_user_turn_id: Option<String>,
        active_workflow: Option<String>,
        session_negative: Option<String>,
    },
    PromptCards {
        session_id: String,
        session_name: String,
        cards: Vec<ParsedPromptCard>,
        explicit_overrides: RenderOverrides,
        in_place_user_turn_id: Option<String>,
        active_workflow: Option<String>,
        session_negative: Option<String>,
    },
    Matrix {
        session_id: String,
        session_name: String,
        spec: MatrixRunSpec,
        prompt_text: String,
        active_workflow: Option<String>,
        session_negative: Option<String>,
    },
    MoodStrip {
        session_id: String,
        session_name: String,
        frames: Vec<MoodFrame>,
        active_workflow: Option<String>,
        session_negative: Option<String>,
    },
    EditImage {
        session_id: String,
        session_name: String,
        source_path: PathBuf,
        extra_source_paths: Vec<PathBuf>,
        prompt_text: String,
        workflow: Option<String>,
        edit_resolution: Option<u32>,
        batch_count: u8,
        session_negative: Option<String>,
    },
    PoseImage {
        session_id: String,
        session_name: String,
        source_paths: Vec<PathBuf>,
        prompt_text: String,
        overrides: RenderOverrides,
        session_negative: Option<String>,
    },
    InpaintImage {
        session_id: String,
        session_name: String,
        source_path: PathBuf,
        mask_path: PathBuf,
        prompt_text: String,
        workflow: Option<String>,
        is_outpaint: bool,
        orig_source_path: PathBuf,
        stitch_plan: Option<InpaintStitchPlan>,
        cleanup_temp_files: Vec<PathBuf>,
        session_negative: Option<String>,
    },
    CutoutImage {
        session_id: String,
        session_name: String,
        source_path: PathBuf,
        orig_source_path: PathBuf,
        workflow: Option<String>,
        placement: Option<CutoutPlacementPlan>,
        cleanup_temp_files: Vec<PathBuf>,
    },
    UpscaleImage {
        session_id: String,
        session_name: String,
        source_path: PathBuf,
        workflow: Option<String>,
        scale_factor: Option<f64>,
    },
}

#[derive(Debug, Clone)]
pub(crate) struct KoboQueueChainMeta {
    /// Timeline ID (`KoboTimeline.id`) that this queued Kōbō task belongs to.
    pub(crate) timeline_id: String,
    /// When `true`, this queued task continues sequentially on the same lane after the
    /// preceding task in this timeline finishes (rebasing its input onto that task's output!).
    pub(crate) chain_after_prev: bool,
    /// Exact `MilestoneOp` snapshot for this queued task (never overwrites the running job's op).
    pub(crate) milestone_op: Option<MilestoneOp>,
}

#[derive(Debug, Clone)]
pub(crate) struct QueuedComfyEntry {
    pub(crate) id: u64,
    pub(crate) created_at: String,
    pub(crate) job: QueuedComfyJob,
    pub(crate) kobo_chain: Option<KoboQueueChainMeta>,
}

impl QueuedComfyEntry {
    pub(crate) fn kind_badge(&self) -> String {
        match &self.job {
            QueuedComfyJob::Single { overrides, .. } => {
                let n = overrides.batch_count.unwrap_or(1);
                if n > 1 {
                    format!("Render ×{n}")
                } else {
                    "Render".to_string()
                }
            }
            QueuedComfyJob::PromptCards { cards, .. } => format!("Cards ×{}", cards.len()),
            QueuedComfyJob::Matrix { spec, .. } => format!("Matrix · {}", spec.axis.label()),
            QueuedComfyJob::MoodStrip { frames, .. } => format!("Mood ×{}", frames.len()),
            QueuedComfyJob::EditImage { batch_count, .. } => {
                if *batch_count > 1 {
                    format!("Edit ×{batch_count}")
                } else {
                    "Edit".to_string()
                }
            }
            QueuedComfyJob::PoseImage { overrides, .. } => {
                let n = overrides.batch_count.unwrap_or(1);
                if n > 1 {
                    format!("Pose ×{n}")
                } else {
                    "Pose".to_string()
                }
            }
            QueuedComfyJob::InpaintImage { is_outpaint, .. } => {
                if *is_outpaint {
                    "Outpaint".to_string()
                } else {
                    "Inpaint".to_string()
                }
            }
            QueuedComfyJob::CutoutImage { .. } => "Cutout".to_string(),
            QueuedComfyJob::UpscaleImage { .. } => "Upscale".to_string(),
        }
    }

    pub(crate) fn workflow_label(&self, fallback: &str) -> String {
        match &self.job {
            QueuedComfyJob::Single {
                overrides,
                active_workflow,
                ..
            } => overrides
                .workflow
                .as_deref()
                .or(active_workflow.as_deref())
                .unwrap_or(fallback)
                .to_string(),
            QueuedComfyJob::PromptCards {
                explicit_overrides,
                active_workflow,
                ..
            } => explicit_overrides
                .workflow
                .as_deref()
                .or(active_workflow.as_deref())
                .unwrap_or(fallback)
                .to_string(),
            QueuedComfyJob::Matrix {
                active_workflow, ..
            }
            | QueuedComfyJob::MoodStrip {
                active_workflow, ..
            } => active_workflow.as_deref().unwrap_or(fallback).to_string(),
            QueuedComfyJob::EditImage { workflow, .. }
            | QueuedComfyJob::InpaintImage { workflow, .. }
            | QueuedComfyJob::CutoutImage { workflow, .. }
            | QueuedComfyJob::UpscaleImage { workflow, .. } => {
                workflow.as_deref().unwrap_or(fallback).to_string()
            }
            QueuedComfyJob::PoseImage { overrides, .. } => {
                overrides.workflow.as_deref().unwrap_or(fallback).to_string()
            }
        }
    }

    pub(crate) fn raw_prompt(&self) -> String {
        match &self.job {
            QueuedComfyJob::Single { prompt_text, .. }
            | QueuedComfyJob::Matrix { prompt_text, .. }
            | QueuedComfyJob::EditImage { prompt_text, .. }
            | QueuedComfyJob::PoseImage { prompt_text, .. }
            | QueuedComfyJob::InpaintImage { prompt_text, .. } => prompt_text.clone(),
            QueuedComfyJob::CutoutImage { source_path, .. } => source_path
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| format!("Cutout {n}"))
                .unwrap_or_else(|| "Cutout image".to_string()),
            QueuedComfyJob::UpscaleImage { source_path, .. } => source_path
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| format!("Upscale {n}"))
                .unwrap_or_else(|| "Upscale image".to_string()),
            QueuedComfyJob::PromptCards { cards, .. } => cards
                .first()
                .map(|c| c.prompt.clone())
                .unwrap_or_default(),
            QueuedComfyJob::MoodStrip { frames, .. } => frames
                .first()
                .map(|f| f.prompt.clone())
                .unwrap_or_default(),
        }
    }

    pub(crate) fn prompt_preview(&self, max_chars: usize) -> String {
        let one_line: String = self
            .raw_prompt()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let chars: Vec<char> = one_line.chars().collect();
        if chars.len() > max_chars {
            format!(
                "{}…",
                chars[..max_chars.saturating_sub(1)]
                    .iter()
                    .collect::<String>()
            )
        } else if one_line.is_empty() {
            self.kind_badge()
        } else {
            one_line
        }
    }
}

pub(crate) struct ComfyState {
    pub(crate) diffusion_enabled: bool,
    pub(crate) busy: bool,
    pub(crate) cancel_flag: Option<Arc<AtomicBool>>,
    pub(crate) next_queue_id: u64,
    pub(crate) queue: std::collections::VecDeque<QueuedComfyEntry>,
    pub(crate) queue_paused: bool,
    pub(crate) skip_current_only: bool,
    pub(crate) edit_id: String,
    pub(crate) name_input: Entity<InputState>,
    pub(crate) auth_user_input: Entity<InputState>,
    pub(crate) auth_token_input: Entity<InputState>,
    pub(crate) auth_revealed: bool,
    pub(crate) modal_open: bool,
    pub(crate) workflows_dir: Option<PathBuf>,
    pub(crate) workflows: Vec<ComfyWorkflowSummary>,
    pub(crate) active_workflow: Option<String>,
    pub(crate) active_edit_workflow: Option<String>,
    pub(crate) active_pose_workflow: Option<String>,
    pub(crate) active_inpaint_workflow: Option<String>,
    pub(crate) active_outpaint_workflow: Option<String>,
    pub(crate) active_erase_workflow: Option<String>,
    pub(crate) active_cutout_workflow: Option<String>,
    pub(crate) active_upscale_workflow: Option<String>,
    /// Active source image attached for chained `✎ Edit Image` iterations (Option 1).
    pub(crate) editing_source_image: Option<PathBuf>,
    /// Optional 2nd & 3rd reference images staged alongside `editing_source_image` (`Add to Edit (N/3)`).
    pub(crate) editing_extra_images: Vec<PathBuf>,
    /// Temporary per-staged-session workflow override on the Edit prompt strip (`None` = inherit top bar).
    pub(crate) edit_override_workflow: Option<String>,
    /// Temporary per-staged-session resolution override on the Edit prompt strip (`None` = inherit top bar).
    pub(crate) edit_override_res: Option<u32>,
    /// Active subject reference image(s) staged for ComfyUI Pose (`{SUBJECT}`) workflows.
    /// Kept pinned across poses so the user can pose the same subject in multiple scenes cleanly.
    pub(crate) posing_source_images: Vec<PathBuf>,
    /// Temporary per-staged-session workflow override on the Pose prompt strip (`None` = inherit top bar).
    pub(crate) pose_override_workflow: Option<String>,
    /// Temporary per-staged-session aspect ratio override on the Pose prompt strip (`None` = inherit top bar).
    pub(crate) pose_override_ar: Option<String>,
    pub(crate) server_info: ComfyServerInfo,
    pub(crate) conn_status: SharedString,
    pub(crate) progress: Option<ComfyProgress>,
    pub(crate) started_at: Option<Instant>,
    pub(crate) is_remote: bool,
    pub(crate) url_input: Entity<InputState>,
    pub(crate) out_input: Entity<InputState>,
    pub(crate) max_mp_input: Entity<InputState>,
    pub(crate) mp_select: Entity<SelectState<SearchableVec<SharedString>>>,
    pub(crate) batch_select: Entity<SelectState<SearchableVec<SharedString>>>,
    pub(crate) thumb_select: Entity<SelectState<SearchableVec<SharedString>>>,
    pub(crate) steps_select: Entity<SelectState<SearchableVec<SharedString>>>,
    pub(crate) cfg_select: Entity<SelectState<SearchableVec<SharedString>>>,
    pub(crate) params_dirty: bool,
    pub(crate) active_prompt: Option<String>,
    pub(crate) active_prompt_source: ActivePromptSource,
    pub(crate) active_negative: Option<String>,
    /// Passive per-session Active Image (pairs with Active Prompt; targeted by `/edit-image`
    /// & `/upscale-image` and auto-updated on Comfy Create / Edit / Upscale completion).
    pub(crate) active_image: Option<PathBuf>,
    pub(crate) negative_popover_open: Option<NegativePromptScope>,
    pub(crate) negative_input: Entity<TextareaState>,
    /// Smart Keep-Warm VRAM state: tracks whether Kōbō intentionally kept the active diffusion
    /// workflow hot in VRAM (`clean_cache: false`) so consecutive same-engine renders skip model
    /// reloads, and auto-flushes via `/free` on engine switch, leaving Kōbō, Ollama turns, or 90s idle.
    pub(crate) keep_warm_enabled: bool,
    pub(crate) warm_server_url: Option<String>,
    pub(crate) warm_workflow_stem: Option<String>,
    pub(crate) warm_last_used: Option<Instant>,
    pub(crate) warm_flush_seq: u64,
    pub(crate) vram_flushing: bool,
}

pub(crate) struct WorkspaceState {
    pub(crate) dir: Option<PathBuf>,
    pub(crate) mode: WorkspaceMode,
    pub(crate) files: Vec<WorkspaceFileEntry>,
    pub(crate) trash_view: bool,
    pub(crate) trash_items: Vec<TrashedWorkspaceFile>,
    pub(crate) trash_count: usize,
    pub(crate) empty_trash_confirm: bool,
    pub(crate) active_doc: Option<String>,
    pub(crate) panel_open: bool,
    pub(crate) panel_scroll: ScrollHandle,
    pub(crate) dir_input: Entity<InputState>,
    pub(crate) new_name_input: Entity<InputState>,
    pub(crate) pending_approvals: Vec<PendingWsApproval>,
    pub(crate) pending_idx: usize,
    pub(crate) approval_return_doc: Option<String>,
    pub(crate) approval_prev_doc: Option<(SharedString, SharedString, bool)>,
    pub(crate) draft_stash: HashMap<String, StashedDraft>,
    pub(crate) dataspace_depth: u8,
    pub(crate) editing_file: Option<String>,
    pub(crate) editing_snippet: Option<ActiveSnippetEdit>,
    pub(crate) edit_saved_draft: String,
    pub(crate) edit_original_content: String,
    pub(crate) edit_commit_error: Option<String>,
    pub(crate) manuscript_stats: Option<ManuscriptStats>,
    pub(crate) manuscript_baseline_words: Option<(PathBuf, usize)>,
    pub(crate) manuscript_style_register: Option<LexiconRegister>,
    pub(crate) target_words: Option<usize>,
    pub(crate) pinned_context: Vec<WorkspacePin>,
    pub(crate) pinned_resolved: Vec<ResolvedPin>,
    pub(crate) index_busy: bool,
    pub(crate) index_seq: u64,
    pub(crate) file_stamps: HashMap<String, FileStatStamp>,
    pub(crate) self_write_guards: HashMap<String, Instant>,
    pub(crate) disk_conflict_file: Option<String>,
    pub(crate) zen_redline: Option<ZenRedlineState>,
    pub(crate) zen_redline_focus: FocusHandle,
    pub(crate) zen_ref_tabs: Vec<ZenReferenceTab>,
    pub(crate) zen_ref_active: Option<usize>,
    /// 1-click / `Alt+B` return backlink to the left of the breadcrumbs after chat/LLM switches doc focus.
    pub(crate) discussed_doc_return: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) enum PendingTableAction {
    OpenEditor,
    Navigate { raw: String, pluck: bool },
}

pub(crate) struct DocViewState {
    pub(crate) title: SharedString,
    pub(crate) content: SharedString,
    pub(crate) md_state: Entity<TextViewState>,
    pub(crate) raw_state: Entity<TextareaState>,
    pub(crate) raw_dirty: bool,
    pub(crate) active_table: Option<LoadedWorkbook>,
    pub(crate) active_table_error: Option<String>,
    pub(crate) pending_table_action: Option<PendingTableAction>,
    pub(crate) active_table_sheet: usize,
    pub(crate) active_table_selected_col: Option<usize>,
    pub(crate) active_table_selected_row: Option<usize>,
    pub(crate) active_table_selected_cell: Option<(usize, usize)>,
    pub(crate) active_table_axis_is_col: bool,
    pub(crate) active_table_page: usize,
    pub(crate) active_table_loading: bool,
    pub(crate) active_table_load_seq: u64,
    pub(crate) table_delim_configs: HashMap<String, DelimitedConfig>,
    pub(crate) table_scroll: ScrollHandle,
    pub(crate) table_h_scroll: ScrollHandle,
    pub(crate) table_col_x_spans: Rc<RefCell<Vec<(f32, f32)>>>,
    pub(crate) pending_table_scroll: Option<(usize, bool)>,
    pub(crate) pending_table_h_col: Option<usize>,
    pub(crate) active_table_editor: Option<PromptTableEditor>,
    pub(crate) table_editor_cell_input: Entity<InputState>,
    pub(crate) table_editor_focus: FocusHandle,
    pub(crate) table_editor_scroll: ScrollHandle,
    pub(crate) table_editor_h_scroll: ScrollHandle,
    pub(crate) table_filter_open: bool,
    pub(crate) table_filter_input: Entity<InputState>,
    pub(crate) table_filter_query: String,
    pub(crate) table_sort: Option<TableSortSpec>,
    pub(crate) table_chart_open: bool,
    pub(crate) table_chart_kind: ChartKind,
    pub(crate) table_chart_x_col: usize,
    pub(crate) table_chart_y_col: usize,
    pub(crate) history_open: bool,
    pub(crate) history_rel_path: Option<String>,
    pub(crate) history_entries: Vec<FileBackupEntry>,
    pub(crate) history_selected: usize,
    pub(crate) history_diff_preview: Option<BackupDiffPreview>,
    pub(crate) history_diff_state: Entity<TextViewState>,
    pub(crate) active_structured: Option<LoadedStructuredDoc>,
    pub(crate) active_structured_node: Option<usize>,
    pub(crate) active_structured_page: usize,
    pub(crate) structured_scroll: ScrollHandle,
    pub(crate) pending_structured_scroll: Option<(usize, bool)>,
    pub(crate) active_md_tree: MarkdownTree,
    pub(crate) active_md_node: Option<usize>,
    pub(crate) active_md_sections: Vec<MarkdownSection>,
    pub(crate) active_md_section: Option<usize>,
    /// Phase 1.2 Dataspace v2: 1-based paragraph focus inside active section (or whole doc).
    pub(crate) active_md_para: Option<usize>,
    /// Phase 1.2 Dataspace v2: 1-based sentence focus inside `active_md_para`.
    pub(crate) active_md_sent: Option<usize>,
    /// Phase 1.2 Dataspace v2: 1-based word focus inside `active_md_sent`.
    pub(crate) active_md_word: Option<usize>,
    pub(crate) active_pdf: Option<LoadedPdfDoc>,
    pub(crate) active_pdf_page: usize,
    pub(crate) active_pdf_loading: bool,
    pub(crate) active_pdf_load_seq: u64,
    pub(crate) active_pdf_image_mode: bool,
    pub(crate) active_pdf_page_image: Option<(usize, PathBuf)>,
    pub(crate) active_pdf_image_seq: u64,
    pub(crate) pdf_scroll: ScrollHandle,
    pub(crate) active_html: Option<LoadedHtmlDoc>,
    pub(crate) active_html_section: Option<usize>,
    pub(crate) active_word: Option<LoadedWordDoc>,
    pub(crate) active_word_section: Option<usize>,
    pub(crate) active_word_show_comments: bool,
    pub(crate) active_deck: Option<LoadedDeckDoc>,
    pub(crate) active_deck_slide: usize,
    pub(crate) active_deck_show_notes: bool,
    pub(crate) active_deck_loading: bool,
    pub(crate) active_deck_load_seq: u64,
    pub(crate) last_doc_click_pos: Option<(Point<Pixels>, std::time::Instant)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DeckViewMode {
    Grid,
    Inspect,
    Compare,
    Matrix,
    WordWeb,
    Spark,
}

impl DeckViewMode {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Grid => "Gallery",
            Self::Inspect => "Inspect",
            Self::Compare => "Compare",
            Self::Matrix => "Matrix",
            Self::WordWeb => "Word-Web",
            Self::Spark => "Spark",
        }
    }

    pub(crate) fn from_label(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "inspect" => Self::Inspect,
            "compare" | "ab" | "a/b" => Self::Compare,
            "matrix" | "batch" => Self::Matrix,
            "word-web" | "web" | "constellation" => Self::WordWeb,
            "spark" | "sparks" => Self::Spark,
            _ => Self::Grid,
        }
    }

    pub(crate) fn is_image_view(self) -> bool {
        matches!(self, Self::Grid | Self::Inspect | Self::Compare | Self::Matrix)
    }

    pub(crate) fn cycle(self, delta: i32) -> Self {
        const ORDER: [DeckViewMode; 6] = [
            DeckViewMode::Grid,
            DeckViewMode::Inspect,
            DeckViewMode::Compare,
            DeckViewMode::Matrix,
            DeckViewMode::WordWeb,
            DeckViewMode::Spark,
        ];
        let idx = ORDER.iter().position(|&v| v == self).unwrap_or(0) as i32;
        let next = (idx + delta).rem_euclid(ORDER.len() as i32) as usize;
        ORDER[next]
    }
}

#[derive(Clone)]
pub(crate) struct GalleryDisplayEntry {
    pub(crate) item: DeckItem,
    /// Number of live steps in this branch's lineage (`> 1` indicates a collapsed/expanded Stack).
    pub(crate) stack_count: usize,
    /// True when this lineage has multiple live branch tips (forked).
    pub(crate) has_forks: bool,
    /// True when this stack tip card is currently expanded inline in the Gallery.
    pub(crate) is_expanded: bool,
    /// True when this card is an inline-expanded ancestor step inside a stack.
    pub(crate) is_stack_child: bool,
}

pub(crate) struct DeckState {
    pub(crate) view: DeckViewMode,
    pub(crate) scope: DeckScope,
    pub(crate) items: Vec<DeckItem>,
    /// Stacked Gallery mode (default `true`): shows every live branch tip as a single stack card
    /// while hiding intermediate ancestor steps until expanded or toggled to Flat view.
    pub(crate) gallery_stacked: bool,
    /// Branch tip paths currently expanded inline in the Gallery.
    pub(crate) expanded_stack_tips: std::collections::HashSet<PathBuf>,
    /// Cached SQLite Kōbō timelines for 0ms Gallery Stack resolution.
    pub(crate) kobo_timelines_cache: Vec<KoboTimeline>,
    pub(crate) trash_count: usize,
    pub(crate) stars: std::collections::HashSet<String>,
    pub(crate) meta_cache: HashMap<(PathBuf, u64, u64), PngComfyMeta>,
    pub(crate) selected_idx: Option<usize>,
    pub(crate) compare_a: Option<PathBuf>,
    pub(crate) compare_b: Option<PathBuf>,
    pub(crate) confirm_empty_trash: bool,
    pub(crate) confirm_delete_trash_path: Option<PathBuf>,
    pub(crate) visible_limit: usize,
    pub(crate) loading: bool,
    pub(crate) scan_seq: u64,
    pub(crate) grid_viewport_h: Rc<Cell<f32>>,
    pub(crate) scroll: ScrollHandle,
    pub(crate) matrix_axis: MatrixAxis,
    pub(crate) matrix_seed_count: usize,
    pub(crate) matrix_workflows: Vec<String>,
    pub(crate) matrix_ars: Vec<String>,
    pub(crate) matrix_menu_open: bool,
    pub(crate) inspect_zoom_path: Option<PathBuf>,
    pub(crate) inspect_zoom: f32,
    pub(crate) inspect_pan: (f32, f32),
    pub(crate) inspect_drag: Option<(Point<Pixels>, f32, f32)>,
    pub(crate) inspect_stage_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub(crate) inspect_natural_size: Option<(u32, u32)>,
    /// `None` = auto-enable checkerboard when image has alpha; `Some(b)` = manual toggle override.
    pub(crate) inspect_checkerboard: Option<bool>,
    /// Cached RGBA alpha checks keyed by image path (eliminates disk IO inside `render()`).
    pub(crate) alpha_cache: HashMap<PathBuf, bool>,
    pub(crate) matrix_trigger_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub(crate) view_select: Entity<SelectState<SearchableVec<SharedString>>>,
    pub(crate) scope_select: Entity<SelectState<SearchableVec<SharedString>>>,
    pub(crate) matrix_axis_select: Entity<SelectState<SearchableVec<SharedString>>>,
    pub(crate) matrix_prompt_input: Entity<TextareaState>,
    pub(crate) selects_dirty: bool,
    pub(crate) web_search_input: Entity<InputState>,
    pub(crate) web_viewport_size: Rc<Cell<(f32, f32)>>,
    pub(crate) grid_viewport_w: Rc<Cell<f32>>,
    pub(crate) focus_handle: FocusHandle,
    pub(crate) collage_scroll: ScrollHandle,
    pub(crate) view_scroll: ScrollHandle,
}

pub(crate) struct WordWebContextMenuState {
    pub(crate) word: String,
    pub(crate) is_seed: bool,
    pub(crate) position: Point<Pixels>,
}

pub(crate) struct SparkContextMenuState {
    pub(crate) card_idx: usize,
    pub(crate) position: Point<Pixels>,
}

#[derive(Debug, Clone)]
pub(crate) enum TimelineMenuTarget {
    PastTurn {
        turn_id: String,
        prompt_text: String,
        image_path: Option<PathBuf>,
        workflow: Option<String>,
        is_render: bool,
    },
    FileBackup {
        rel_path: String,
        backup_idx: usize,
    },
    QueuedJob {
        job_id: u64,
    },
}

pub(crate) struct WorkspaceContextMenuState {
    pub(crate) rel_path: String,
    pub(crate) trash_path: Option<PathBuf>,
    pub(crate) position: Point<Pixels>,
}

pub(crate) struct TimelineContextMenuState {
    pub(crate) target: TimelineMenuTarget,
    pub(crate) position: Point<Pixels>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PopoverResizeKind {
    History,
    Predictive,
    Picker(PickerKind),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ModalKind {
    Workspace,
    Providers,
    Skills,
    Fonts,
    Help,
    About,
    AiDrawer,
}

impl ModalKind {
    pub(crate) fn default_rect(self) -> ModalRect {
        match self {
            Self::Workspace => ModalRect { dx: 0.0, dy: 0.0, width: 560.0, height: None },
            Self::Providers => ModalRect { dx: 0.0, dy: 0.0, width: 1040.0, height: None },
            Self::Skills => ModalRect { dx: 0.0, dy: 0.0, width: 620.0, height: None },
            Self::Fonts => ModalRect { dx: 0.0, dy: 0.0, width: 620.0, height: None },
            Self::Help => ModalRect { dx: 0.0, dy: 0.0, width: 1240.0, height: Some(840.0) },
            Self::About => ModalRect { dx: 0.0, dy: 0.0, width: 480.0, height: None },
            Self::AiDrawer => ModalRect { dx: 0.0, dy: 0.0, width: 720.0, height: None },
        }
    }

    pub(crate) fn size_limits(self) -> (f32, f32, f32, f32) {
        // (min_w, max_w, min_h, max_h)
        match self {
            Self::Workspace => (420.0, 1280.0, 200.0, 920.0),
            Self::Providers => (500.0, 1320.0, 260.0, 940.0),
            Self::Skills => (440.0, 1280.0, 200.0, 920.0),
            Self::Fonts => (440.0, 1240.0, 260.0, 900.0),
            Self::Help => (600.0, 1520.0, 320.0, 980.0),
            Self::About => (380.0, 1040.0, 200.0, 860.0),
            Self::AiDrawer => (480.0, 1320.0, 200.0, 860.0),
        }
    }

    pub(crate) fn fallback_height(self) -> f32 {
        match self {
            Self::Workspace => 480.0,
            Self::Providers => 640.0,
            Self::Skills => 540.0,
            Self::Fonts => 540.0,
            Self::Help => 740.0,
            Self::About => 460.0,
            Self::AiDrawer => 420.0,
        }
    }

    pub(crate) fn is_bottom_anchored(self) -> bool {
        matches!(self, Self::AiDrawer)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ModalDragMode {
    Move,
    ResizeLeft,
    ResizeRight,
    ResizeTop,
    ResizeBottom,
    ResizeTopLeft,
    ResizeTopRight,
    ResizeBottomLeft,
    ResizeBottomRight,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ModalRect {
    pub(crate) dx: f32,
    pub(crate) dy: f32,
    pub(crate) width: f32,
    pub(crate) height: Option<f32>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ModalDragState {
    pub(crate) kind: ModalKind,
    pub(crate) mode: ModalDragMode,
    pub(crate) start_mouse: Point<Pixels>,
    pub(crate) start_rect: ModalRect,
}

#[derive(Clone)]
pub(crate) enum KoboSliderDragKind {
    Recipe(fn(&mut FinishRecipe, f32)),
    RetouchRadius,
    RetouchStrength,
    RetouchHardness,
    SeamColor { mask_path: String },
    SeamGrain { mask_path: String },
    ExportQuality,
    DenoiseStrength,
}

#[derive(Clone)]
pub(crate) struct KoboSliderDragState {
    pub(crate) bounds: Bounds<Pixels>,
    pub(crate) min: f32,
    pub(crate) max: f32,
    pub(crate) step: f32,
    pub(crate) kind: KoboSliderDragKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KoboRailFilter {
    All,
    Ai,
    Local,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KoboTool {
    /// Hand / Pan & Inspect canvas.
    Pan,
    /// Generative Inpaint (fill / replace / add inside painted mask via SDXL Fooocus Inpaint).
    Mask,
    /// Promptless Object Removal / Healing Erase inside painted mask (`sdxl-fooocus-remove` / `lama-remove`).
    Erase,
    /// Interactive Outpaint / Expand Canvas (direct 8-anchor drag + Aspect dropdown).
    Outpaint,
    /// Local 0-VRAM interactive Crop frame (8 handles + Aspect dropdown + Apply dropdown).
    Crop,
    /// Local 0-VRAM Tone & Color Lab (Exposure/Contrast/WB/Curve/Histogram/HSL/Split-Tone/LUT/Color-Match/Auto-Grade).
    ToneColor,
    /// Local 0-VRAM Detail & Optics Lab (Clarity/Unsharp/Dehaze/Denoise/Grain/Vignette/Seam Blend).
    DetailOptics,
    /// Local 0-VRAM Geometry Lab (Straighten + horizon grid + Auto-Horizon + 90° Rotate/Flip + Keystone).
    Geometry,
    /// Local Clone Stamp brush (`Alt+Click` sets source, drag clones).
    CloneStamp,
    /// Local Dodge / Burn brush (drag brightens, hold `Alt` to darken).
    DodgeBurn,
    /// Local Sharpen / Soften brush (drag sharpens, hold `Alt` to soften).
    SoftenSharpen,
    /// Multi-Image Reference Edit (1–4 refs) right inside Kōbō Mode.
    Edit,
    /// Subject-Agnostic Pose (1–4 refs) right inside Kōbō Mode.
    Pose,
    /// 1-Click Background Removal / Transparent RGBA Cutout inside Kōbō Mode.
    Cutout,
    /// 1-Click Super-Resolution Upscale inside Kōbō Mode.
    Upscale,
    /// Multimodal Vision (Ask / Describe / Critique / Reverse-Prompt) right inside Kōbō Mode.
    Vision,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CropDragHandle {
    Move,
    NewMarquee,
    NW,
    NE,
    SW,
    SE,
    N,
    S,
    E,
    W,
}

/// Interactive on-canvas handle for the unified 2D/3D Transform gizmo (`KoboTool::Geometry`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TransformDragHandle {
    /// Center 3D Orbit Puck: simultaneous Pitch (vertical) & Yaw (horizontal) 3D plane tilt.
    Orbit3d,
    /// Top Roll lollipop handle or outer-corner roll zone: spins Roll (`straighten_deg`).
    Roll,
    /// Quad corner `[0=NW, 1=NE, 2=SE, 3=SW]`: Scale (`Shift` non-uniform), `Ctrl` = 4-Corner Pin.
    Corner(usize),
    /// Edge midpoint `[0=N, 1=E, 2=S, 3=W]`: 3D Pitch/Yaw tilt (`Shift` = 2D parallel Skew).
    Edge(usize),
    /// Inside the quad: 2D Shift (pan X/Y).
    Shift,
}

#[derive(Debug, Clone)]
pub(crate) struct TransformDragState {
    pub(crate) handle: TransformDragHandle,
    pub(crate) start_pos: Point<Pixels>,
    pub(crate) start_recipe: FinishRecipe,
    pub(crate) start_angle_rad: f32,
    pub(crate) start_dist: f32,
    pub(crate) start_delta_center: (f32, f32),
    pub(crate) start_ctrl: bool,
    pub(crate) start_shift: bool,
    pub(crate) hud_label: String,
}

/// Snapshot captured at the start of a Crop drag for zero-jump, exact aspect-locked resizing.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CropDragState {
    pub(crate) handle: CropDragHandle,
    pub(crate) start_pos: Point<Pixels>,
    pub(crate) start_rect: (f32, f32, f32, f32),
    /// Normalized `(u, v)` image coordinate where a `NewMarquee` drag began.
    pub(crate) anchor_uv: (f32, f32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KoboResizeKind {
    ToolRail,
    Inspector,
    Prompt,
    MilestonePrompt,
    Gallery,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OutpaintDragHandle {
    N,
    S,
    E,
    W,
    NW,
    NE,
    SW,
    SE,
}

/// Continuous Outpaint handle drag state supporting exact 1:1 cursor tracking inside the canvas
/// stage AND wall-clock time-integrated (`dt`-bounded) smooth expansion when the pointer enters
/// or passes beyond the stage border into the toolbar, tool rail, or inspector dock.
#[derive(Debug, Clone, Copy)]
pub(crate) struct OutpaintDragState {
    pub(crate) handle: OutpaintDragHandle,
    /// Offset `(mouse_stage_x - edge_x, mouse_stage_y - edge_y)` at pointer-down (zero click jump).
    pub(crate) grab_offset: (f32, f32),
    /// Original padding at pointer-down (for `Alt` symmetric delta tracking).
    pub(crate) orig_pad: OutpaintPadding,
    /// Continuous floating-point padding `(left, right, top, bottom)` in image pixels.
    pub(crate) pad_f: (f32, f32, f32, f32),
    /// Current stage pixels per image pixel (fixed during inside-stage 1:1 dragging; smoothly
    /// fitted during wall-clock edge expansion while keeping the dragged edge $C^0$-pinned).
    pub(crate) view_scale: f32,
    /// Source image top-left inside stage coordinates.
    pub(crate) img_left: f32,
    pub(crate) img_top: f32,
    /// Latest window pointer position & modifiers (captured window-wide, even over top bar/docks).
    pub(crate) last_pos: Point<Pixels>,
    pub(crate) last_modifiers: gpui_kit::Modifiers,
    /// Wall-clock timestamp of last edge-expansion integration (makes 60 Hz & 1000 Hz mice identical).
    pub(crate) last_tick: Instant,
}

/// Lightweight, transient Preview Lightbox overlay (`Esc` or backdrop click closes cleanly).
/// Editing lives in persistent first-class `KoboState` (`layout.kobo_mode`).
pub(crate) struct ImageLightboxState {
    pub(crate) path: PathBuf,
    pub(crate) filename: String,
    pub(crate) natural_size: Option<(u32, u32)>,
    pub(crate) zoom: f32,
    pub(crate) pan: (f32, f32),
    pub(crate) fullscreen: bool,
    pub(crate) drag: Option<(Point<Pixels>, f32, f32)>,
    pub(crate) stage_bounds: Rc<Cell<Bounds<Pixels>>>,
    /// Cached alpha detection for auto-checkerboard transparency backdrop.
    pub(crate) has_alpha: bool,
    /// `None` = auto from `has_alpha`; `Some(b)` = manual toggle override.
    pub(crate) checkerboard_override: Option<bool>,
}

impl ImageLightboxState {
    pub(crate) fn show_checkerboard(&self) -> bool {
        self.checkerboard_override.unwrap_or(self.has_alpha)
    }
}

/// First-class persistent **Kōbō (工房) Mode** workspace state (peer to Zen Mode).
/// Switching away from Kōbō Mode and returning preserves active image, tool, zoom/pan,
/// mask strokes, outpaint padding, crop frame, and Before/After history cleanly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KoboVisionAction {
    Critique,
    ReversePrompt,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct KoboVisionImageCache {
    pub(crate) critique: Option<KoboVisionCritiqueResult>,
    pub(crate) reverse: Option<KoboVisionReverseResult>,
}

pub(crate) struct KoboState {
    pub(crate) path: Option<PathBuf>,
    pub(crate) filename: String,
    pub(crate) natural_size: Option<(u32, u32)>,
    pub(crate) zoom: f32,
    pub(crate) pan: (f32, f32),
    pub(crate) drag: Option<(Point<Pixels>, f32, f32)>,
    pub(crate) stage_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub(crate) tool: KoboTool,
    pub(crate) has_alpha: bool,
    pub(crate) checkerboard_override: Option<bool>,
    pub(crate) before_path: Option<PathBuf>,
    pub(crate) showing_before: bool,
    /// Shared Mask Layer state for Inpaint & Erase Object (apply/remove toggle + cached preview rects).
    pub(crate) mask_brush_mode: MaskBrushMode,
    pub(crate) brush_radius_px: f32,
    pub(crate) mask_strokes: Vec<MaskStroke>,
    pub(crate) mask_redo: Vec<MaskStroke>,
    pub(crate) mask_invert: bool,
    pub(crate) mask_painting: bool,
    pub(crate) mask_preview_cache: (u32, u32, Vec<(u16, u16, u16, u16)>),
    /// Single cached GPU BGRA mask texture (`Arc<RenderImage>`) replacing hundreds of per-frame divs.
    pub(crate) mask_preview_image: Option<Arc<gpui_kit::gpui::RenderImage>>,
    /// Persistent O(dab) incremental mask surface + upload pacing timestamp.
    pub(crate) mask_live_surface: Option<MaskLiveSurface>,
    pub(crate) mask_last_upload: Option<Instant>,
    /// Cached GPU checkerboard transparency backdrop texture (replaces thousands of per-frame quads).
    pub(crate) checkerboard_tile_image: Option<Arc<gpui_kit::gpui::RenderImage>>,
    pub(crate) brush_cursor_img_pos: Option<(f32, f32)>,
    /// Two-Tier 0-VRAM Local Finishing engine state (`60–120 fps` cached working proxy + live `RenderImage`).
    pub(crate) finish_proxy_path: Option<PathBuf>,
    pub(crate) finish_proxy: Option<Arc<FinishWorkingProxy>>,
    pub(crate) finish_proxy_loading: bool,
    pub(crate) finish_preview_image: Option<Arc<gpui_kit::gpui::RenderImage>>,
    pub(crate) finish_preview_dims: Option<(u32, u32)>,
    pub(crate) finish_preview_in_flight: bool,
    pub(crate) finish_preview_dirty: bool,
    pub(crate) finish_preview_seq: u64,
    pub(crate) finish_histogram: Histogram256,
    pub(crate) finish_recipe: FinishRecipe,
    pub(crate) finish_lut_cache: Option<(String, Arc<CubeLut>)>,
    pub(crate) finish_seam_mask_cache: Option<(String, Arc<Vec<f32>>)>,
    pub(crate) finish_applying: bool,
    pub(crate) finish_auto_grading: bool,
    pub(crate) finish_auto_grade_rationale: Option<String>,
    pub(crate) finish_auto_grade_input: Entity<InputState>,
    pub(crate) finish_open_basic: bool,
    pub(crate) finish_open_curve: bool,
    pub(crate) finish_open_hsl: bool,
    pub(crate) finish_open_look: bool,
    pub(crate) transform_open_3d: bool,
    pub(crate) transform_open_plane: bool,
    pub(crate) transform_open_pins: bool,
    pub(crate) transform_drag: Option<TransformDragState>,
    pub(crate) transform_hover_handle: Option<TransformDragHandle>,
    pub(crate) finish_hsl_band: usize,
    pub(crate) finish_eyedropper_active: bool,
    pub(crate) finish_user_presets: Vec<FinishLookPreset>,
    pub(crate) finish_preset_name_input: Entity<InputState>,
    /// 0-VRAM Local Retouch Brush state (Dodge/Burn, Warmth/Sat, Soften/Sharpen, Clone Stamp).
    pub(crate) retouch_kind: RetouchBrushKind,
    pub(crate) retouch_radius_px: f32,
    pub(crate) retouch_strength: f32,
    pub(crate) retouch_hardness: f32,
    pub(crate) retouch_painting: bool,
    pub(crate) retouch_redo: Vec<RetouchStroke>,
    pub(crate) retouch_clone_source: Option<(f32, f32)>,
    pub(crate) retouch_cursor_img_pos: Option<(f32, f32)>,
    pub(crate) retouch_live_session: Option<FinishLiveRetouchSession>,
    pub(crate) retouch_last_upload: Option<Instant>,
    /// Active slider track drag state for smooth 60 fps scrubbing across Finish & Retouch sliders.
    pub(crate) active_slider_drag: Option<KoboSliderDragState>,
    /// `(rendered_image_path, saved_mask_png_path)` captured after Inpaint/Outpaint so the local
    /// `<20 ms` Blend Seam harmonizer knows the exact boundary mask immediately.
    pub(crate) last_inpaint_seam_mask: Option<(PathBuf, PathBuf)>,
    /// Explicit flat Tool Rail category filter (useful in compact 1-col mode).
    pub(crate) rail_filter: KoboRailFilter,
    /// Interactive Split-Wipe Before/After divider & 100% Pixel Loupe toggles.
    pub(crate) split_wipe_enabled: bool,
    pub(crate) split_wipe_ratio: f32,
    pub(crate) split_wipe_dragging: bool,
    pub(crate) loupe_enabled: bool,
    pub(crate) loupe_cursor_img_pos: Option<(f32, f32)>,
    /// Intent-First Kōbō top bar controls: Seed Lock + compact Sliders & Smart Export popovers.
    pub(crate) seed_locked: bool,
    pub(crate) locked_seed: Option<u64>,
    pub(crate) sliders_popover_open: bool,
    pub(crate) sliders_trigger_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub(crate) export_popover_open: bool,
    pub(crate) export_trigger_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub(crate) export_opts: SmartExportOptions,
    pub(crate) export_busy: bool,
    /// True while an off-thread `spawn_blocking` Crop/Inpaint/Outpaint/Cutout prep job is running.
    pub(crate) prep_busy: bool,
    /// Outpaint padding + 8-anchor inverted-crop canvas drag state + hover feedback.
    pub(crate) outpaint_pad: OutpaintPadding,
    pub(crate) outpaint_aspect_preset: Option<&'static str>,
    pub(crate) outpaint_drag: Option<OutpaintDragState>,
    pub(crate) outpaint_hover_handle: Option<OutpaintDragHandle>,
    /// Region / Subject Box BiRefNet Cutout: output placement mode + live canvas marquee drag.
    pub(crate) cutout_output_mode: CutoutOutputMode,
    pub(crate) cutout_drag: Option<(Point<Pixels>, Point<Pixels>)>,
    /// Normalized `[0.0..=1.0]` crop rectangle `(x0, y0, x1, y1)` + aspect lock + hover/drag.
    pub(crate) crop_rect: (f32, f32, f32, f32),
    pub(crate) crop_aspect: Option<(f32, f32)>,
    pub(crate) crop_drag: Option<CropDragState>,
    pub(crate) crop_hover_handle: Option<CropDragHandle>,
    /// Fusion 360–style persistent Milestone Timeline (loaded from SQLite, auto-branching).
    pub(crate) timeline: Option<KoboTimeline>,
    pub(crate) timeline_scroll: ScrollHandle,
    /// Milestone currently selected for parameter inspection/edit in the Right Inspector.
    pub(crate) inspected_milestone_id: Option<String>,
    /// True when a historic milestone is focused in the upper Right Dock (replacing Action Panel).
    /// Newest branch tips keep this `false` (Action Panel only); clicking a Left Tool Rail icon
    /// while viewing a historic step clears this back to `false` to branch a new edit.
    pub(crate) milestone_panel_active: bool,
    /// Editable prompt input for the inspected milestone (for Edit & Replay Downstream).
    pub(crate) milestone_prompt_input: Entity<TextareaState>,
    /// Ordered milestone IDs queued for explicit Replay Downstream (never auto-burns GPU).
    pub(crate) replay_queue: std::collections::VecDeque<String>,
    /// Milestone ID currently being replayed in-place (updates cached PNG & clears stale flag).
    pub(crate) active_replay_node_id: Option<String>,
    /// Exact `MilestoneOp` snapshot for the currently running Kōbō ComfyUI job.
    pub(crate) pending_milestone_op: Option<MilestoneOp>,
    /// Temporary `MilestoneOp` staged right before dispatching/queueing a new Kōbō job so
    /// queueing a follow-up task never overwrites the in-flight job's `pending_milestone_op`.
    pub(crate) staged_milestone_op: Option<MilestoneOp>,
    /// `(timeline_id, anchor_node_id)` for the active Kōbō lane so queued tasks stay chained
    /// in the same lane instead of spawning a separate fork per queued task.
    pub(crate) active_chain_anchor: Option<(String, String)>,
    /// `(timeline_id, latest_completed_output_path)` for sequential queue chaining in Kōbō.
    pub(crate) last_chain_output: Option<(String, PathBuf)>,
    /// Optional pinned seed to pass into the next ComfyUI dispatch during Replay Downstream.
    pub(crate) next_dispatch_seed: Option<u64>,
    /// Optional explicit workflow override passed via `/inpaint-image` or `/outpaint-image`.
    pub(crate) workflow_override: Option<String>,
    /// Top bar mode saved before entering Kōbō Mode so toggling off restores cleanly.
    pub(crate) pre_kobo_bar_mode: Option<ModelBarMode>,
    /// Resizable Left Tool Rail (`52px` 1-col ↔ `82..104px` 2-col), Right Inspector (`240..680px`),
    /// Inspector Prompt height (`56..520px`), Milestone Prompt height (`48..480px`), and Gallery height.
    pub(crate) rail_width: f32,
    pub(crate) inspector_open: bool,
    pub(crate) inspector_width: f32,
    pub(crate) prompt_height: f32,
    pub(crate) milestone_prompt_height: f32,
    pub(crate) gallery_height: Option<f32>,
    pub(crate) inspector_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub(crate) upper_content_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub(crate) gallery_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub(crate) inspector_upper_scroll: ScrollHandle,
    pub(crate) active_resize: Option<(KoboResizeKind, Point<Pixels>, f32)>,
    pub(crate) gallery_scroll: ScrollHandle,
    /// Multi-line prompt input inside the right Kōbō Inspector dock.
    pub(crate) prompt_input: Entity<TextareaState>,
    /// Live Vision LLM prompt rewrite state for Kōbō Inspector's `Wand` button + 1-click undo.
    pub(crate) enhancing_prompt: bool,
    pub(crate) pre_enhance_prompt: Option<String>,
    /// Whether the read-only "Last Prompt" provenance strip above Kōbō's prompt box is expanded.
    pub(crate) last_prompt_expanded: bool,
    /// Session-scoped history of every prompt submitted in Kōbō (`(op_label, prompt_text)`),
    /// ensuring stopped/failed/deleted tips never lose the user's prompt and powering `Ctrl+↑`/`↓`.
    pub(crate) prompt_history: Vec<(String, String)>,
    /// Active cursor index while stepping `Ctrl+↑` / `Ctrl+↓` inside Kōbō's prompt box.
    pub(crate) prompt_history_idx: Option<usize>,
    /// Unsent draft saved while stepping through `prompt_history` with `Ctrl+↑` / `Ctrl+↓`.
    pub(crate) prompt_history_draft: String,
    /// `(parent_image_path, deleted_op)` captured on `Delete Tip` so the user can still read,
    /// yank, or 1-click restore the deleted Tip's exact tool, mask, refs, and prompt!
    pub(crate) last_deleted_tip_op: Option<(PathBuf, MilestoneOp)>,
    /// Fast side-channel Kōbō Vision Edit Advisor state (Critique fix cards + Reverse Prompt +
    /// formatted Markdown pop-out reader, cached per image without cluttering Chat Results).
    pub(crate) vision_busy: bool,
    pub(crate) vision_action: Option<KoboVisionAction>,
    pub(crate) vision_cancel: Arc<AtomicBool>,
    pub(crate) vision_status: Option<String>,
    pub(crate) vision_error: Option<String>,
    pub(crate) vision_result_path: Option<PathBuf>,
    pub(crate) vision_critique: Option<KoboVisionCritiqueResult>,
    pub(crate) vision_reverse: Option<KoboVisionReverseResult>,
    pub(crate) vision_cache: HashMap<PathBuf, KoboVisionImageCache>,
    pub(crate) vision_reader_open: bool,
    pub(crate) vision_reader_title: SharedString,
    pub(crate) vision_reader_raw: String,
    pub(crate) vision_reader_md: Entity<TextViewState>,
    pub(crate) focus_handle: FocusHandle,
}

impl KoboState {
    pub(crate) fn show_checkerboard(&self) -> bool {
        self.checkerboard_override.unwrap_or_else(|| {
            self.has_alpha
                || (self.tool == KoboTool::Geometry
                    && !self.finish_recipe.auto_crop_straighten
                    && self.finish_recipe.has_continuous_transform())
        })
    }

    /// True while any interactive Kōbō pointer drag is active and requires window-wide capture
    /// so crossing into the Top Bar, Tool Rail, Options Ribbon, or Inspector Dock never drops events.
    pub(crate) fn has_active_drag(&self) -> bool {
        self.outpaint_drag.is_some()
            || self.crop_drag.is_some()
            || self.transform_drag.is_some()
            || self.cutout_drag.is_some()
            || self.active_slider_drag.is_some()
            || self.split_wipe_dragging
            || self.active_resize.is_some()
            || self.drag.is_some()
    }

    pub(crate) fn is_mask_tool(&self) -> bool {
        matches!(self.tool, KoboTool::Mask | KoboTool::Erase)
    }

    pub(crate) fn is_local_brush_tool(&self) -> bool {
        matches!(
            self.tool,
            KoboTool::CloneStamp | KoboTool::DodgeBurn | KoboTool::SoftenSharpen
        )
    }

    pub(crate) fn is_finish_tool(&self) -> bool {
        matches!(
            self.tool,
            KoboTool::ToneColor
                | KoboTool::DetailOptics
                | KoboTool::Geometry
                | KoboTool::CloneStamp
                | KoboTool::DodgeBurn
                | KoboTool::SoftenSharpen
        )
    }

    pub(crate) fn tool_uses_prompt(&self) -> bool {
        matches!(
            self.tool,
            KoboTool::Mask | KoboTool::Outpaint | KoboTool::Edit | KoboTool::Pose
        )
    }
}

pub(crate) struct ImageContextMenuState {
    pub(crate) path: PathBuf,
    pub(crate) position: Point<Pixels>,
    pub(crate) item: DeckItem,
    pub(crate) from_inspect: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct ShortcutConflictState {
    pub(crate) action_id: String,
    pub(crate) new_key: String,
    pub(crate) previous_override: Option<String>,
    pub(crate) previous_effective_key: String,
    pub(crate) conflicting_ids: Vec<&'static str>,
    pub(crate) message: SharedString,
}

#[derive(Clone, Debug)]
pub(crate) struct KoboMilestoneContextMenuState {
    pub(crate) node_id: String,
    pub(crate) position: Point<Pixels>,
}

pub(crate) struct OverlaysState {
    pub(crate) active_picker: Option<PickerKind>,
    pub(crate) picker_search_input: Entity<InputState>,
    pub(crate) picker_all_items: Vec<SharedString>,
    pub(crate) picker_filtered: Vec<SharedString>,
    pub(crate) picker_selected_idx: usize,
    pub(crate) picker_scroll: ScrollHandle,
    pub(crate) picker_trigger_bounds: HashMap<PickerKind, Rc<Cell<Bounds<Pixels>>>>,
    /// Exact trigger bounds & trigger ID captured from the specific button clicked to open
    /// `active_picker` — prevents duplicate triggers of the same `PickerKind` (e.g. top Comfy
    /// bar vs. Prompt-strip Pose/Edit chips) from hijacking each other's dropdown anchor.
    pub(crate) active_picker_anchor_bounds: Option<Bounds<Pixels>>,
    pub(crate) active_picker_trigger_id: Option<&'static str>,
    pub(crate) picker_custom_sizes: HashMap<PickerKind, (f32, f32)>,
    pub(crate) popover_resize_drag:
        Option<(PopoverResizeKind, LexiconResizeEdge, Point<Pixels>, f32, f32)>,
    pub(crate) modal_rects: HashMap<ModalKind, ModalRect>,
    pub(crate) modal_bounds: HashMap<ModalKind, Rc<Cell<Bounds<Pixels>>>>,
    pub(crate) modal_drag: Option<ModalDragState>,
    pub(crate) image_lightbox: Option<ImageLightboxState>,
    pub(crate) image_context_menu: Option<ImageContextMenuState>,
    pub(crate) word_web_context_menu: Option<WordWebContextMenuState>,
    pub(crate) spark_context_menu: Option<SparkContextMenuState>,
    pub(crate) timeline_context_menu: Option<TimelineContextMenuState>,
    pub(crate) kobo_milestone_context_menu: Option<KoboMilestoneContextMenuState>,
    pub(crate) workspace_context_menu: Option<WorkspaceContextMenuState>,
    pub(crate) swallow_pointer_until_up: bool,
    pub(crate) last_image_click: Option<(PathBuf, std::time::Instant, Point<Pixels>)>,
    pub(crate) global_online_confirm_open: bool,
    pub(crate) skills_modal_open: bool,
    pub(crate) font_modal_open: bool,
    pub(crate) installed_fonts: Vec<String>,
    pub(crate) discovered_skills: Vec<SkillEntry>,
    pub(crate) manual_skills: Vec<String>,
    pub(crate) skills_filter_input: Entity<InputState>,
    pub(crate) skills_scroll: ScrollHandle,
    pub(crate) help_modal: Option<HelpModalKind>,
    pub(crate) help_guide_journey: GuideJourney,
    pub(crate) help_commands_category: Option<&'static str>,
    pub(crate) help_search_input: Entity<InputState>,
    pub(crate) help_scroll: ScrollHandle,
    pub(crate) recording_shortcut: Option<String>,
    pub(crate) shortcut_conflict: Option<ShortcutConflictState>,
    pub(crate) shortcut_hint_note: Option<SharedString>,
    pub(crate) swallow_next_keydown: bool,
    pub(crate) about_modal_open: bool,
    pub(crate) pending_delete_turn: Option<(String, usize, String)>,
    /// Confirmation modal before forking a session from a turn:
    /// `(turn_id, entry_num, preview, optional (seed_prompt, status_label))`.
    pub(crate) pending_fork_turn: Option<(String, usize, String, Option<(String, String)>)>,
    pub(crate) pending_delete_session: Option<(String, String, usize)>,
    pub(crate) pending_delete_provider: Option<(ProvidersModalTab, String, String)>,
    pub(crate) pending_clear_history: Option<(String, usize)>,
    pub(crate) kbd_focus: Option<KbdFocusTarget>,
    pub(crate) kbd_focus_return: Option<KbdFocusTarget>,
}

pub(crate) struct SemanticState {
    pub(crate) models_dir: PathBuf,
    pub(crate) cache: Arc<LocalSemanticCache>,
    pub(crate) dl_fast_busy: bool,
    pub(crate) dl_fast_status: SharedString,
    pub(crate) dl_fast_error: Option<String>,
    pub(crate) dl_prec_busy: bool,
    pub(crate) dl_prec_status: SharedString,
    pub(crate) dl_prec_error: Option<String>,
    pub(crate) ws_busy: bool,
    pub(crate) ws_status: SharedString,
    pub(crate) ws_cancel: Arc<AtomicBool>,
    pub(crate) lex_busy: bool,
    pub(crate) lex_status: SharedString,
    pub(crate) lex_cancel: Arc<AtomicBool>,
    pub(crate) ws_query_seq: u64,
    pub(crate) ws_query_busy: bool,
    pub(crate) ws_query_error: Option<SharedString>,
    pub(crate) lex_query_seq: u64,
    pub(crate) lex_query_busy: bool,
    pub(crate) last_ws_fast_stats: (usize, usize),
    pub(crate) last_ws_prec_stats: (usize, usize),
    pub(crate) last_lex_fast_stats: (usize, usize),
    pub(crate) last_lex_prec_stats: (usize, usize),
    pub(crate) last_ws_stats: (usize, usize),
    pub(crate) last_lex_stats: (usize, usize),
}

pub struct JinraiApp {
    pub(crate) rt: Arc<tokio::runtime::Runtime>,
    pub(crate) config: JinraiConfig,
    pub(crate) config_path: Option<PathBuf>,
    pub(crate) store: JinraiStore,
    pub(crate) sessions: Vec<SessionRecord>,
    pub(crate) session_sort_by: SessionSortBy,
    pub(crate) session_sort_asc: bool,
    pub(crate) active_session_id: String,
    pub(crate) turns: Vec<TurnRecord>,
    pub(crate) renaming_session: bool,
    pub(crate) rename_input: Entity<InputState>,
    pub(crate) root_focus_handle: FocusHandle,
    pub(crate) thumbs_dir: Option<PathBuf>,
    pub(crate) brand_logo: Arc<Image>,
    pub(crate) status_text: SharedString,
    pub(crate) _subscriptions: Vec<Subscription>,

    pub(crate) layout: LayoutState,
    pub(crate) results: ResultsState,
    pub(crate) prompt: PromptState,
    pub(crate) lexicon: LexiconState,
    pub(crate) ai_drawer: AiDrawerState,
    pub(crate) llm: LlmState,
    pub(crate) comfy: ComfyState,
    pub(crate) workspace: WorkspaceState,
    pub(crate) doc: DocViewState,
    pub(crate) deck: DeckState,
    pub(crate) kobo: KoboState,
    pub(crate) semantic: SemanticState,
    pub(crate) overlays: OverlaysState,
}
