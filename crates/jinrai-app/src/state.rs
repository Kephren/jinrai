use crate::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResizeKind {
    Sidebar,
    Prompt,
    Doc,
}


#[derive(Clone)]
pub(crate) struct PendingWsApproval {
    pub(crate) rel_path: String,
    pub(crate) new_content: String,
    pub(crate) diff: DiffSummary,
    pub(crate) workbook_write: Option<LoadedWorkbook>,
    pub(crate) focus_target: Option<String>,
    pub(crate) focus_line: Option<usize>,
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
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ActiveSnippetEdit {
    Structured(String),
    MarkdownSection(String),
    Table(TableSnippetTarget),
}


impl ActiveSnippetEdit {
    pub(crate) fn display_label(&self, active_table: Option<&LoadedWorkbook>) -> String {
        match self {
            Self::Structured(path) => path.clone(),
            Self::MarkdownSection(slug) => slug.clone(),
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
}


#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum PickerKind {
    Session,
    Provider,
    ComfyBar,
    Model,
    ProviderEditProfile,
    ProviderAddPreset,
    ProviderProtocol,
    ComfyEditProfile,
    ComfyAddPreset,
    ComfyAuthMode,
    WorkspaceDoc,
    ComfyWorkflow,
    ComfyAspect,
    ComfySampler,
    ComfyScheduler,
    UiFont,
    MonoFont,
    DocFont,
    TableDelimiter,
    TableWriteQuotes,
    TableSheet,
    StructuredPath,
    PdfPage,
    HtmlSection,
    DeckSlide,
    MarkdownSection,
    ExportDoc,
}


impl PickerKind {
    pub(crate) fn is_comfy_modal(self) -> bool {
        matches!(
            self,
            Self::ProviderEditProfile
                | Self::ProviderAddPreset
                | Self::ProviderProtocol
                | Self::ComfyEditProfile
                | Self::ComfyAddPreset
                | Self::ComfyAuthMode
                | Self::ComfyWorkflow
                | Self::ComfyAspect
                | Self::ComfySampler
                | Self::ComfyScheduler
        )
    }

    pub(crate) fn is_font_modal(self) -> bool {
        matches!(self, Self::UiFont | Self::MonoFont | Self::DocFont)
    }

    pub(crate) fn is_modal_picker(self) -> bool {
        self.is_comfy_modal() || self.is_font_modal()
    }

    pub(crate) fn opens_above(self) -> bool {
        matches!(self, Self::Session)
    }

    pub(crate) fn search_placeholder(self) -> &'static str {
        match self {
            Self::Session => "Filter sessions…",
            Self::Provider => "Filter LLM providers…",
            Self::ComfyBar => "Filter ComfyUI servers…",
            Self::ProviderEditProfile => "Filter configured providers…",
            Self::ProviderAddPreset => "Search provider presets (OpenAI, Claude, Gemini, Groq…)",
            Self::ProviderProtocol => "Filter API protocol…",
            Self::ComfyEditProfile => "Filter ComfyUI servers…",
            Self::ComfyAddPreset => "Search ComfyUI presets (Local, LAN, Tailscale, Remote…)",
            Self::ComfyAuthMode => "Filter ComfyUI auth method…",
            Self::Model => "Filter models…",
            Self::WorkspaceDoc => "Filter workspace files…",
            Self::ComfyWorkflow => "Filter ComfyUI workflows…",
            Self::ComfyAspect => "Filter aspect ratios…",
            Self::ComfySampler => "Filter samplers…",
            Self::ComfyScheduler => "Filter schedulers…",
            Self::UiFont => "Filter UI fonts…",
            Self::MonoFont => "Filter monospace / prompt fonts…",
            Self::DocFont => "Filter document / prose fonts…",
            Self::TableDelimiter => "Filter or type any single delimiter…",
            Self::TableWriteQuotes => "Filter quote-on-write policy…",
            Self::TableSheet => "Filter worksheets…",
            Self::StructuredPath => "Jump to key, path, tag, or line…",
            Self::PdfPage => "Jump to PDF page…",
            Self::HtmlSection => "Jump to HTML section…",
            Self::DeckSlide => "Jump to slide…",
            Self::MarkdownSection => "Jump to Markdown heading…",
            Self::ExportDoc => "Filter export format or preset…",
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
            Self::ComfyEditProfile => "ComfyUI Servers",
            Self::ComfyAddPreset => "Add ComfyUI Preset",
            Self::ComfyAuthMode => "ComfyUI Authentication",
            Self::Model => "Models",
            Self::WorkspaceDoc => "Workspace Files",
            Self::ComfyWorkflow => "ComfyUI Workflow",
            Self::ComfyAspect => "Aspect Ratio",
            Self::ComfySampler => "Sampler",
            Self::ComfyScheduler => "Scheduler",
            Self::UiFont => "UI Font",
            Self::MonoFont => "Prompt / Mono Font",
            Self::DocFont => "Document / Prose Font",
            Self::TableDelimiter => "Delimiter",
            Self::TableWriteQuotes => "Quote on Write",
            Self::TableSheet => "Worksheets",
            Self::StructuredPath => "Structural Outline",
            Self::PdfPage => "PDF Pages",
            Self::HtmlSection => "HTML Sections",
            Self::DeckSlide => "Slides",
            Self::MarkdownSection => "Markdown Sections",
            Self::ExportDoc => "Export Document",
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
            Self::ComfyEditProfile => 320.0,
            Self::ComfyAddPreset => 320.0,
            Self::ComfyAuthMode => 240.0,
            Self::Model => 320.0,
            Self::WorkspaceDoc => 300.0,
            Self::ComfyWorkflow | Self::ComfyAspect => 320.0,
            Self::ComfySampler | Self::ComfyScheduler => 240.0,
            Self::UiFont | Self::MonoFont | Self::DocFont => 320.0,
            Self::TableDelimiter => 220.0,
            Self::TableWriteQuotes => 170.0,
            Self::TableSheet => 220.0,
            Self::StructuredPath => 360.0,
            Self::PdfPage => 320.0,
            Self::HtmlSection => 320.0,
            Self::DeckSlide => 340.0,
            Self::MarkdownSection => 340.0,
            Self::ExportDoc => 320.0,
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
    pub(crate) models: Vec<OllamaModelInfo>,
    pub(crate) selected_model: String,
    pub(crate) api_base: String,

    pub(crate) sidebar_open: bool,
    pub(crate) doc_col_open: bool,
    pub(crate) dark_mode: bool,
    pub(crate) markdown_formatted: bool,
    pub(crate) brief_mode: bool,
    pub(crate) images_enabled: bool,
    pub(crate) thinking_enabled: bool,
    pub(crate) diffusion_enabled: bool,
    pub(crate) online_enabled: bool,

    // Per-session model parameter overrides & live telemetry
    pub(crate) ctx_override: Option<u32>,
    pub(crate) temp_override: Option<f32>,
    pub(crate) repeat_penalty: Option<f32>,
    pub(crate) gpu_pct: Option<u8>,
    pub(crate) gpu_badge: SharedString,
    pub(crate) gpu_tooltip: SharedString,
    pub(crate) running_model_ctx: Option<u32>,
    pub(crate) last_tok_per_sec: Option<f64>,
    pub(crate) last_prompt_tokens: Option<u64>,

    // Small fixed-preset dropdown states (synced lazily on render when dirty)
    pub(crate) ctx_select: Entity<SelectState<SearchableVec<SharedString>>>,
    pub(crate) temp_select: Entity<SelectState<SearchableVec<SharedString>>>,
    pub(crate) rep_select: Entity<SelectState<SearchableVec<SharedString>>>,
    pub(crate) param_selects_dirty: bool,

    // Unified searchable picker engine (Session Alt+S, Model Alt+M, Workspace Docs Alt+F, ComfyUI searchable dropdowns)
    pub(crate) root_focus_handle: FocusHandle,
    pub(crate) active_picker: Option<PickerKind>,
    pub(crate) picker_search_input: Entity<InputState>,
    pub(crate) picker_all_items: Vec<SharedString>,
    pub(crate) picker_filtered: Vec<SharedString>,
    pub(crate) picker_selected_idx: usize,
    pub(crate) picker_scroll: ScrollHandle,
    pub(crate) picker_trigger_bounds: HashMap<PickerKind, Rc<Cell<Bounds<Pixels>>>>,

    // In-place per-entry edit (Alt+E or [Edit]), per-entry delete confirmation, undoable Ctrl+L prompt clear, collapsible thinking
    pub(crate) editing_turn: Option<(String, i64, usize)>,
    pub(crate) in_place_streaming_turn_id: Option<String>,
    pub(crate) pending_delete_turn: Option<(String, usize, String)>,
    pub(crate) pending_delete_session: Option<(String, String, usize)>,
    pub(crate) edit_saved_draft: String,
    pub(crate) last_cleared_prompt: String,
    pub(crate) thinking_overrides: HashMap<String, bool>,
    pub(crate) error_details_expanded: std::collections::HashSet<String>,
    pub(crate) render_prompt_expanded: std::collections::HashSet<String>,
    pub(crate) pending_validator_repairs: HashMap<String, PendingValidatorRepair>,

    // In-Results Find bar (Ctrl+F)
    pub(crate) find_bar_open: bool,
    pub(crate) find_regex: bool,
    pub(crate) find_case: bool,
    pub(crate) find_match_count: usize,
    pub(crate) find_error: Option<SharedString>,

    // Global FTS5 Search overlay (Ctrl+Shift+F)
    pub(crate) global_search_open: bool,
    pub(crate) global_search_all: bool,
    pub(crate) global_search_hits: Vec<SearchHit>,
    pub(crate) global_search_selected_idx: usize,
    pub(crate) global_search_scroll: ScrollHandle,

    // Phase 3A/3B: Prompt History, live `/` slash menu, floating predictive, Spellcheck & Modal Vim
    pub(crate) prompt_history: Vec<String>,
    pub(crate) history_cursor: Option<usize>,
    pub(crate) history_saved_draft: String,
    pub(crate) history_popup_open: bool,
    pub(crate) history_search_input: Entity<InputState>,
    pub(crate) history_matches: Vec<String>,
    pub(crate) history_selected_idx: usize,
    pub(crate) slash_matches: Vec<&'static SlashCommandSpec>,
    pub(crate) slash_selected_idx: usize,
    pub(crate) predictive_popup_open: bool,
    pub(crate) predictive_items: Vec<CompletionItem>,
    pub(crate) predictive_selected_idx: usize,
    pub(crate) ghost_suggestion: Option<CompletionItem>,
    pub(crate) session_vocab: Vec<String>,
    pub(crate) cached_workspace_docs: Vec<String>,
    pub(crate) cached_doc_structures: Vec<String>,
    pub(crate) cached_file_structures: HashMap<String, Vec<String>>,
    pub(crate) cached_comfy_images: Vec<String>,
    pub(crate) spell_enabled: bool,
    pub(crate) spell_checker: Arc<Mutex<JinraiSpellChecker>>,
    pub(crate) vim_enabled: bool,
    pub(crate) vim: VimEngine,
    pub(crate) vim_cmd_input: Entity<InputState>,
    pub(crate) vim_undo_stack: Vec<(String, usize)>,
    pub(crate) vim_redo_stack: Vec<(String, usize)>,

    // Offline English Dictionary + Thesaurus (K in Vim Normal / Alt+L anywhere)
    pub(crate) lexicon_db_path: PathBuf,
    pub(crate) lexicon_store: Option<LexiconStore>,
    pub(crate) lexicon_open: bool,
    pub(crate) lexicon_tab_full_def: bool,
    pub(crate) lexicon_register: LexiconRegister,
    pub(crate) lexicon_span: Option<(usize, usize, String)>,
    pub(crate) lexicon_replace_span: bool,
    pub(crate) lexicon_scratch_word: Option<String>,
    pub(crate) lexicon_history: Vec<String>,
    pub(crate) lexicon_search_input: Entity<InputState>,
    pub(crate) lexicon_sentence: String,
    pub(crate) lexicon_entry: Option<LexiconEntry>,
    pub(crate) lexicon_candidates: Vec<LexiconSynonym>,
    pub(crate) lexicon_suggestions: Vec<String>,
    pub(crate) lexicon_selected_idx: usize,
    pub(crate) lexicon_scroll: ScrollHandle,
    pub(crate) lexicon_ai_busy: bool,
    pub(crate) lexicon_ai_picks: Vec<(String, String)>,
    pub(crate) lexicon_ai_note: Option<String>,
    pub(crate) lexicon_install_progress: Option<LexiconProgress>,

    pub(crate) renaming_session: bool,
    pub(crate) busy: bool,
    pub(crate) status_text: SharedString,

    pub(crate) streaming_thinking: String,
    pub(crate) streaming_content: String,
    pub(crate) thinking_started_at: Option<Instant>,
    pub(crate) thinking_finished_elapsed: Option<Duration>,
    pub(crate) thinking_tick: usize,
    pub(crate) cancel_flag: Option<Arc<AtomicBool>>,

    pub(crate) api_input: Entity<InputState>,
    pub(crate) rename_input: Entity<InputState>,
    pub(crate) find_input: Entity<InputState>,
    pub(crate) global_search_input: Entity<InputState>,
    pub(crate) prompt_input: Entity<EditorState>,

    // Active drag state for pixel-accurate resize handles (Sidebar, Doc, Prompt)
    pub(crate) active_resize: Option<(ResizeKind, Point<Pixels>, f32)>,

    // Persistent background-parsed Markdown + rope-backed Raw states (strictly lazy!)
    pub(crate) results_scroll: ScrollHandle,
    pub(crate) results_autoscroll: bool,
    pub(crate) results_last_metrics: Rc<Cell<(f32, f32)>>,
    pub(crate) results_md_images: Entity<TextViewState>,
    pub(crate) results_md_links: Entity<TextViewState>,
    pub(crate) results_raw_state: Entity<TextareaState>,
    pub(crate) results_images_dirty: bool,
    pub(crate) results_links_dirty: bool,
    pub(crate) results_raw_dirty: bool,
    pub(crate) doc_md_state: Entity<TextViewState>,
    pub(crate) doc_raw_state: Entity<TextareaState>,
    pub(crate) doc_raw_dirty: bool,

    // Exact Frame-1 pixel dimensions updated cleanly by resize_handle drags (zero initial stretch!)
    pub(crate) sidebar_width: f32,
    pub(crate) doc_width: f32,
    pub(crate) prompt_height: f32,

    // Phase 4: Per-session Planning Workspace, Inline Approval/Diff & Prompt File-Editor mode
    pub(crate) workspace_dir: Option<PathBuf>,
    pub(crate) workspace_mode: WorkspaceMode,
    pub(crate) workspace_files: Vec<WorkspaceFileEntry>,
    pub(crate) workspace_active_doc: Option<String>,
    pub(crate) ws_panel_open: bool,
    pub(crate) ws_dir_input: Entity<InputState>,
    pub(crate) ws_new_name_input: Entity<InputState>,
    pub(crate) pending_ws_approvals: Vec<PendingWsApproval>,
    pub(crate) pending_ws_idx: usize,
    /// Phase 15: Document to auto-snap Column 2 back to after resolving a cross-file ApprovalDiff.
    pub(crate) approval_return_doc: Option<String>,
    /// Phase 15: In-memory unsaved draft stash keyed by workspace relative path.
    pub(crate) draft_stash: HashMap<String, StashedDraft>,
    /// Phase 15: Current 2D dataspace depth (0 = File, 1 = Sheet/Section/Slide/Page/Node, 2 = Row/Child, 3 = Cell).
    pub(crate) dataspace_depth: u8,
    /// Phase 15: User override on the Live Pre-Send Intent Pill (resets to Auto after send).
    pub(crate) prompt_intent_override: IntentOverride,
    pub(crate) editing_ws_file: Option<String>,
    pub(crate) editing_ws_snippet: Option<ActiveSnippetEdit>,
    pub(crate) ws_edit_saved_draft: String,
    pub(crate) ws_edit_original_content: String,
    pub(crate) manuscript_stats: Option<ManuscriptStats>,
    pub(crate) manuscript_baseline_words: Option<(PathBuf, usize)>,
    pub(crate) manuscript_style_register: Option<LexiconRegister>,
    pub(crate) workspace_target_words: Option<usize>,

    // Phase 9 & 14: High-Performance CSV / TSV / Excel Table Engine, Copy-Only Preview & Prompt Grid Editor
    pub(crate) active_table: Option<LoadedWorkbook>,
    pub(crate) active_table_sheet: usize,
    pub(crate) active_table_selected_col: Option<usize>,
    pub(crate) active_table_selected_row: Option<usize>,
    pub(crate) active_table_selected_cell: Option<(usize, usize)>,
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

    // Phase 10: Structured Data Formats (JSON / YAML / TOML / XML) + Line Numbers & Dataspace Index
    pub(crate) active_structured: Option<LoadedStructuredDoc>,
    pub(crate) active_structured_node: Option<usize>,
    pub(crate) active_structured_page: usize,
    pub(crate) structured_scroll: ScrollHandle,
    pub(crate) pending_structured_scroll: Option<(usize, bool)>,

    // Markdown Heading Dataspace Index (for unified /path, /edit, Alt+Shift+E & Breadcrumb)
    pub(crate) active_md_sections: Vec<MarkdownSection>,
    pub(crate) active_md_section: Option<usize>,

    // Phase 11: Read-Only PDF & HTML Rendering + Page/Section Indexing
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

    // Phase 13: Read-Only Slide Decks (.pptx, .odp)
    pub(crate) active_deck: Option<LoadedDeckDoc>,
    pub(crate) active_deck_slide: usize,
    pub(crate) active_deck_show_notes: bool,
    pub(crate) active_deck_loading: bool,
    pub(crate) active_deck_load_seq: u64,

    // Phase 16: Global Online Mode, Unified Providers Config & 0600 Secrets
    pub(crate) secrets_path: Option<PathBuf>,
    pub(crate) secrets: SecretsStore,
    pub(crate) active_provider_id: String,
    pub(crate) session_provider_models: HashMap<String, String>,
    pub(crate) global_online_confirm_open: bool,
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
    pub(crate) provider_test_status: SharedString,
    pub(crate) unavailable_models: std::collections::HashSet<(String, String)>,
    pub(crate) comfy_edit_id: String,
    pub(crate) comfy_name_input: Entity<InputState>,
    pub(crate) comfy_auth_user_input: Entity<InputState>,
    pub(crate) comfy_auth_token_input: Entity<InputState>,
    pub(crate) comfy_auth_revealed: bool,

    // Phase 5: Private LAN ComfyUI Diffusion & Per-Session Web/Photo Search
    pub(crate) comfy_modal_open: bool,
    pub(crate) comfy_workflows_dir: Option<PathBuf>,
    pub(crate) comfy_workflows: Vec<ComfyWorkflowSummary>,
    pub(crate) comfy_active_workflow: Option<String>,
    pub(crate) comfy_server_info: ComfyServerInfo,
    pub(crate) comfy_conn_status: SharedString,
    pub(crate) comfy_progress: Option<ComfyProgress>,
    pub(crate) comfy_started_at: Option<Instant>,
    pub(crate) comfy_is_remote: bool,
    pub(crate) comfy_url_input: Entity<InputState>,
    pub(crate) comfy_out_input: Entity<InputState>,
    pub(crate) comfy_max_mp_input: Entity<InputState>,
    pub(crate) comfy_mp_select: Entity<SelectState<SearchableVec<SharedString>>>,
    pub(crate) comfy_batch_select: Entity<SelectState<SearchableVec<SharedString>>>,
    pub(crate) comfy_thumb_select: Entity<SelectState<SearchableVec<SharedString>>>,
    pub(crate) comfy_steps_select: Entity<SelectState<SearchableVec<SharedString>>>,
    pub(crate) comfy_cfg_select: Entity<SelectState<SearchableVec<SharedString>>>,
    pub(crate) comfy_params_dirty: bool,

    // Phase 6: Bundled & User Skills Manager (Alt+K), Typography (/font) + Floating Help Modals (Ctrl+/, Vim ?)
    pub(crate) skills_modal_open: bool,
    pub(crate) font_modal_open: bool,
    pub(crate) installed_fonts: Vec<String>,
    pub(crate) discovered_skills: Vec<SkillEntry>,
    pub(crate) manual_skills: Vec<String>,
    pub(crate) help_modal: Option<HelpModalKind>,
    pub(crate) help_search_input: Entity<InputState>,

    // Focus / Zen Writing Mode (Ctrl+Shift+Z / F11) & Unified Command / AI Popup (Ctrl+I)
    pub(crate) zen_mode: bool,
    pub(crate) zen_preview_open: bool,
    pub(crate) zen_auto_opened_doc: bool,
    pub(crate) ai_drawer_open: bool,
    pub(crate) ai_drawer_mode: AiDrawerMode,
    pub(crate) ai_drawer_input: Entity<InputState>,
    pub(crate) ai_drawer_slash_matches: Vec<&'static SlashCommandSpec>,
    pub(crate) ai_drawer_slash_idx: usize,
    pub(crate) ai_drawer_reply_raw: String,
    pub(crate) ai_drawer_md_state: Entity<TextViewState>,
    pub(crate) ai_drawer_scroll: ScrollHandle,
    pub(crate) ai_drawer_busy: bool,
    pub(crate) ai_drawer_cancel: Option<Arc<AtomicBool>>,

    pub(crate) thumbs_dir: Option<PathBuf>,
    pub(crate) brand_logo: Arc<Image>,
    pub(crate) cached_transcript_raw: String,
    pub(crate) doc_title: SharedString,
    pub(crate) doc_content: SharedString,
    pub(crate) _subscriptions: Vec<Subscription>,
}

