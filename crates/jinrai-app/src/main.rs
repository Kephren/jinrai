use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

use gpui_kit::{
    Anchor, AnyElement, App, AppContext, Bounds, ClickEvent, ClipboardItem, Context, Entity,
    FocusHandle, Focusable as _, FontWeight, HighlightStyle, Hsla, Image, ImageFormat, ImageSource,
    KeyBinding, KeyDownEvent, ModifiersChangedEvent, MouseButton, MouseDownEvent, MouseMoveEvent, Overflow,
    PathPromptOptions, Pixels, Point, Render, ScrollEvent, ScrollHandle, SharedString, SharedUri,
    StyleRefinement, StyledText, Subscription, TestSupportExt as _, WeakEntity, WhiteSpace, Window,
    WindowBounds, WindowOptions, anchored, img, relative,
    assets::{AllAssets, IconName},
    base::{Disableable as _, ElementExt as _, StyledExt as _},
    component::{
        ActiveTheme as _, Icon, IndexPath, Sizable as _, Theme, ThemeMode,
        button::{Button, ButtonVariants as _},
        input::{
            Backspace as InputBackspace, Copy as InputCopy, Cut as InputCut,
            Delete as InputDelete, Editor, EditorState, Enter as InputEnter, Escape as InputEscape,
            GutterStyle, IndentInline, Input, InputEvent, InputState, MoveDown, MoveLeft,
            MovePageDown, MovePageUp, MoveRight, MoveUp,
            Paste as InputPaste, Redo as InputRedo, SelectAll as InputSelectAll, SpellChecker,
            Textarea, TextareaState, Undo as InputUndo, spelling_context_menu,
        },
        scroll::Scrollbar,
        select::{SearchableVec, Select, SelectEvent, SelectState},
        switch::Switch,
        text::{TextView, TextViewState, TextViewStyle},
    },
    deferred, div, point,
    prelude::*,
    px, rems, rgb, size,
};
use gpui_kit::base::input::{TextDecoration, TextDecorationCollection};
use gpui_kit::gpui::{ClipboardEntry, ExternalPaths, StrikethroughStyle, UnderlineStyle};
use jinrai_core::{
    ActiveSignatureHelp, AutocorrectEdit, BackupDiffPreview, BackupSource, BoardCommand, BrowserAuthKind, BrowserAuthOutcome,
    COMFY_DEFAULT_ASPECT_RATIOS, COMFY_DEFAULT_SAMPLERS, COMFY_DEFAULT_SCHEDULERS,
    COMFY_EDIT_RES_PRESETS, CellValue,
    ChangelogRelease, ChartDataset, ChartKind, ChatMessage, ChatOptions, ColumnType, ComfyAuthMode,
    ReasoningEffort,
    ComfyClient, ComfyDrawContext, ComfyPatchOptions, ComfyProgress, ComfyPromptProfile,
    ComfyProviderConfig, ComfyServerInfo, ComfyWorkflowSummary, CommandRuntimeContext,
    CompletionItem, CreativeSpark, CropRectPx, CubeLut, CutoutOutputMode, CutoutPlacementPlan,
    DEFAULT_FINISH_PROXY_MAX_EDGE, FinishLiveRetouchSession, FinishLookPreset, FinishRecipe,
    FinishWorkingProxy, HSL_BAND_NAMES, Histogram256, ImageExportFormat, MaskLiveSurface,
    RetouchBrushKind, RetouchStroke, SeamBlendSpec, SmartExportOptions, ToneCurve,
    VisionAutoGradePatch, apply_finish_to_file, build_checkerboard_bgra_bytes,
    builtin_look_presets, clear_comfy_upload_cache, compute_auto_tone, compute_auto_white_balance,
    compute_image_oklab_stats, compute_transform_quad, default_kobo_looks_path,
    estimate_horizon_angle, eyedropper_white_balance, load_seam_mask_for_size,
    load_user_look_presets, parse_vision_auto_grade_response, project_homography_point,
    save_user_look_presets, smart_export_image, solve_unit_to_quad_homography,
    vision_auto_grade_json_schema, vision_auto_grade_system_prompt,
    InpaintStitchPlan, KoboTimeline, KoboVisionCritiqueResult, KoboVisionFixItem,
    KoboVisionFixTarget, KoboVisionReverseResult, MaskBrushMode, MaskStroke, MilestoneOp,
    OutpaintPadding, kobo_vision_critique_json_schema, kobo_vision_critique_system_prompt,
    kobo_vision_reverse_json_schema, kobo_vision_reverse_system_prompt, parse_kobo_vision_critique,
    parse_kobo_vision_reverse,
    ParamKind, SLASH_COMMAND_ALIASES, SLASH_COMMANDS, WorkflowRole,
    apply_cutout_placement_plan, apply_inpaint_stitch_plan,
    build_outpaint_canvas_and_mask_with_plan,
    candidates_for_command_slot, command_examples,
    compute_outpaint_padding_for_aspect, crop_image_to_png,
    extract_comfy_lint_segments, find_command_schema,
    format_edit_res_label, image_has_meaningful_alpha, import_images_into_session_gallery,
    is_comfy_lint_rule, is_supported_image_ext, lint_comfy_pose_subject, lint_comfy_prompt_card,
    lint_comfy_prompt_draft, next_non_destructive_sibling_path,
    parse_comfy_multiline_command, parse_edit_res_token, prepare_inpaint_crop_and_mask,
    prompt_has_pose_subject, resolve_comfy_erase_workflow, resolve_comfy_workflow_for_role,
    is_object_removal_workflow, workflows_for_erase, workflows_for_generative_inpaint,
    workflows_for_masked_inpaint, workflows_for_outpaint, workflows_for_role,
    DEFAULT_LOCAL_PROVIDER_ID, DECK_TRASH_DIR_NAME, DataspaceAddress, DeckItem,
    DeckMetaDiffEntry, DeckScope, DelimitedConfig,
    DiagramPalette, DiffSummary, DiscoveredServer, DiscoveryTargetKind, DivergeCard, DivergePreset,
    EditorialRedline, ErrorCategory, ErrorDomain, ExportFormat,
    FileBackupEntry, FileStatStamp, GrammarCommand, GrammarDialect, GrammarIssue, GrammarMode,
    GrammarSeverity, GuardStatus, GuardTripReason, GuideEntryKind, GuideJourney, GuideSearchHit,
    GuideStage, HarvestedShortcut, JinraiGrammarChecker, LiveAppStateSnapshot, PLAYBOOKS, Playbook,
    IntentOverride, JinraiConfig, JinraiSpellChecker, JinraiStore, LOCAL_MODEL_KEY_FAST,
    LOCAL_MODEL_KEY_PRECISION, LexiconEmbedCandidate,
    LexiconEntry,
    LexiconInstallOptions, LexiconPack,
    LexiconProgress, LexiconRegister, LexiconStore, LexiconSynonym, LlmProtocol,
    LlmProviderConfig, LoadedDeckDoc, LoadedHtmlDoc, LoadedPdfDoc, LoadedStructuredDoc,
    LoadedWordDoc, LoadedWorkbook, LocalModelKind, LocalSemanticCache, LocalSubnetInfo,
    MAX_AUTO_RENDER_IMAGES, MAX_WORKSPACE_PINS,
    MOODBOARD_FILENAME,
    ManuscriptStats, MarkdownNodeKind, MarkdownParagraph, MarkdownProseQuery,
    MarkdownSection, MarkdownSentence, MarkdownTree, MarkdownWord, parse_markdown_tree,
    splice_markdown_node,
    MatrixAxis, MatrixRunSpec, ModelProbeOutcome, ModelSamplingProfile, MoodFrame,
    OllamaClient, OllamaModelInfo, OmarchyPalette, OnlineClient, PIN_BUDGET_WARN_RATIO, WikimediaPhoto,
    ParsedPromptCard, PngComfyMeta, PredictiveContext, PreflightReport, ProjectScaffoldKind,
    ProjectTerm, PromptIntent,
    ProposedFileWrite, ProposedStructuredSplice, ProposedTablePatch, ProviderCapabilities,
    ProviderPreflightReport, VISION_HISTORY_IMAGE_TURNS, VISION_MAX_ATTACHMENTS_PER_TURN,
    VISION_MAX_EDGE_PX, VisionActionKind,
    QuoteWritePolicy, RULE_ACRONYM_FIRST_USE, RULE_CLARITY_BLOAT, RULE_CONFUSABLE_WORD,
    RULE_MARKDOWN_STRUCTURE, RULE_PROJECT_TYPO, RULE_STYLE_CONSISTENCY, RULE_STYLE_GUIDE,
    RULE_WORD_ECHO,
    RedlineDecision, RedlineSegment, RenderOverrides, RenderedImage, ResolvedPin, ReverseLookupHit,
    SearchHit, SecretsStore, SemanticEngineMode, SensoryTexture, SessionImageDescriptor,
    SessionRecord,
    SkillEntry, SlashCommandSpec, SparkCategory, StreamDelta, StreamGuard, StructuredFormat,
    StructuredTargetSlice, StructuredValidation, StyleGuideRules, SuggestionSource, TableFileKind,
    TableSheet,
    TableSnippetTarget, TableSortDir, TableSortSpec, RouteInput, TurnKind, TurnMode,
    TurnRecord, TurnRoute, ValidatedLlmAction,
    VimEffect, VimEngine,
    VimExAction, VimMode,
    WEB_FETCH_MAX_CHARS, WordWebConstellation, WordWebNode, WorkspaceDiskDiff, WorkspaceFileEntry,
    WorkspaceLayoutMode, WorkspaceMode,
    WorkspacePin, WorkspaceSearchHit, WorkspaceStyleBaseline, analyze_manuscript, analyze_prose,
    analyze_structured_doc,
    api_key_fingerprint, append_moodboard_note, append_moodboard_palette, append_moodboard_snippet,
    append_moodboard_visual, append_volatile_system_context, apply_structured_splice,
    apply_table_patch, apply_table_snippet, apply_text_or_markdown_splice,
    auto_feature_skills, build_ai_fit_prompt, build_ai_reverse_prompt,
    build_chapter_summary_prompt,
    build_compaction_messages, build_deck_context_for_llm, build_diverge_system_prompt,
    build_draw_system_prompt_with_context, build_effective_skill_system_message_for_turn,
    build_html_context_for_llm,
    build_lexicon_nuance_prompt, build_manuscript_context_pack, build_mood_strip_system_prompt,
    build_pdf_context_for_llm, build_pinned_context_system_message,
    build_prompt_draft_system_prompt, build_provider_preflight_report,
    build_structured_context_for_llm, build_vision_edit_rewrite_system_prompt,
    build_table_context_for_llm, build_validator_repair_prompt, build_word_doc_context_for_llm,
    build_workspace_system_prompt,
    build_app_guide_catalog, build_chart_dataset_from_sheet, build_guide_llm_system_prompt,
    build_preflight_report, build_proofread_system_prompt, build_vision_action_prompts,
    build_workspace_style_baseline,
    chat_once_provider,
    check_safe_autocorrect, compile_system_messages, complete_vim_ex_commands,
    compute_column_stats_for_rows,
    compute_filtered_sorted_rows, compute_ghost_suggestion, control_tooltip,
    count_deck_trash_for_session, delete_trashed_deck_image,
    create_empty_workspace_files, create_session_starter_workspace_in, decode_guide_uri_component,
    default_chart_columns, default_session_workspace_dir_in, default_workspaces_root,
    rename_session_workspace_folder,
    default_comfy_workflows_dir, default_diagrams_cache_dir, default_lexicon_db_path,
    default_local_models_dir, default_thumbs_cache_dir, derive_image_slug,
    detect_api_key_provider_mismatch,
    install_sample_comfy_workflows,
    detect_local_ipv4_subnet,
    detect_natural_rollback_intent, detect_natural_web_search_intent, detect_style_guide_register,
    detect_workspace_write_intent,
    diagnose_error, diff_deck_items, diff_file_against_backup, diff_workspace_stamps,
    discover_lan_servers, discover_local_servers, discover_user_skills,
    download_local_model,
    empty_deck_trash_for_session,
    enforce_global_online_gate, ensure_pose_subject_placeholder,
    ensure_cached_diagram_png, ensure_fresh_oauth_credential, ensure_moodboard,
    ensure_thumbnail, estimate_reading_minutes, excel_col_letter, expand_tilde_path,
    export_manuscript_markdown, export_workbook_to_path, export_workspace_document,
    extract_best_snippet, extract_dataspace_addresses, extract_direct_render_fallback_prompt,
    extract_diverge_cards, extract_image_time_hhmm,
    extract_file_proposals, extract_file_proposals_with_fallback, extract_latest_prompt_card,
    extract_local_file_paths, extract_markdown_prose_slice, extract_markdown_tables_as_csv, extract_mood_frames,
    extract_png_comfy_meta, extract_prompt_cards, extract_structured_prompt_cards,
    extract_validated_llm_actions, inspect_command_at_cursor,
    extract_sentence_at_cursor, extract_session_turn_images, extract_session_vocab,
    extract_structured_splices, extract_table_patch_errors, extract_table_patches,
    extract_table_snippet, extract_workflow_from_filename, filter_changelog, filter_slash_commands,
    find_markdown_section, find_mentioned_workspace_file, find_session_image_by_hint, format_compact_tokens, format_dataspace_ident,
    format_grammar_report_markdown, format_guide_grounded_footer, format_instant_guide_markdown,
    format_local_iso_minute, format_local_iso_minute_from_ns, format_local_timeline_stamp,
    format_rendered_images_markdown, format_structured_document, format_table_patch_json,
    format_voice_analytics_markdown, format_web_search_context_for_llm, format_wikimedia_photos_markdown, has_pdftoppm,
    index_markdown_paragraphs, index_markdown_sections, index_paragraph_sentences,
    index_sentence_words, infer_image_role, install_lexicon_with_options, is_binary_workspace_path, is_deck_path,
    is_html_path,
    is_local_model_installed, is_local_or_lan_url, is_ollama_cloud_model, is_standard_cloud_preset,
    is_manuscript_workspace, is_pdf_path, is_readonly_doc_path,
    is_reverse_lookup_query,
    is_structured_path, is_table_path,
    is_tls_cert_error, is_unusable_model_error, is_valid_backup_snapshot, is_word_doc_path,
    join_dataspace_segment,
    layout_word_web_constellation,
    list_comfy_session_images,
    list_comfy_workflows, list_file_backups, list_provider_models, list_workspace_files,
    list_workspace_trash, trash_workspace_file,
    restore_trashed_workspace_file, delete_trashed_workspace_file, empty_workspace_trash,
    TrashedWorkspaceFile,
    load_deck_file, load_html_file, load_omarchy_palette, load_pdf_file, load_word_doc_file,
    load_workbook_file, local_model_disk_bytes,
    lookup_cached_thumbnail, match_replacement_case, match_word_case, materialize_markdown_diagrams,
    merge_reverse_hits_hybrid, model_family_hint,
    extract_inline_think_blocks, normalize_assistant_output, normalize_draw_prompt_reply,
    normalize_markdown_structure,
    normalize_lexicon_ai_markdown, normalize_structured_table_patch_reply,
    ollama::DEFAULT_OLLAMA_URL,
    parse_ai_fit_response, parse_ai_reverse_response, parse_board_args, parse_changelog, parse_chart_command, parse_deck_matrix_args,
    parse_diverge_args, parse_export_args, parse_grammar_args,
    parse_html_document, parse_image_prompt_update, parse_mood_args, parse_pasted_delimited_grid,
    parse_render_overrides, parse_search_snippet, parse_slash_command,
    parse_style_guide_banned_words, parse_style_guide_rules, parse_style_guide_target_words,
    parse_table_snippet_target,
    path_to_file_uri, route_turn,
    probe_provider_model_capabilities, probe_provider_models_batch,
    provider_browser_auth_kind,
    provider_capabilities_with_probes, provider_console_key_url, provider_setup_guide,
    prune_history_message_images,
    quantize_l2_normalized, rasterize_svg_to_png_bytes, read_style_guide,
    read_workspace_file,
    relative_luminance, rename_session_image_folder, render_chart_to_svg,
    render_pdf_page_image,
    repeat_penalty_warning,
    replace_url_host_preserving_port_path, resolve_comfy_workflow, resolve_structured_targets,
    resolve_workspace_path,
    resolve_workspace_pin, restore_file_from_backup, restore_trashed_deck_image, roll_spark,
    run_browser_oauth_pkce, sanitize_active_comfy_prompt, sanitize_draw_render_cards,
    sanitize_lexicon_error_for_ui, sanitize_session_folder,
    scaffold_manuscript_workspace,
    scaffold_project_workspace, scan_deck_items, scan_workspace_file_stamps,
    search_manuscript_continuity, search_prompt_history, serialize_sheet_delimited,
    should_inject_active_comfy_prompt,
    splice_markdown_prose_slice, stream_provider_chat, strip_file_anchor, strip_file_proposal_blocks,
    strip_reverse_query_prefix, timeline_needs_date,
    strip_markdown_to_plain_text,
    suggest_completions, table_patch_json_schema,
    token_at_cursor, trash_deck_image, unified_diff, upsert_chapter_summary,
    word_span_at_cursor, write_workbook_file_with_backup, write_workbook_file_with_source,
    write_workspace_file, write_workspace_file_with_source,
};
use regex::RegexBuilder;
use tokio::sync::mpsc;

mod comfy;
mod dataspace;
mod helpers;
mod init;
mod kbd_nav;
mod keybindings;
mod kobo;
mod kobo_finish;
mod llm;
mod prompt_ux;
mod semantic;
mod sessions;
mod slash_commands;
mod state;
mod table_engine;
mod ui;
mod workspace;
#[cfg(test)]
mod tests;

pub(crate) use helpers::*;
pub(crate) use kbd_nav::*;
pub(crate) use kobo_finish::{bgra_to_render_image, kobo_wheel_step_dir};
#[cfg(test)]
pub(crate) use keybindings::bind_keys;
pub(crate) use keybindings::{bind_keys_with_overrides, sc_hint};
pub(crate) use slash_commands::SlashPromptPrep;
pub(crate) use state::*;

gpui_kit::actions!(
    jinrai,
    [
        SendPrompt,
        SendDirectSearch,
        StopGeneration,
        ClearPrompt,
        EditLastEntry,
        CopyLastReply,
        YankLastReply,
        PullLastResult,
        JumpResultsBottom,
        DeleteLastEntry,
        CompactSession,
        ToggleSkillsModal,
        ToggleThemeMode,
        FocusApiInput,
        FocusModelSelect,
        FocusSessionSelect,
        CycleCtx,
        ResetCtx,
        CycleTemp,
        ResetTemp,
        CycleRepeat,
        ResetRepeat,
        ToggleSidebar,
        ToggleTimeline,
        ToggleDocColumn,
        ToggleCollageLayout,
        ExpandActivePane,
        PrevWorkspaceDoc,
        NextWorkspaceDoc,
        PrevDeckView,
        NextDeckView,
        ToggleWorkspacePanel,
        OpenWorkspaceFiles,
        DataspaceBreadthPrev,
        DataspaceBreadthNext,
        DataspaceDepthAscend,
        DataspaceDepthDescend,
        InsertDataspacePath,
        InsertFullDataspacePath,
        EditActiveWorkspaceDoc,
        EditActiveStructuredSnippet,
        ApproveWorkspaceEdit,
        ApproveAllWorkspaceEdits,
        RejectWorkspaceEdit,
        ToggleMarkdownMode,
        ToggleBriefMode,
        ToggleImagesMode,
        ToggleThinking,
        ToggleDiffusion,
        ToggleOnline,
        ToggleComfyModal,
        ToggleConfigBarMode,
        ToggleNegativePromptPopover,
        RenderLatestPrompt,
        SendDirectComfy,
        OpenFindBar,
        OpenGlobalSearch,
        OpenHistorySearch,
        HistoryPrev,
        HistoryNext,
        OpenPredictive,
        OpenLexicon,
        OpenActiveBreadcrumb,
        ReturnPreviousDoc,
        FocusNextRegion,
        FocusPrevRegion,
        AcceptSuggestion,
        HelpPrevTab,
        CloseOverlay,
        PopupNavDown,
        PopupNavUp,
        DeleteWordBackward,
        DeleteLineStart,
        NewSession,
        DuplicateSession,
        DeleteSession,
        RenameSession,
        MoveSessionUp,
        MoveSessionDown,
        PrevSession,
        NextSession,
        PreloadModel,
        RefreshModels,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        ShowShortcuts,
        CycleHelp,
        ToggleZenMode,
        ToggleKoboMode,
        OpenZenReferencePicker,
        ToggleAiDrawer,
        SaveWorkspaceDoc,
        ApplyGrammarFix0,
        ApplyGrammarFix1,
        ApplyGrammarFix2,
        IgnoreGrammarRuleAtCursor,
        LearnWordProjectAtCursor,
        IgnoreWordSessionAtCursor,
        ToggleVimMode,
        ToggleSpellcheck,
        ToggleGrammar,
        CycleGrammarMode,
        NextWritingIssue,
        PrevWritingIssue,
        Quit,
    ]
);

impl Render for JinraiApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.prompt.triage_focused =
            self.prompt.triage_open && self.prompt.triage_focus.is_focused(window);
        self.apply_pending_autocorrect(window, cx);
        self.sync_model_bar_selects(window, cx);
        self.sync_deck_selects(window, cx);
        self.sync_lexicon_selects(window, cx);
        self.sync_lexicon_scroll_state();
        self.sync_results_scroll_state();
        self.sync_deck_scroll_state(cx);
        self.flush_pending_doc_scrolls(window, cx);
        if !self.results.markdown_formatted && self.doc.raw_dirty {
            let raw_content = self.active_doc_raw_text();
            self.doc.raw_state.update(cx, |st, cx| {
                st.set_value(raw_content, window, cx);
            });
            self.doc.raw_dirty = false;
        }
        let bg = cx.theme().background;
        let border = cx.theme().border;
        let muted_fg = cx.theme().muted_foreground;
        let sidebar_w = self.layout.sidebar_width;
        let doc_w = self.layout.doc_width;

        let workspace_body = if self.layout.collage_mode && self.layout.doc_col_open {
            self.render_collage_workspace(cx).into_any_element()
        } else if self.layout.maximized_pane == Some(MaximizedPane::Document)
            && self.layout.doc_col_open
        {
            div()
                .size_full()
                .child(self.render_doc_column(cx))
                .into_any_element()
        } else if self.layout.maximized_pane == Some(MaximizedPane::Deck)
            && self.layout.collage_mode
        {
            div()
                .size_full()
                .child(self.render_deck_pane(cx))
                .into_any_element()
        } else {
            let show_right = (self.layout.doc_col_open || self.layout.collage_mode)
                && !matches!(
                    self.layout.maximized_pane,
                    Some(MaximizedPane::Results | MaximizedPane::Prompt)
                );
            let show_deck_solo = self.layout.collage_mode && !self.layout.doc_col_open;
            div()
                .size_full()
                .flex()
                .flex_row()
                .child(div().flex_1().min_w_0().h_full().child(self.render_chat_column(cx)))
                .when(show_right, |el| {
                    el.child(
                        div()
                            .id("doc-resize-bar")
                            .h_full()
                            .w(px(6.))
                            .bg(bg)
                            .border_l_1()
                            .border_color(border)
                            .cursor_col_resize()
                            .flex()
                            .items_center()
                            .justify_center()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                                    if ev.click_count >= 2 {
                                        this.layout.doc_width = 460.0;
                                        this.layout.active_resize = None;
                                        this.persist_session_layout();
                                        cx.notify();
                                        return;
                                    }
                                    this.layout.active_resize =
                                        Some((ResizeKind::Doc, ev.position, this.layout.doc_width));
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                            .child(
                                div()
                                    .w(px(2.))
                                    .h(px(28.))
                                    .rounded_full()
                                    .bg(muted_fg.opacity(0.35)),
                            ),
                    )
                    .child(div().w(px(doc_w)).h_full().child(if show_deck_solo {
                        self.render_deck_pane(cx).into_any_element()
                    } else {
                        self.render_doc_column(cx).into_any_element()
                    }))
                })
                .into_any_element()
        };

        let body_bounds_cell = self.layout.workspace_body_bounds.clone();
        let right_column = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(self.render_model_bar(cx))
            .child(self.render_response_header(cx))
            .when(self.results.global_search_open, |el| {
                el.child(self.render_global_search_panel(cx))
            })
            .child(
                div()
                    .id("jinrai-workspace-body")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .on_prepaint(move |b, _, _| body_bounds_cell.set(b))
                    .child(workspace_body),
            );

        let main_split = div()
            .size_full()
            .flex()
            .flex_row()
            .when(self.layout.sidebar_open, |el| {
                el.child(div().w(px(sidebar_w)).h_full().child(self.render_sidebar(cx)))
                    .child(
                        div()
                            .id("sidebar-resize-bar")
                            .h_full()
                            .w(px(6.))
                            .bg(bg)
                            .border_r_1()
                            .border_color(border)
                            .cursor_col_resize()
                            .flex()
                            .items_center()
                            .justify_center()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                                    if ev.click_count >= 2 {
                                        this.layout.sidebar_width = 220.0;
                                        this.layout.active_resize = None;
                                        this.persist_session_layout();
                                        cx.notify();
                                        return;
                                    }
                                    this.layout.active_resize = Some((
                                        ResizeKind::Sidebar,
                                        ev.position,
                                        this.layout.sidebar_width,
                                    ));
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                            .child(
                                div()
                                    .w(px(2.))
                                    .h(px(28.))
                                    .rounded_full()
                                    .bg(muted_fg.opacity(0.35)),
                            ),
                    )
            })
            .child(right_column);

        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .key_context("Jinrai")
            .track_focus(&self.root_focus_handle)
            .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                if this.overlays.swallow_next_keydown {
                    this.overlays.swallow_next_keydown = false;
                    cx.stop_propagation();
                    return;
                }
                let ks = &ev.keystroke;
                if (this.lexicon.open
                    || this.overlays.help_modal.is_some()
                    || this.overlays.about_modal_open
                    || this.comfy.negative_popover_open.is_some()
                    || this.overlays.image_context_menu.is_some()
                    || this.overlays.word_web_context_menu.is_some()
                    || this.overlays.spark_context_menu.is_some()
                    || this.overlays.timeline_context_menu.is_some()
                    || this.overlays.kobo_milestone_context_menu.is_some()
                    || this.overlays.workspace_context_menu.is_some()
                    || this.overlays.image_lightbox.is_some()
                    || this.overlays.pending_clear_history.is_some()
                    || this.overlays.pending_delete_turn.is_some()
                    || this.overlays.pending_fork_turn.is_some()
                    || this.overlays.pending_delete_session.is_some()
                    || this.overlays.pending_delete_provider.is_some())
                    && (ks.key == "escape"
                        || crate::keybindings::keystroke_matches_action(
                            "close_overlay_alt",
                            ks,
                            &this.config.keybindings,
                        ))
                {
                    this.overlays.kbd_focus = None;
                    this.overlays.kbd_focus_return = None;
                    this.close_overlays(window, cx);
                    cx.stop_propagation();
                    return;
                }
                // Lexicon scoped shortcuts (customizable via [keybindings]: Alt+R Register, Ctrl+E Expand Definitions)
                if this.lexicon.open && !this.lexicon.help_open {
                    if crate::keybindings::keystroke_matches_action(
                        "lexicon_cycle_register",
                        ks,
                        &this.config.keybindings,
                    ) {
                        this.cycle_lexicon_register(cx);
                        this.refocus_lexicon_popover(window, cx);
                        cx.stop_propagation();
                        return;
                    }
                    if crate::keybindings::keystroke_matches_action(
                        "lexicon_expand_defs",
                        ks,
                        &this.config.keybindings,
                    ) {
                        if this.lexicon.mode == LexiconMode::Synonyms {
                            this.lexicon.tab_full_def = !this.lexicon.tab_full_def;
                            cx.notify();
                        }
                        cx.stop_propagation();
                        return;
                    }
                }
                // Esc while in chrome focus ring (no modal/overlay) snaps cleanly back to Prompt
                if this.overlays.kbd_focus.is_some()
                    && this.overlays.active_picker.is_none()
                    && !this.has_blocking_modal_overlay()
                    && (ks.key == "escape"
                        || crate::keybindings::keystroke_matches_action(
                            "close_overlay_alt",
                            ks,
                            &this.config.keybindings,
                        ))
                {
                    this.kbd_focus_clear_to_prompt(window, cx);
                    cx.stop_propagation();
                    return;
                }
                // Tab / Shift+Tab inside chrome focus ring, Lexicon, or trapped modals
                if ks.key == "tab"
                    && !ks.modifiers.control
                    && !ks.modifiers.alt
                    && !ks.modifiers.platform
                    && this.kbd_focus_should_capture_tab(window, cx)
                {
                    if this.kbd_focus_step_control(!ks.modifiers.shift, window, cx) {
                        cx.stop_propagation();
                        return;
                    }
                }
                // Space / Enter activates the currently focused non-text chrome/breadcrumb/modal control
                if (ks.key == "space" || ks.key == "enter")
                    && !ks.modifiers.control
                    && !ks.modifiers.alt
                    && !ks.modifiers.platform
                    && !ks.modifiers.shift
                    && this.kbd_focus_should_capture_activate(window, cx)
                {
                    if this.kbd_focus_activate(window, cx) {
                        cx.stop_propagation();
                        return;
                    }
                }
                if this.overlays.image_lightbox.is_some()
                    && this.overlays.image_context_menu.is_none()
                    && this.handle_lightbox_keydown(ev, window, cx)
                {
                    cx.stop_propagation();
                    return;
                }
                // Note: Kōbō keyboard shortcuts are dispatched in bubble phase on
                // `jinrai-kobo-workspace`'s `.on_key_down` (with strict allowlist focus),
                // NEVER in root `capture_key_down`, so child text inputs inside Kōbō
                // can never have keystrokes hijacked.
                // Phase 1.1A #15: Single-key triage shortcuts ONLY when Triage Walk Bar itself has focus
                // (never steals typing while Prompt editor has focus!).
                if this.prompt.triage_open
                    && this.prompt.triage_focus.is_focused(window)
                    && !this.has_blocking_modal_overlay()
                    && !this.has_open_dropdown(cx)
                    && this.handle_triage_keydown(ev, window, cx)
                {
                    cx.stop_propagation();
                }
            }))
            .on_modifiers_changed(cx.listener(|this, ev: &ModifiersChangedEvent, _, cx| {
                let alt_only = ev.modifiers.alt
                    && !ev.modifiers.control
                    && !ev.modifiers.platform
                    && !ev.modifiers.shift;
                if this.prompt.alt_held != alt_only {
                    this.prompt.alt_held = alt_only;
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    let mut changed = false;
                    if this.overlays.kbd_focus.take().is_some() {
                        this.overlays.kbd_focus_return = None;
                        changed = true;
                    }
                    if this.lexicon.open {
                        this.lexicon.open = false;
                        this.focus_after_overlay(window, cx);
                        changed = true;
                    }
                    if this.prompt.predictive_popup_open {
                        this.prompt.predictive_popup_open = false;
                        this.prompt.predictive_items.clear();
                        changed = true;
                    }
                    if !this.root_focus_handle.contains_focused(window, cx) {
                        this.root_focus_handle.focus(window, cx);
                    }
                    if changed {
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                if this.handle_modal_drag_move(ev, cx) {
                    return;
                }
                if this.handle_lexicon_resize_move(ev, cx) {
                    return;
                }
                if this.handle_popover_resize_move(ev, cx) {
                    return;
                }
                let Some((kind, start_pos, start_size)) = this.layout.active_resize else {
                    if this.has_open_dropdown(cx) || this.has_blocking_modal_overlay() {
                        this.dismiss_grammar_hover(cx);
                    } else if !ev.dragging() {
                        this.update_grammar_hover(ev.position, cx);
                    }
                    return;
                };
                if !ev.dragging() {
                    this.layout.active_resize = None;
                    this.persist_session_layout();
                    cx.notify();
                    return;
                }
                let cur = ev.position;
                let body_b = this.layout.workspace_body_bounds.get();
                let body_w: f32 = body_b.size.width.into();
                let body_h: f32 = body_b.size.height.into();
                let zen_b = this.layout.zen_body_bounds.get();
                let zen_w: f32 = zen_b.size.width.into();
                let safety_floor = 72.0_f32;
                match kind {
                    ResizeKind::Sidebar => {
                        let dx: f32 = (cur.x - start_pos.x).into();
                        let max_sidebar = if body_w > 120.0 {
                            (body_w + this.layout.sidebar_width - 200.0).max(420.0)
                        } else {
                            960.0
                        };
                        this.layout.sidebar_width = (start_size + dx).clamp(160.0, max_sidebar);
                    }
                    ResizeKind::Doc => {
                        let dx: f32 = (start_pos.x - cur.x).into();
                        let max_doc = if body_w > 120.0 {
                            (body_w - safety_floor).max(320.0)
                        } else {
                            1600.0
                        };
                        this.layout.doc_width = (start_size + dx).clamp(240.0, max_doc);
                    }
                    ResizeKind::Prompt => {
                        let dy: f32 = (start_pos.y - cur.y).into();
                        let max_prompt = if body_h > 120.0 {
                            (body_h - safety_floor).max(240.0)
                        } else {
                            1200.0
                        };
                        this.layout.prompt_height = (start_size + dy).clamp(96.0, max_prompt);
                    }
                    ResizeKind::ZenCompanion => {
                        let dx: f32 = (cur.x - start_pos.x).into();
                        let max_zen = if zen_w > 240.0 {
                            (zen_w - safety_floor).max(420.0)
                        } else {
                            1400.0
                        };
                        this.layout.zen_companion_width = (start_size + dx).clamp(220.0, max_zen);
                    }
                    ResizeKind::ZenReference => {
                        let dx: f32 = (start_pos.x - cur.x).into();
                        let max_zen = if zen_w > 240.0 {
                            (zen_w - safety_floor).max(420.0)
                        } else {
                            1400.0
                        };
                        this.layout.zen_ref_width = (start_size + dx).clamp(220.0, max_zen);
                    }
                    ResizeKind::Timeline => {
                        let dy: f32 = (start_pos.y - cur.y).into();
                        let max_tl = if body_h > 120.0 {
                            (body_h - safety_floor).max(260.0)
                        } else {
                            640.0
                        };
                        this.layout.timeline_height = (start_size + dy).clamp(148.0, max_tl);
                    }
                }
                cx.notify();
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.disarm_pointer_release_shield(cx);
                    this.finish_lexicon_resize(cx);
                    this.finish_popover_resize(cx);
                    if this.layout.active_resize.take().is_some() {
                        this.persist_session_layout();
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.finish_lexicon_resize(cx);
                    this.finish_popover_resize(cx);
                    if this.layout.active_resize.take().is_some() {
                        this.persist_session_layout();
                        cx.notify();
                    }
                }),
            )
            .capture_action(cx.listener(|this, _: &InputPaste, window, cx| {
                if this.try_paste_clipboard_image_into_prompt(window, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, window, cx| {
                if this.route_popover_nav(true, window, cx)
                    || this.has_non_picker_blocking_dropdown()
                    || this.handle_prompt_vim_arrow("down", window, cx)
                {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveUp, window, cx| {
                if this.route_popover_nav(false, window, cx)
                    || this.has_non_picker_blocking_dropdown()
                    || this.handle_prompt_vim_arrow("up", window, cx)
                {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &MovePageDown, window, cx| {
                if this.route_popover_nav(true, window, cx)
                    || this.has_non_picker_blocking_dropdown()
                {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &MovePageUp, window, cx| {
                if this.route_popover_nav(false, window, cx)
                    || this.has_non_picker_blocking_dropdown()
                {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveLeft, window, cx| {
                if this.route_popover_lock_horizontal_nav(window, cx)
                    || this.has_non_picker_blocking_dropdown()
                    || this.handle_prompt_vim_arrow("left", window, cx)
                {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveRight, window, cx| {
                if this.route_popover_lock_horizontal_nav(window, cx)
                    || this.has_non_picker_blocking_dropdown()
                    || this.handle_prompt_vim_arrow("right", window, cx)
                {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, ev: &InputEnter, window, cx| {
                if ev.secondary || ev.shift {
                    return;
                }
                if this.route_popover_accept(window, cx)
                    || this.has_non_picker_blocking_dropdown()
                {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &SendDirectComfy, window, cx| {
                if this.active_keyboard_popover(window, cx) == Some(ActivePopover::Lexicon) {
                    this.trigger_lexicon_ai_reverse_shortcut(window, cx);
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &IndentInline, window, cx| {
                if this.route_popover_tab(window, cx)
                    || this.has_non_picker_blocking_dropdown()
                    || gpui_kit::base::GlobalState::is_in_deferred_context(cx)
                {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &InputBackspace, window, cx| {
                if this.has_non_picker_blocking_dropdown() {
                    cx.stop_propagation();
                    return;
                }
                if this.active_keyboard_popover(window, cx) == Some(ActivePopover::ZenRedline) {
                    this.resolve_zen_redline_active(false, window, cx);
                    cx.stop_propagation();
                    return;
                }
                if this.active_keyboard_popover(window, cx).is_none()
                    && this.prompt.input.read(cx).focus_handle(cx).is_focused(window)
                    && this.try_undo_last_autocorrect(window, cx)
                {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &InputDelete, window, cx| {
                if this.has_non_picker_blocking_dropdown() {
                    cx.stop_propagation();
                    return;
                }
                if this.active_keyboard_popover(window, cx) == Some(ActivePopover::ZenRedline) {
                    this.resolve_zen_redline_active(false, window, cx);
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &InputEscape, window, cx| {
                let any_overlay = this.overlays.active_picker.is_some()
                    || this.overlays.image_context_menu.is_some()
                    || this.overlays.word_web_context_menu.is_some()
                    || this.overlays.spark_context_menu.is_some()
                    || this.overlays.timeline_context_menu.is_some()
                    || this.overlays.kobo_milestone_context_menu.is_some()
                    || this.overlays.workspace_context_menu.is_some()
                    || this.overlays.image_lightbox.is_some()
                    || this.comfy.negative_popover_open.is_some()
                    || this.deck.matrix_menu_open
                    || this.overlays.pending_delete_turn.is_some()
                    || this.overlays.pending_fork_turn.is_some()
                    || this.overlays.pending_delete_session.is_some()
                    || this.overlays.pending_delete_provider.is_some()
                    || this.overlays.pending_clear_history.is_some()
                    || this.overlays.help_modal.is_some()
                    || this.overlays.about_modal_open
                    || this.workspace.zen_redline.is_some()
                    || this.ai_drawer.busy
                    || this.ai_drawer.open
                    || this.comfy.modal_open
                    || this.overlays.skills_modal_open
                    || this.overlays.font_modal_open
                    || this.workspace.panel_open
                    || this.lexicon.open
                    || this.prompt.history_popup_open
                    || this.prompt.predictive_popup_open
                    || !this.prompt.slash_matches.is_empty()
                    || this.results.global_search_open
                    || this.results.find_bar_open
                    || this.renaming_session
                    || this.prompt.armed_action.is_some()
                    || this.prompt.editing_turn.is_some()
                    || this.doc.active_table_editor.as_ref().is_some_and(|te| te.editing_cell)
                    || (this.prompt.vim_enabled && this.prompt.vim.mode != VimMode::Normal)
                    || this.llm.busy
                    || this.comfy.busy
                    || !this.comfy.queue.is_empty();
                if any_overlay {
                    this.close_overlays(window, cx);
                    cx.stop_propagation();
                }
            }))
            .on_action(cx.listener(|this, _: &SendPrompt, window, cx| {
                if this.has_open_dropdown(cx) {
                    return;
                }
                if this.comfy.negative_popover_open.is_some() {
                    this.save_negative_prompt_from_popover(true, window, cx);
                } else if this
                    .prompt
                    .armed_action
                    .as_ref()
                    .is_some_and(|a| a.dropdown_open || a.focused_slot.is_some())
                {
                    if this
                        .prompt
                        .armed_action
                        .as_ref()
                        .is_some_and(|a| a.dropdown_open)
                    {
                        this.commit_armed_action_dropdown(None, window, cx);
                    }
                    this.confirm_armed_action_bar(window, cx);
                } else if this.ai_drawer.open {
                    this.submit_ai_drawer(window, cx);
                } else if this.layout.kobo_mode {
                    if this
                        .kobo
                        .milestone_prompt_input
                        .read(cx)
                        .focus_handle(cx)
                        .is_focused(window)
                        && let Some(nid) = this.kobo.inspected_milestone_id.clone()
                    {
                        this.kobo_timeline_apply_milestone_edit(&nid, false, cx);
                    } else {
                        this.kobo_run_active_tool(window, cx);
                    }
                } else if this.layout.zen_mode && this.workspace.editing_file.is_some() {
                    this.save_ws_file_from_prompt(false, false, window, cx);
                } else {
                    this.send_prompt(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SendDirectSearch, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.send_direct_search_from_prompt(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &StopGeneration, _, cx| {
                if this.has_open_dropdown(cx) {
                    return;
                }
                if this.ai_drawer.busy {
                    this.stop_ai_drawer(cx);
                } else {
                    this.stop_generation(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ClearPrompt, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.clear_prompt_undoable(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &EditLastEntry, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.start_edit_last_entry(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &CopyLastReply, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.smart_copy_or_last_reply(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &YankLastReply, _, cx| {
                if !this.has_open_dropdown(cx) {
                    this.copy_last_reply(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PullLastResult, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.pull_last_result_into_prompt(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &JumpResultsBottom, _, cx| {
                if !this.has_open_dropdown(cx) {
                    this.jump_results_to_bottom(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &DeleteLastEntry, _, cx| {
                if !this.has_open_dropdown(cx) {
                    this.request_delete_last_entry(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &CompactSession, _, cx| {
                if !this.has_open_dropdown(cx) {
                    this.compact_session(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleSkillsModal, window, cx| {
                if !this.has_open_dropdown(cx)
                    && (this.overlays.skills_modal_open || !this.has_blocking_modal_overlay())
                {
                    this.toggle_skills_modal_in_window(Some(window), cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleThemeMode, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.toggle_theme_mode(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &FocusApiInput, window, cx| {
                if !this.has_open_dropdown(cx) && !this.has_blocking_modal_overlay() {
                    this.open_providers_modal(ProvidersModalTab::Llm, Some(window), cx);
                }
            }))
            .on_action(cx.listener(|this, _: &FocusModelSelect, window, cx| {
                if this.overlays.active_picker == Some(PickerKind::Model) {
                    this.close_picker(window, cx);
                } else if !this.has_open_dropdown(cx) && !this.has_blocking_modal_overlay() {
                    this.open_picker(PickerKind::Model, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &FocusSessionSelect, window, cx| {
                if this.overlays.active_picker == Some(PickerKind::Session) {
                    this.close_picker(window, cx);
                } else if !this.has_open_dropdown(cx) && !this.has_blocking_modal_overlay() {
                    this.open_picker(PickerKind::Session, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &CycleCtx, _, cx| {
                if !this.has_open_dropdown(cx) && !this.has_blocking_modal_overlay() {
                    this.cycle_ctx(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ResetCtx, _, cx| {
                if !this.has_open_dropdown(cx) && !this.has_blocking_modal_overlay() {
                    this.reset_ctx(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &CycleTemp, _, cx| {
                if !this.has_open_dropdown(cx) && !this.has_blocking_modal_overlay() {
                    this.cycle_temp(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ResetTemp, _, cx| {
                if !this.has_open_dropdown(cx) && !this.has_blocking_modal_overlay() {
                    this.reset_temp(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &CycleRepeat, window, cx| {
                if this.lexicon.open && !this.lexicon.help_open {
                    this.cycle_lexicon_register(cx);
                    this.refocus_lexicon_popover(window, cx);
                    return;
                }
                if !this.has_open_dropdown(cx) && !this.has_blocking_modal_overlay() {
                    this.cycle_repeat(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ResetRepeat, _, cx| {
                if !this.has_open_dropdown(cx) && !this.has_blocking_modal_overlay() {
                    this.reset_repeat(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| {
                if !this.has_open_dropdown(cx) && !this.has_blocking_modal_overlay() {
                    this.toggle_sidebar(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleTimeline, window, cx| {
                if !this.has_open_dropdown(cx)
                    && !this.has_blocking_modal_overlay()
                    && !this.layout.zen_mode
                {
                    this.toggle_timeline(Some(window), cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleDocColumn, _, cx| {
                if this.has_open_dropdown(cx) || this.has_blocking_modal_overlay() {
                    return;
                }
                if this.layout.zen_mode {
                    this.layout.zen_preview_open = !this.layout.zen_preview_open;
                    if this.layout.zen_preview_open {
                        this.refresh_active_zen_reference(cx);
                    } else {
                        cx.notify();
                    }
                } else if this.layout.kobo_mode {
                    this.kobo.inspector_open = !this.kobo.inspector_open;
                    cx.notify();
                } else {
                    this.toggle_doc_column(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleCollageLayout, _, cx| {
                if !this.has_open_dropdown(cx) && !this.has_blocking_modal_overlay() {
                    this.toggle_collage_layout(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ExpandActivePane, window, cx| {
                if !this.has_open_dropdown(cx) && !this.has_blocking_modal_overlay() {
                    this.expand_or_restore_active_pane(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PrevWorkspaceDoc, window, cx| {
                if !this.has_open_dropdown(cx) && !this.has_blocking_modal_overlay() {
                    this.cycle_workspace_doc(-1, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &NextWorkspaceDoc, window, cx| {
                if !this.has_open_dropdown(cx) && !this.has_blocking_modal_overlay() {
                    this.cycle_workspace_doc(1, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PrevDeckView, _, cx| {
                if !this.has_open_dropdown(cx) && !this.has_blocking_modal_overlay() {
                    this.cycle_deck_view(-1, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &NextDeckView, _, cx| {
                if !this.has_open_dropdown(cx) && !this.has_blocking_modal_overlay() {
                    this.cycle_deck_view(1, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleWorkspacePanel, window, cx| {
                if !this.has_open_dropdown(cx)
                    && (this.workspace.panel_open || !this.has_blocking_modal_overlay())
                {
                    this.toggle_workspace_panel(Some(window), cx);
                }
            }))
            .on_action(cx.listener(|this, _: &OpenWorkspaceFiles, window, cx| {
                if this.has_open_dropdown(cx) || this.has_blocking_modal_overlay() {
                    return;
                }
                if this.workspace.dir.is_some() && !this.workspace.files.is_empty() {
                    if !this.layout.zen_mode && !this.layout.doc_col_open {
                        this.toggle_doc_column(cx);
                    }
                    this.open_picker(PickerKind::WorkspaceDoc, window, cx);
                } else if !this.workspace.panel_open {
                    this.toggle_workspace_panel(Some(window), cx);
                }
            }))
            .on_action(cx.listener(|this, _: &DataspaceBreadthPrev, window, cx| {
                if this.has_open_dropdown(cx) {
                    return;
                }
                if this.lexicon.open {
                    if !this.lexicon.history.is_empty() {
                        this.lexicon_go_back(window, cx);
                        this.refocus_lexicon_popover(window, cx);
                    }
                    return;
                }
                if this.has_blocking_modal_overlay() {
                    return;
                }
                if this.config.ui.dataspace_arrows.eq_ignore_ascii_case("tree") {
                    this.dataspace_step_depth(true, window, cx);
                } else {
                    this.dataspace_step_breadth(-1, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &DataspaceBreadthNext, window, cx| {
                if this.has_open_dropdown(cx) {
                    return;
                }
                if this.lexicon.open {
                    if this.lexicon.web_mode && !this.lexicon.web_nodes.is_empty() {
                        this.step_into_lexicon_web_node(this.lexicon.selected_idx, window, cx);
                        this.refocus_lexicon_popover(window, cx);
                    }
                    return;
                }
                if this.has_blocking_modal_overlay() {
                    return;
                }
                if this.config.ui.dataspace_arrows.eq_ignore_ascii_case("tree") {
                    this.dataspace_step_depth(false, window, cx);
                } else {
                    this.dataspace_step_breadth(1, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &DataspaceDepthAscend, window, cx| {
                if this.has_open_dropdown(cx) || this.has_blocking_modal_overlay() {
                    return;
                }
                if this.config.ui.dataspace_arrows.eq_ignore_ascii_case("tree") {
                    this.dataspace_step_breadth(-1, window, cx);
                } else {
                    this.dataspace_step_depth(true, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &DataspaceDepthDescend, window, cx| {
                if this.has_open_dropdown(cx) || this.has_blocking_modal_overlay() {
                    return;
                }
                if this.config.ui.dataspace_arrows.eq_ignore_ascii_case("tree") {
                    this.dataspace_step_breadth(1, window, cx);
                } else {
                    this.dataspace_step_depth(false, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &InsertDataspacePath, window, cx| {
                if !this.has_open_dropdown(cx) && !this.has_blocking_modal_overlay() {
                    this.insert_focused_dataspace_path(false, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &InsertFullDataspacePath, window, cx| {
                if !this.has_open_dropdown(cx) && !this.has_blocking_modal_overlay() {
                    this.insert_focused_dataspace_path(true, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &EditActiveWorkspaceDoc, window, cx| {
                if !this.has_open_dropdown(cx) && !this.has_blocking_modal_overlay() {
                    this.start_edit_ws_file_in_prompt(None, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &EditActiveStructuredSnippet, window, cx| {
                if !this.has_open_dropdown(cx) && !this.has_blocking_modal_overlay() {
                    this.start_edit_ws_snippet_in_prompt(None, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ApproveWorkspaceEdit, window, cx| {
                if !this.has_open_dropdown(cx) && !this.has_blocking_modal_overlay() {
                    if this.layout.zen_mode && this.workspace.zen_redline.is_some() {
                        this.resolve_zen_redline_active(true, window, cx);
                    } else {
                        this.resolve_pending_ws_approval(true, Some(window), cx);
                    }
                }
            }))
            .on_action(cx.listener(|this, _: &ApproveAllWorkspaceEdits, window, cx| {
                if !this.has_open_dropdown(cx) && !this.has_blocking_modal_overlay() {
                    if this.layout.zen_mode && this.workspace.zen_redline.is_some() {
                        this.accept_all_zen_redline(window, cx);
                    } else {
                        this.approve_all_pending_ws_approvals(Some(window), cx);
                    }
                }
            }))
            .on_action(cx.listener(|this, _: &RejectWorkspaceEdit, window, cx| {
                if !this.has_open_dropdown(cx) && !this.has_blocking_modal_overlay() {
                    if this.layout.zen_mode && this.workspace.zen_redline.is_some() {
                        this.resolve_zen_redline_active(false, window, cx);
                    } else {
                        this.resolve_pending_ws_approval(false, Some(window), cx);
                    }
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleMarkdownMode, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.toggle_markdown(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleBriefMode, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.toggle_brief(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleImagesMode, _, cx| {
                if !this.has_open_dropdown(cx) {
                    this.toggle_images(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleThinking, _, cx| {
                if !this.has_open_dropdown(cx) {
                    this.toggle_thinking(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleDiffusion, _, cx| {
                if !this.has_open_dropdown(cx) {
                    this.toggle_diffusion(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleOnline, _, cx| {
                if !this.has_open_dropdown(cx) {
                    this.toggle_online(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleComfyModal, window, cx| {
                if this.has_open_dropdown(cx) {
                    return;
                }
                if this.comfy.modal_open && this.llm.providers_modal_tab == ProvidersModalTab::ComfyUi {
                    this.save_comfy_settings(true, cx);
                } else if !this.has_blocking_modal_overlay() {
                    this.open_providers_modal(ProvidersModalTab::ComfyUi, Some(window), cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleConfigBarMode, window, cx| {
                if !this.has_open_dropdown(cx)
                    && !this.has_blocking_modal_overlay()
                    && !this.layout.zen_mode
                {
                    this.toggle_config_bar_mode(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleNegativePromptPopover, window, cx| {
                if this.has_open_dropdown(cx) {
                    return;
                }
                if this.comfy.negative_popover_open.is_some() {
                    this.close_overlays(window, cx);
                } else if !this.has_blocking_modal_overlay() && !this.layout.zen_mode {
                    let scope = if matches!(
                        this.layout.model_bar_mode,
                        ModelBarMode::Comfy | ModelBarMode::ComfyEdit | ModelBarMode::ComfyPose
                    ) {
                        NegativePromptScope::Workflow
                    } else {
                        NegativePromptScope::Session
                    };
                    this.open_negative_prompt_popover(scope, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &RenderLatestPrompt, window, cx| {
                if !this.has_open_dropdown(cx) && !this.has_blocking_modal_overlay() {
                    this.render_latest_prompt_card("", None, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SendDirectComfy, window, cx| {
                if !this.has_open_dropdown(cx) && !this.has_blocking_modal_overlay() {
                    this.send_direct_comfy_from_prompt(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &OpenFindBar, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.open_find_bar(Some(window), cx);
                }
            }))
            .on_action(cx.listener(|this, _: &OpenGlobalSearch, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.open_global_search(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &OpenHistorySearch, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.open_history_search(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &HistoryPrev, window, cx| {
                if !this.has_open_dropdown(cx) {
                    if this.layout.kobo_mode {
                        this.kobo_step_prompt_history(true, window, cx);
                    } else {
                        this.step_history(true, window, cx);
                    }
                }
            }))
            .on_action(cx.listener(|this, _: &HistoryNext, window, cx| {
                if !this.has_open_dropdown(cx) {
                    if this.layout.kobo_mode {
                        this.kobo_step_prompt_history(false, window, cx);
                    } else {
                        this.step_history(false, window, cx);
                    }
                }
            }))
            .on_action(cx.listener(|this, _: &OpenPredictive, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.open_floating_completions(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &OpenLexicon, window, cx| {
                if this.has_open_dropdown(cx) {
                    return;
                }
                if this.lexicon.open {
                    this.lexicon.help_open = false;
                    this.lexicon.open = false;
                    this.overlays.kbd_focus = None;
                    this.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                    cx.notify();
                } else if !this.has_blocking_modal_overlay() {
                    this.overlays.kbd_focus = None;
                    this.open_lexicon_at_cursor(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &OpenActiveBreadcrumb, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.open_active_breadcrumb_picker(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ReturnPreviousDoc, window, cx| {
                if !this.has_open_dropdown(cx) && !this.has_blocking_modal_overlay() {
                    this.return_to_previous_doc(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &FocusNextRegion, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.kbd_focus_step_region(true, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &FocusPrevRegion, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.kbd_focus_step_region(false, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &AcceptSuggestion, window, cx| {
                if this.prompt.vim_enabled
                    && this.prompt.vim.mode == VimMode::Command
                    && this.step_vim_ex_completion(true, window, cx)
                {
                    return;
                }
                if this.kbd_focus_should_capture_tab(window, cx)
                    && this.kbd_focus_step_control(true, window, cx)
                {
                    return;
                }
                if this.route_popover_tab(window, cx) {
                    return;
                }
                if this.has_open_dropdown(cx) {
                    return;
                }
                if this.handle_armed_action_tab(window, cx) {
                    return;
                }
                if let Some(te) = this.doc.active_table_editor.as_ref()
                    && !this.ai_drawer.open
                {
                    let keep_edit = te.editing_cell;
                    this.table_editor_move(0, 1, true, keep_edit, window, cx);
                } else if !this.accept_active_suggestion(window, cx) {
                    cx.propagate();
                }
            }))
            .on_action(cx.listener(|this, _: &HelpPrevTab, window, cx| {
                if this.prompt.vim_enabled
                    && this.prompt.vim.mode == VimMode::Command
                    && this.step_vim_ex_completion(false, window, cx)
                {
                    return;
                }
                if this.has_open_dropdown(cx) {
                    return;
                }
                if this.kbd_focus_should_capture_tab(window, cx)
                    && this.kbd_focus_step_control(false, window, cx)
                {
                    return;
                }
                if !this.route_popover_shift_tab(window, cx)
                    && !this.handle_armed_action_shift_tab(window, cx)
                {
                    cx.propagate();
                }
            }))
            .on_action(cx.listener(|this, _: &CloseOverlay, window, cx| {
                this.close_overlays(window, cx);
            }))
            .on_action(cx.listener(|this, _: &PopupNavDown, window, cx| {
                this.route_popover_nav(true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &PopupNavUp, window, cx| {
                if !this.route_popover_nav(false, window, cx)
                    && !this.has_open_dropdown(cx)
                    && !this.has_blocking_modal_overlay()
                {
                    this.open_command_palette(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &DeleteWordBackward, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.delete_word_backward_in_prompt(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &DeleteLineStart, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.delete_line_start_in_prompt(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &NewSession, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.create_new_session(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &DuplicateSession, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.duplicate_active_session(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &DeleteSession, _, cx| {
                if !this.has_open_dropdown(cx) {
                    this.request_delete_active_session(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &RenameSession, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.start_rename_session(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &MoveSessionUp, _, cx| {
                if !this.has_open_dropdown(cx) {
                    this.move_active_session(-1, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &MoveSessionDown, _, cx| {
                if !this.has_open_dropdown(cx) {
                    this.move_active_session(1, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PrevSession, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.cycle_session(-1, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &NextSession, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.cycle_session(1, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PreloadModel, _, cx| {
                if !this.has_open_dropdown(cx) {
                    this.preload_model(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &RefreshModels, _, cx| {
                if !this.has_open_dropdown(cx) {
                    this.refresh_models(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ZoomIn, window, cx| {
                if this.has_open_dropdown(cx) {
                    return;
                }
                if this.overlays.image_lightbox.is_some() {
                    this.lightbox_zoom_at(1.25, None, cx);
                } else if this.layout.kobo_mode && !this.has_blocking_modal_overlay() {
                    this.kobo_zoom_at(1.25, None, cx);
                } else {
                    this.adjust_font_size(Some(1.0), window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ZoomOut, window, cx| {
                if this.has_open_dropdown(cx) {
                    return;
                }
                if this.overlays.image_lightbox.is_some() {
                    this.lightbox_zoom_at(1.0 / 1.25, None, cx);
                } else if this.layout.kobo_mode && !this.has_blocking_modal_overlay() {
                    this.kobo_zoom_at(1.0 / 1.25, None, cx);
                } else {
                    this.adjust_font_size(Some(-1.0), window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ZoomReset, window, cx| {
                if this.has_open_dropdown(cx) {
                    return;
                }
                if this.overlays.image_lightbox.is_some() {
                    this.lightbox_reset_fit(cx);
                } else if this.layout.kobo_mode && !this.has_blocking_modal_overlay() {
                    this.kobo_reset_fit(cx);
                } else {
                    this.adjust_font_size(None, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ShowShortcuts, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.show_shortcuts_doc(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &CycleHelp, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.cycle_help_modal(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleZenMode, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.toggle_zen_mode(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleKoboMode, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.toggle_kobo_mode(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &OpenZenReferencePicker, window, cx| {
                if !this.has_open_dropdown(cx)
                    && !this.has_blocking_modal_overlay()
                    && this.layout.zen_mode
                {
                    this.layout.zen_preview_open = true;
                    this.open_picker(PickerKind::ZenReferenceDoc, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleAiDrawer, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.toggle_ai_drawer(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SaveWorkspaceDoc, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.save_active_doc_shortcut(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ApplyGrammarFix0, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.apply_grammar_fix_at_cursor(0, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ApplyGrammarFix1, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.apply_grammar_fix_at_cursor(1, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ApplyGrammarFix2, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.apply_grammar_fix_at_cursor(2, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &IgnoreGrammarRuleAtCursor, _, cx| {
                if !this.has_open_dropdown(cx) {
                    this.ignore_grammar_rule_at_cursor(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &LearnWordProjectAtCursor, _, cx| {
                if !this.has_open_dropdown(cx) {
                    this.learn_word_project_at_cursor(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &IgnoreWordSessionAtCursor, _, cx| {
                if !this.has_open_dropdown(cx) {
                    this.ignore_word_session_at_cursor(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleVimMode, window, cx| {
                if !this.has_open_dropdown(cx) {
                    this.toggle_vim_mode(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleSpellcheck, _, cx| {
                if !this.has_open_dropdown(cx) {
                    this.toggle_spellcheck(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleGrammar, _, cx| {
                if !this.has_open_dropdown(cx) {
                    this.toggle_grammar(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &CycleGrammarMode, _, cx| {
                if !this.has_open_dropdown(cx) {
                    this.cycle_grammar_mode(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &NextWritingIssue, window, cx| {
                if !this.has_open_dropdown(cx) && !this.has_blocking_modal_overlay() {
                    if this.layout.zen_mode && this.workspace.zen_redline.is_some() {
                        this.step_zen_redline(true, cx);
                    } else {
                        this.jump_to_writing_issue(true, window, cx);
                    }
                }
            }))
            .on_action(cx.listener(|this, _: &PrevWritingIssue, window, cx| {
                if !this.has_open_dropdown(cx) && !this.has_blocking_modal_overlay() {
                    if this.layout.zen_mode && this.workspace.zen_redline.is_some() {
                        this.step_zen_redline(false, cx);
                    } else {
                        this.jump_to_writing_issue(false, window, cx);
                    }
                }
            }))
            .on_action(|_: &Quit, _, cx: &mut App| {
                cx.quit();
            })
            .child(if self.layout.zen_mode {
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.render_zen_view(cx))
                    .into_any_element()
            } else if self.layout.kobo_mode {
                let timeline_max = self.layout.timeline_open
                    && self.layout.maximized_pane == Some(MaximizedPane::Timeline);
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(self.render_top_bar(cx))
                    .when(!timeline_max, |el| {
                        el.child(
                            div()
                                .flex_1()
                                .min_h_0()
                                .w_full()
                                .flex()
                                .flex_row()
                                .when(self.layout.sidebar_open, |row| {
                                    row.child(
                                        div()
                                            .w(px(sidebar_w))
                                            .h_full()
                                            .flex_shrink_0()
                                            .child(self.render_sidebar(cx)),
                                    )
                                    .child(
                                        div()
                                            .id("kobo-sidebar-resize-bar")
                                            .test_support()
                                            .h_full()
                                            .w(px(6.))
                                            .flex_shrink_0()
                                            .bg(bg)
                                            .border_r_1()
                                            .border_color(border)
                                            .cursor_col_resize()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                                                    if ev.click_count >= 2 {
                                                        this.layout.sidebar_width = 220.0;
                                                        this.layout.active_resize = None;
                                                        this.persist_session_layout();
                                                        cx.notify();
                                                        return;
                                                    }
                                                    this.layout.active_resize = Some((
                                                        ResizeKind::Sidebar,
                                                        ev.position,
                                                        this.layout.sidebar_width,
                                                    ));
                                                    cx.stop_propagation();
                                                    cx.notify();
                                                }),
                                            )
                                            .child(
                                                div()
                                                    .w(px(2.))
                                                    .h(px(28.))
                                                    .rounded_full()
                                                    .bg(muted_fg.opacity(0.35)),
                                            ),
                                    )
                                })
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .min_h_0()
                                        .h_full()
                                        .flex()
                                        .flex_col()
                                        .child(self.render_kobo_view(cx)),
                                ),
                        )
                    })
                    .when(self.layout.timeline_open, |el| {
                        el.child(self.render_timeline_strip(cx))
                    })
                    .into_any_element()
            } else {
                let timeline_max = self.layout.timeline_open
                    && self.layout.maximized_pane == Some(MaximizedPane::Timeline);
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(self.render_top_bar(cx))
                    .when(!timeline_max, |el| {
                        el.child(div().flex_1().min_h_0().w_full().child(main_split))
                    })
                    .when(self.layout.timeline_open, |el| {
                        el.child(self.render_timeline_strip(cx))
                    })
                    .into_any_element()
            })
            .when(self.prompt.command_palette_open, |el| {
                el.child(self.render_command_palette_modal(cx))
            })
            .when(
                self.prompt
                    .armed_action
                    .as_ref()
                    .is_some_and(|a| a.dropdown_open),
                |el| el.child(self.render_armed_action_dropdown_popover(cx)),
            )
            .when(self.ai_drawer.open && !self.layout.zen_mode, |el| {
                el.child(self.render_ai_drawer(cx))
            })
            .when(self.lexicon.open, |el| {
                el.child(self.render_lexicon_popover(cx))
            })
            .when(self.workspace.panel_open, |el| {
                el.child(self.render_workspace_modal(cx))
            })
            .when(self.comfy.modal_open, |el| {
                el.child(self.render_comfy_modal(cx))
            })
            .when(self.overlays.global_online_confirm_open, |el| {
                el.child(self.render_global_online_confirm_modal(cx))
            })
            .when(self.overlays.skills_modal_open, |el| {
                el.child(self.render_skills_modal(cx))
            })
            .when(self.overlays.font_modal_open, |el| {
                el.child(self.render_font_modal(cx))
            })
            .when_some(self.overlays.help_modal, |el, kind| {
                el.child(self.render_help_modal(kind, cx))
            })
            .when(self.overlays.about_modal_open, |el| {
                el.child(self.render_about_modal(cx))
            })
            .when_some(self.overlays.pending_delete_turn.as_ref(), |el, (_, num, preview)| {
                el.child(self.render_delete_turn_modal(*num, preview, cx))
            })
            .when_some(self.overlays.pending_fork_turn.as_ref(), |el, (_, num, preview, _)| {
                el.child(self.render_fork_turn_modal(*num, preview, cx))
            })
            .when_some(self.overlays.pending_delete_session.as_ref(), |el, (_, name, count)| {
                el.child(self.render_delete_session_modal(name, *count, cx))
            })
            .when_some(self.overlays.pending_delete_provider.as_ref(), |el, (tab, _, name)| {
                el.child(self.render_delete_provider_modal(*tab, name, cx))
            })
            .when_some(self.overlays.pending_clear_history.as_ref(), |el, (name, count)| {
                el.child(self.render_clear_history_modal(name, *count, cx))
            })
            .when_some(self.overlays.image_lightbox.as_ref(), |el, _| {
                el.child(self.render_image_lightbox(cx))
            })
            .when_some(self.overlays.image_context_menu.as_ref(), |el, _| {
                el.child(self.render_image_context_menu(cx))
            })
            .when_some(self.overlays.word_web_context_menu.as_ref(), |el, _| {
                el.child(self.render_word_web_context_menu(cx))
            })
            .when_some(self.overlays.spark_context_menu.as_ref(), |el, _| {
                el.child(self.render_spark_context_menu(cx))
            })
            .when_some(self.overlays.timeline_context_menu.as_ref(), |el, _| {
                el.child(self.render_timeline_context_menu(cx))
            })
            .when_some(self.overlays.kobo_milestone_context_menu.as_ref(), |el, _| {
                el.child(self.render_kobo_milestone_context_menu(cx))
            })
            .when_some(self.overlays.workspace_context_menu.as_ref(), |el, _| {
                el.child(self.render_workspace_context_menu(cx))
            })
            .when(self.comfy.negative_popover_open.is_some(), |el| {
                el.child(self.render_negative_prompt_popover(cx))
            })
            .when(self.kobo.sliders_popover_open, |el| {
                el.child(self.render_kobo_sliders_popover(cx))
            })
            .when(self.kobo.export_popover_open, |el| {
                el.child(self.render_kobo_export_popover(cx))
            })
            .when(self.kobo.vision_reader_open, |el| {
                el.child(self.render_kobo_vision_reader_modal(cx))
            })
            .when_some(self.overlays.active_picker, |el, kind| {
                let vp = window.viewport_size();
                el.child(self.render_active_picker_overlay(
                    kind,
                    (f32::from(vp.width), f32::from(vp.height)),
                    cx,
                ))
            })
            .when(self.deck.matrix_menu_open, |el| {
                el.child(self.render_deck_matrix_multiselect_overlay(cx))
            })
            .when(
                gpui_kit::base::GlobalState::is_in_deferred_context(cx)
                    || (self.overlays.swallow_pointer_until_up && !self.has_open_dropdown(cx)),
                |el| {
                    // Full-window occluding backdrop seated strictly below `gpui_kit::Select`'s
                    // POPUP_PRIORITY (100) menu and strictly above the entire app, so clicks,
                    // hovers, tooltips, right-clicks, scroll wheels, and trailing `MouseUp`
                    // releases after ANY dropdown/picker/Select/menu closes on `MouseDown`
                    // NEVER interact with the Document, Results bar, Markdown links, or panes
                    // behind it.
                    let is_select_open = gpui_kit::base::GlobalState::is_in_deferred_context(cx);
                    let shield_id = if is_select_open {
                        "jinrai-select-backdrop"
                    } else {
                        "jinrai-pointer-release-shield"
                    };
                    el.child(
                        deferred(
                            div()
                                .id(shield_id)
                                .test_support()
                                .absolute()
                                .inset_0()
                                .occlude()
                                .cursor_default()
                                .capture_any_mouse_down(cx.listener(|this, _, _, cx| {
                                    // Arm in capture phase BEFORE `gpui_kit::Select`'s priority-100
                                    // `on_mouse_down_out` closes the menu and calls `stop_propagation()`,
                                    // ensuring the trailing `MouseUp` is always swallowed cleanly.
                                    this.arm_pointer_release_shield(cx);
                                }))
                                .on_scroll(|_, _, cx| cx.stop_propagation())
                                .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                                    if this.overlays.swallow_pointer_until_up
                                        && ev.pressed_button.is_none()
                                    {
                                        this.disarm_pointer_release_shield(cx);
                                    }
                                    cx.stop_propagation();
                                }))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.arm_pointer_release_shield(cx);
                                        cx.stop_propagation();
                                    }),
                                )
                                .on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(|this, _, _, cx| {
                                        this.arm_pointer_release_shield(cx);
                                        cx.stop_propagation();
                                    }),
                                )
                                .on_mouse_down(
                                    MouseButton::Middle,
                                    cx.listener(|this, _, _, cx| {
                                        this.arm_pointer_release_shield(cx);
                                        cx.stop_propagation();
                                    }),
                                )
                                .on_mouse_up(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.disarm_pointer_release_shield(cx);
                                        cx.stop_propagation();
                                    }),
                                )
                                .on_mouse_up(
                                    MouseButton::Right,
                                    cx.listener(|this, _, _, cx| {
                                        this.disarm_pointer_release_shield(cx);
                                        cx.stop_propagation();
                                    }),
                                )
                                .on_mouse_up(
                                    MouseButton::Middle,
                                    cx.listener(|this, _, _, cx| {
                                        this.disarm_pointer_release_shield(cx);
                                        cx.stop_propagation();
                                    }),
                                )
                                .on_mouse_up_out(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.disarm_pointer_release_shield(cx);
                                    }),
                                )
                                .on_mouse_up_out(
                                    MouseButton::Right,
                                    cx.listener(|this, _, _, cx| {
                                        this.disarm_pointer_release_shield(cx);
                                    }),
                                )
                                .on_mouse_up_out(
                                    MouseButton::Middle,
                                    cx.listener(|this, _, _, cx| {
                                        this.disarm_pointer_release_shield(cx);
                                    }),
                                ),
                        )
                        .with_priority(gpui_kit::base::POPUP_PRIORITY - 1),
                    )
                },
            )
            .when_some(self.prompt.grammar_hover.clone(), |el, hover| {
                el.child(self.render_grammar_hover_popover(hover, cx))
            })
            .when_some(self.overlays.modal_drag, |el, drag| {
                el.child(
                    div()
                        .id("modal-drag-capture-overlay")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .map(|d| match drag.mode {
                            ModalDragMode::Move => d.cursor_grabbing(),
                            ModalDragMode::ResizeLeft | ModalDragMode::ResizeRight => {
                                d.cursor_col_resize()
                            }
                            ModalDragMode::ResizeTop | ModalDragMode::ResizeBottom => {
                                d.cursor_row_resize()
                            }
                            ModalDragMode::ResizeTopLeft | ModalDragMode::ResizeBottomRight => {
                                d.cursor_nwse_resize()
                            }
                            ModalDragMode::ResizeTopRight | ModalDragMode::ResizeBottomLeft => {
                                d.cursor_nesw_resize()
                            }
                        })
                        .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                            this.handle_modal_drag_move(ev, cx);
                            cx.stop_propagation();
                        }))
                        .on_mouse_up(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.finish_modal_drag(cx);
                                cx.stop_propagation();
                            }),
                        )
                        .on_mouse_up_out(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.finish_modal_drag(cx);
                                cx.stop_propagation();
                            }),
                        ),
                )
            })
            .when_some(self.lexicon.resize_drag, |el, (edge, _, _, _)| {
                el.child(
                    div()
                        .id("lexicon-resize-capture-overlay")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .map(|d| match edge {
                            LexiconResizeEdge::Right => d.cursor_col_resize(),
                            LexiconResizeEdge::Top | LexiconResizeEdge::Bottom => {
                                d.cursor_row_resize()
                            }
                            LexiconResizeEdge::TopRight => d.cursor_nesw_resize(),
                            LexiconResizeEdge::BottomRight => d.cursor_nwse_resize(),
                        })
                        .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                            this.handle_lexicon_resize_move(ev, cx);
                            cx.stop_propagation();
                        }))
                        .on_mouse_up(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.finish_lexicon_resize(cx);
                                cx.stop_propagation();
                            }),
                        )
                        .on_mouse_up_out(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.finish_lexicon_resize(cx);
                                cx.stop_propagation();
                            }),
                        ),
                )
            })
            .when(self.layout.kobo_mode && self.kobo.has_active_drag(), |el| {
                // Full-window pointer capture overlay during ANY Kōbō drag (Outpaint, Crop,
                // Cutout, Sliders, Split-Wipe, Pane Resize, Pan) so dragging fast past the canvas
                // stage into the Top Bar, Tool Rail, Options Ribbon, or Inspector Dock NEVER drops
                // MouseMove/MouseUp events into deadspace and keeps the OS drag cursor locked!
                let outpaint_h = self.kobo.outpaint_drag.map(|d| d.handle);
                let crop_h = self.kobo.crop_drag.map(|d| d.handle);
                let transform_h = self.kobo.transform_drag.as_ref().map(|d| (d.handle, d.start_ctrl));
                let resize_k = self.kobo.active_resize.map(|(k, _, _)| k);
                let slider_on = self.kobo.active_slider_drag.is_some();
                let split_on = self.kobo.split_wipe_dragging;
                let pan_on = self.kobo.drag.is_some();
                el.child(
                    div()
                        .id("kobo-drag-capture-overlay")
                        .test_support()
                        .absolute()
                        .inset_0()
                        .occlude()
                        .map(|d| {
                            if let Some(h) = outpaint_h {
                                match h {
                                    OutpaintDragHandle::E | OutpaintDragHandle::W => {
                                        d.cursor_col_resize()
                                    }
                                    OutpaintDragHandle::N | OutpaintDragHandle::S => {
                                        d.cursor_row_resize()
                                    }
                                    OutpaintDragHandle::NW | OutpaintDragHandle::SE => {
                                        d.cursor_nwse_resize()
                                    }
                                    OutpaintDragHandle::NE | OutpaintDragHandle::SW => {
                                        d.cursor_nesw_resize()
                                    }
                                }
                            } else if let Some(h) = crop_h {
                                match h {
                                    CropDragHandle::E | CropDragHandle::W => d.cursor_col_resize(),
                                    CropDragHandle::N | CropDragHandle::S => d.cursor_row_resize(),
                                    CropDragHandle::NW | CropDragHandle::SE => {
                                        d.cursor_nwse_resize()
                                    }
                                    CropDragHandle::NE | CropDragHandle::SW => {
                                        d.cursor_nesw_resize()
                                    }
                                    CropDragHandle::Move => d.cursor_grabbing(),
                                    CropDragHandle::NewMarquee => d.cursor_crosshair(),
                                }
                            } else if let Some((th, is_ctrl)) = transform_h {
                                match th {
                                    TransformDragHandle::Orbit3d
                                    | TransformDragHandle::Roll
                                    | TransformDragHandle::Shift => d.cursor_grabbing(),
                                    TransformDragHandle::Corner(_) if is_ctrl => {
                                        d.cursor_crosshair()
                                    }
                                    TransformDragHandle::Corner(0 | 2) => d.cursor_nwse_resize(),
                                    TransformDragHandle::Corner(_) => d.cursor_nesw_resize(),
                                    TransformDragHandle::Edge(0 | 2) => d.cursor_row_resize(),
                                    TransformDragHandle::Edge(_) => d.cursor_col_resize(),
                                }
                            } else if let Some(k) = resize_k {
                                match k {
                                    KoboResizeKind::ToolRail | KoboResizeKind::Inspector => {
                                        d.cursor_col_resize()
                                    }
                                    KoboResizeKind::Prompt
                                    | KoboResizeKind::MilestonePrompt
                                    | KoboResizeKind::Gallery => d.cursor_row_resize(),
                                }
                            } else if slider_on || split_on {
                                d.cursor_col_resize()
                            } else if pan_on {
                                d.cursor_grabbing()
                            } else {
                                d.cursor_crosshair()
                            }
                        })
                        .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                            if ev.pressed_button.is_none() {
                                this.kobo_slider_drag_end();
                                this.kobo.split_wipe_dragging = false;
                                this.kobo_outpaint_pointer_up(cx);
                                this.kobo_cutout_pointer_up(cx);
                                this.kobo_crop_pointer_up(cx);
                                this.kobo_transform_pointer_up(cx);
                                this.kobo_end_drag(cx);
                                cx.stop_propagation();
                                return;
                            }
                            if this.kobo.active_resize.is_some() {
                                this.kobo_resize_pointer_move(ev.position, cx);
                            } else if this.kobo.active_slider_drag.is_some() {
                                this.kobo_slider_drag_move(ev.position, cx);
                            } else if this.kobo.split_wipe_dragging {
                                this.kobo_split_wipe_update_from_pos(ev.position, cx);
                            } else if this.kobo.outpaint_drag.is_some() {
                                this.kobo_outpaint_pointer_move(ev.position, ev.modifiers, cx);
                            } else if this.kobo.cutout_drag.is_some() {
                                this.kobo_cutout_pointer_move(ev.position, cx);
                            } else if this.kobo.crop_drag.is_some() {
                                this.kobo_crop_pointer_move(ev.position, ev.modifiers, cx);
                            } else if this.kobo.transform_drag.is_some() {
                                this.kobo_transform_pointer_move(ev.position, ev.modifiers, cx);
                            } else if this.kobo.drag.is_some() {
                                this.kobo_drag_move(ev, cx);
                            }
                            cx.stop_propagation();
                        }))
                        .on_mouse_up(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.kobo_slider_drag_end();
                                this.kobo.split_wipe_dragging = false;
                                this.kobo_outpaint_pointer_up(cx);
                                this.kobo_cutout_pointer_up(cx);
                                this.kobo_crop_pointer_up(cx);
                                this.kobo_transform_pointer_up(cx);
                                this.kobo_end_drag(cx);
                                cx.stop_propagation();
                            }),
                        )
                        .on_mouse_up_out(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.kobo_slider_drag_end();
                                this.kobo.split_wipe_dragging = false;
                                this.kobo_outpaint_pointer_up(cx);
                                this.kobo_cutout_pointer_up(cx);
                                this.kobo_crop_pointer_up(cx);
                                this.kobo_transform_pointer_up(cx);
                                this.kobo_end_drag(cx);
                                cx.stop_propagation();
                            }),
                        )
                        .on_mouse_up(
                            MouseButton::Middle,
                            cx.listener(|this, _, _, cx| {
                                this.kobo_end_drag(cx);
                                cx.stop_propagation();
                            }),
                        )
                        .on_mouse_up_out(
                            MouseButton::Middle,
                            cx.listener(|this, _, _, cx| {
                                this.kobo_end_drag(cx);
                                cx.stop_propagation();
                            }),
                        ),
                )
            })
            .when_some(self.layout.active_resize, |el, (kind, _, _)| {
                el.child(
                    div()
                        .id("resize-capture-overlay")
                        .absolute()
                        .inset_0()
                        .map(|d| match kind {
                            ResizeKind::Prompt | ResizeKind::Timeline => d.cursor_row_resize(),
                            ResizeKind::Sidebar
                            | ResizeKind::Doc
                            | ResizeKind::ZenCompanion
                            | ResizeKind::ZenReference => {
                                d.cursor_col_resize()
                            }
                        }),
                )
            })
    }
}

fn maybe_run_lexicon_cli(rt: &tokio::runtime::Runtime) -> Option<i32> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some("lexicon") {
        return None;
    }
    let db_path = match default_lexicon_db_path() {
        Ok(p) => p,
        Err(err) => {
            eprintln!("Error: {err}");
            return Some(1);
        }
    };
    let sub = args.get(1).map(String::as_str).unwrap_or("help");
    match sub {
        "install" => {
            let full = args.iter().any(|a| a == "--full" || a == "full");
            let insecure_flag = args
                .iter()
                .any(|a| a == "--insecure" || a == "--ignore-cert" || a == "-k");
            let pack = if full {
                LexiconPack::Full
            } else {
                LexiconPack::Core
            };
            let opts = LexiconInstallOptions::from_env(insecure_flag);
            println!(
                "Installing Jinrai {} lexicon pack into {}…",
                pack.as_str(),
                db_path.display()
            );
            if let Some(ref ca) = opts.ca_bundle_path {
                eprintln!("Using custom CA bundle: {}", ca.display());
            }
            if opts.insecure_tls {
                eprintln!(
                    "Warning: TLS certificate verification disabled (--insecure / JINRAI_INSECURE_TLS=1)."
                );
            }
            let cancel = AtomicBool::new(false);
            let res = rt.block_on(install_lexicon_with_options(&db_path, pack, &opts, &cancel, |p| {
                if let Some(f) = p.fraction {
                    eprint!("\r  [{}] {} ({:3.0}%)   ", p.stage, p.detail, f * 100.0);
                } else {
                    eprint!("\r  [{}] {}   ", p.stage, p.detail);
                }
            }));
            eprintln!();
            match res {
                Ok(st) => {
                    println!(
                        "Installed {} pack: {} senses, {} thesaurus roots -> {}",
                        st.pack.as_deref().unwrap_or(pack.as_str()),
                        st.sense_count,
                        st.moby_count,
                        st.db_path.display()
                    );
                    Some(0)
                }
                Err(err) => {
                    let msg = format!("{err:#}");
                    eprintln!("Lexicon install failed: {msg}");
                    if !opts.insecure_tls && is_tls_cert_error(&msg) {
                        let full_flag = if full { " --full" } else { "" };
                        eprintln!(
                            "Hint: TLS certificate verification failed. Set JINRAI_CA_BUNDLE=/path/to/ca.pem (or SSL_CERT_FILE), or retry ignoring certs:\n  jinrai lexicon install{full_flag} --insecure\n  (or JINRAI_INSECURE_TLS=1 jinrai lexicon install{full_flag})"
                        );
                    }
                    Some(1)
                }
            }
        }
        "status" => {
            let st = LexiconStore::status_at(&db_path);
            if st.installed {
                println!(
                    "Installed: {} pack ({} senses, {} thesaurus roots)\nPath: {}",
                    st.pack.as_deref().unwrap_or("unknown"),
                    st.sense_count,
                    st.moby_count,
                    st.db_path.display()
                );
            } else {
                println!(
                    "Not installed (expected at {}).\nRun `jinrai lexicon install` (Core ~22 MB) or `jinrai lexicon install --full` (+ Wiktionary ~75 MB).",
                    st.db_path.display()
                );
            }
            Some(0)
        }
        "lookup" => {
            let Some(word) = args.get(2) else {
                eprintln!("Usage: jinrai lexicon lookup <word> [--register prose|ideation|literary|technical]");
                return Some(1);
            };
            let register = args
                .windows(2)
                .find(|w| w[0] == "--register")
                .map(|w| match w[1].to_lowercase().as_str() {
                    "ideation" => LexiconRegister::Ideation,
                    "literary" => LexiconRegister::Literary,
                    "technical" => LexiconRegister::Technical,
                    _ => LexiconRegister::Prose,
                })
                .unwrap_or(LexiconRegister::Prose);
            match LexiconStore::open_readonly(&db_path) {
                Ok(store) => {
                    let entry = store.lookup(word, register, None);
                    println!(
                        "{}{} [{}]",
                        entry.word,
                        entry.ipa.as_deref().map(|i| format!("  {i}")).unwrap_or_default(),
                        register.label()
                    );
                    if let Some(ref etym) = entry.etymology {
                        println!("Etymology: {etym}");
                    }
                    for (i, s) in entry.senses.iter().take(4).enumerate() {
                        println!("  {}. ({}) {}", i + 1, s.pos, s.gloss);
                    }
                    let syns: Vec<String> = entry
                        .selectable_synonyms(20)
                        .into_iter()
                        .map(|s| s.word)
                        .collect();
                    if !syns.is_empty() {
                        println!("Synonyms: {}", syns.join(", "));
                    }
                    if !entry.antonyms.is_empty() {
                        println!("Antonyms: {}", entry.antonyms.join(", "));
                    }
                    Some(0)
                }
                Err(err) => {
                    eprintln!("{err}");
                    Some(1)
                }
            }
        }
        _ => {
            println!("Usage:\n  jinrai lexicon install [--full] [--insecure]\n  jinrai lexicon status\n  jinrai lexicon lookup <word> [--register prose|ideation|literary|technical]\n\nEnvironment:\n  JINRAI_CA_BUNDLE=/path/to/ca.pem  Trust an additional PEM root CA bundle (also honors SSL_CERT_FILE)\n  JINRAI_INSECURE_TLS=1             Bypass TLS certificate verification for lexicon downloads");
            Some(0)
        }
    }
}

pub(crate) const POSE_ICON_PATH: &str = "jinrai-icons/person-reclining.svg";
const POSE_ICON_SVG: &[u8] = include_bytes!("../assets/icons/person-reclining.svg");

/// Returns Jinr.ai's custom Lucide-spec 24×24 `person-reclining` icon for Pose controls.
pub(crate) fn pose_icon() -> Icon {
    Icon::empty().path(POSE_ICON_PATH)
}

/// Asset source combining Jinr.ai's custom SVG icons with `gpui_kit`'s bundled `AllAssets`.
pub(crate) struct JinraiAssets;

impl gpui_kit::gpui::AssetSource for JinraiAssets {
    fn load(&self, path: &str) -> gpui_kit::gpui::Result<Option<std::borrow::Cow<'static, [u8]>>> {
        if path == POSE_ICON_PATH {
            return Ok(Some(std::borrow::Cow::Borrowed(POSE_ICON_SVG)));
        }
        AllAssets.load(path)
    }

    fn list(&self, path: &str) -> gpui_kit::gpui::Result<Vec<SharedString>> {
        let mut items = AllAssets.list(path)?;
        if path.is_empty() || path == "jinrai-icons" {
            items.push(SharedString::from(POSE_ICON_PATH));
        }
        Ok(items)
    }
}

fn main() {
    if std::env::args()
        .nth(1)
        .is_some_and(|a| a == "--version" || a == "-V")
    {
        println!("{}", env!("JINRAI_BUILD_VERSION"));
        return;
    }

    // Cap background CPU ML thread pools (Candle + Rayon) BEFORE any pool initializes so
    // background semantic indexing NEVER saturates all cores or starves the GPUI UI thread
    // / desktop compositor on multi-core laptops (leaves >= 2/3 of cores free for the UI & OS).
    let avail_cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    let bg_cpu_budget = (avail_cores / 3).clamp(2, 4).to_string();
    // SAFETY: called once at the very start of `main()` before any worker threads are spawned.
    unsafe {
        if std::env::var_os("CANDLE_NUM_THREADS").is_none() {
            std::env::set_var("CANDLE_NUM_THREADS", &bg_cpu_budget);
        }
        if std::env::var_os("RAYON_NUM_THREADS").is_none() {
            std::env::set_var("RAYON_NUM_THREADS", &bg_cpu_budget);
        }
        if std::env::var_os("CANDLE_BARRIER_POOL_SPIN_LIMIT").is_none() {
            // Park worker threads promptly instead of busy-spinning 25,000 iterations on barriers.
            std::env::set_var("CANDLE_BARRIER_POOL_SPIN_LIMIT", "200");
        }
    }

    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("failed to start Tokio runtime"),
    );
    if let Some(code) = maybe_run_lexicon_cli(&rt) {
        std::process::exit(code);
    }

    let (config, config_path) = JinraiConfig::load_or_create_default()
        .map(|(c, p)| (c, Some(p)))
        .unwrap_or_else(|_| (JinraiConfig::default(), None));

    let rt_for_run = rt.clone();
    gpui_kit::application()
        .with_assets(JinraiAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            let want_dark = if config.ui.follow_omarchy_theme {
                load_omarchy_palette()
                    .map(|p| p.is_dark)
                    .unwrap_or_else(|| !config.ui.theme_mode.eq_ignore_ascii_case("light"))
            } else {
                !config.ui.theme_mode.eq_ignore_ascii_case("light")
            };
            apply_jinrai_theme_with_fonts(
                want_dark,
                config.ui.follow_omarchy_theme,
                config.ui.font_size,
                config.ui.prompt_font_size,
                &config.ui.ui_font,
                &config.ui.mono_font,
                None,
                cx,
            );
            bind_keys_with_overrides(&config.keybindings, cx);

            // Global Quit handler + native macOS Application menu + quit-on-last-window-close
            // so closing the window (red X), pressing Cmd+Q / Ctrl+Q, or clicking Quit in the
            // macOS menu bar / Dock ALWAYS exits Jinr.ai cleanly instead of leaving a zombie app.
            cx.on_action(|_: &Quit, cx| {
                cx.quit();
            });
            cx.set_menus(vec![
                gpui_kit::gpui::Menu::new("Jinr.ai").items(vec![
                    gpui_kit::gpui::MenuItem::os_submenu(
                        "Services",
                        gpui_kit::gpui::SystemMenuType::Services,
                    ),
                    gpui_kit::gpui::MenuItem::separator(),
                    gpui_kit::gpui::MenuItem::action("Quit Jinr.ai", Quit),
                ]),
                gpui_kit::gpui::Menu::new("Edit").items(vec![
                    gpui_kit::gpui::MenuItem::os_action(
                        "Undo",
                        InputUndo,
                        gpui_kit::gpui::OsAction::Undo,
                    ),
                    gpui_kit::gpui::MenuItem::os_action(
                        "Redo",
                        InputRedo,
                        gpui_kit::gpui::OsAction::Redo,
                    ),
                    gpui_kit::gpui::MenuItem::separator(),
                    gpui_kit::gpui::MenuItem::os_action(
                        "Cut",
                        InputCut,
                        gpui_kit::gpui::OsAction::Cut,
                    ),
                    gpui_kit::gpui::MenuItem::os_action(
                        "Copy",
                        InputCopy,
                        gpui_kit::gpui::OsAction::Copy,
                    ),
                    gpui_kit::gpui::MenuItem::os_action(
                        "Paste",
                        InputPaste,
                        gpui_kit::gpui::OsAction::Paste,
                    ),
                    gpui_kit::gpui::MenuItem::os_action(
                        "Select All",
                        InputSelectAll,
                        gpui_kit::gpui::OsAction::SelectAll,
                    ),
                ]),
            ]);
            cx.on_window_closed(|cx, _window_id| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            cx.activate(true);

            let bounds = WindowBounds::centered(None, size(px(1280.), px(820.)), cx);
            let options = WindowOptions {
                window_bounds: Some(bounds),
                ..WindowOptions::default()
            };

            let rt_win = rt_for_run.clone();
            let cfg_win = config.clone();
            let cfg_path_win = config_path.clone();
            gpui_kit::open_window(options, cx, move |window, cx| {
                let store = JinraiStore::open_default().expect("failed to open Jinrai SQLite DB");
                cx.new(|cx| JinraiApp::new(rt_win, cfg_win, cfg_path_win, store, true, window, cx))
            })
            .detach_and_log_err(cx);
        });

    // Bound Tokio shutdown so background blocking tasks (e.g. disk watcher / HTTP keepalives)
    // can never hang process exit on macOS, Linux, or Windows.
    if let Ok(runtime) = Arc::try_unwrap(rt) {
        runtime.shutdown_timeout(Duration::from_millis(250));
    }
    std::process::exit(0);
}
