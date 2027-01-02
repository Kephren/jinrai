pub mod changelog;
pub mod comfy;
pub mod comfy_lint;
pub mod command_schema;
pub mod config;
pub mod creative;
pub mod dataspace;
pub mod diagrams;
pub mod editorial;
pub mod embeddings;
pub mod error_ux;
pub mod export;
pub mod gallery;
pub mod grammar;
pub mod guide;
pub mod image_ref;
pub mod kobo_finish;
pub mod kobo_image;
pub mod kobo_timeline;
pub mod kobo_vision;
pub mod lexicon;
pub mod manuscript;
pub mod markdown_tree;
pub mod ollama;
pub mod online;
pub mod output_normalizer;
pub mod prompt_engine;
pub mod provider_adapters;
pub mod providers;
pub mod reader;
pub mod router;
pub mod skills;
pub mod spell;
pub mod storage;
pub mod stream_guard;
pub mod structured;
pub mod tables;
pub mod thumbs;
pub mod vim;
pub mod workspace;
pub mod workspace_index;

pub use changelog::{
    ChangelogItem, ChangelogRelease, ChangelogSection, extract_release_notes_markdown,
    filter_changelog, parse_changelog,
};
pub use comfy::{
    COMFY_DEFAULT_ASPECT_RATIOS, COMFY_DEFAULT_SAMPLERS, COMFY_DEFAULT_SCHEDULERS,
    COMFY_EDIT_RES_PRESETS, ComfyClient, ComfyDrawContext, ComfyMultilineError, ComfyPatchOptions,
    ComfyProgress, ComfyServerInfo, ComfyWorkflowSummary, DEFAULT_COMFY_MAX_MP,
    DEFAULT_COMFY_THUMB_PX, DEFAULT_COMFY_URL, MAX_AUTO_RENDER_IMAGES, ParsedComfyMultilineCommand,
    ParsedPromptCard, PatchedWorkflowMeta, RenderOverrides, RenderedImage, SAMPLE_COMFY_WORKFLOWS,
    WorkflowDefaults, WorkflowInfo, WorkflowRole, build_draw_system_prompt,
    build_draw_system_prompt_with_context, build_prompt_draft_system_prompt,
    build_vision_edit_rewrite_system_prompt, clear_comfy_upload_cache,
    compute_dims_from_mp_and_ar,
    default_comfy_workflows_dir, detect_natural_render_intent, ensure_pose_subject_placeholder,
    expand_tilde_path, extract_direct_render_fallback_prompt, extract_latest_prompt_card,
    extract_prompt_cards, extract_rewritten_prompt_text, extract_structured_prompt_cards, format_comfy_error_payload,
    format_edit_res_label, format_rendered_images_markdown, inspect_comfy_workflow,
    install_sample_comfy_workflows, is_pure_rerender_active_prompt, list_comfy_workflows,
    normalize_draw_prompt_reply, parse_comfy_multiline_command, parse_edit_res_token,
    parse_image_prompt_update, parse_render_overrides, patch_workflow_json,
    prompt_has_pose_subject, resolve_aspect_ratio_choice, resolve_comfy_erase_workflow,
    resolve_comfy_workflow, resolve_comfy_workflow_for_role, is_object_removal_workflow,
    sanitize_active_comfy_prompt, sanitize_draw_render_cards, sanitize_draw_render_prompt,
    should_inject_active_comfy_prompt, strip_markdown_to_plain_text, workflows_for_erase,
    workflows_for_generative_inpaint, workflows_for_masked_inpaint, workflows_for_outpaint,
    workflows_for_role,
};
pub use comfy_lint::{
    ComfyPromptProfile, RULE_COMFY_BUZZWORD_SPAM, RULE_COMFY_CONTRADICTION,
    RULE_COMFY_FILLER_WASTE, RULE_COMFY_MOSS_LENGTH, RULE_COMFY_MOSS_WEAK_ADJECTIVE,
    RULE_COMFY_NEGATIVE_LEAKAGE, RULE_COMFY_POSE_MISSING_SUBJECT, RULE_COMFY_QWEN_UNQUOTED_TEXT,
    RULE_COMFY_STRUCTURE_BLEED, RULE_COMFY_TOKEN_TYPO, RULE_COMFY_WEIGHT_SYNTAX,
    extract_comfy_lint_segments, is_comfy_lint_rule, lint_comfy_pose_subject,
    lint_comfy_prompt_card, lint_comfy_prompt_draft,
};
pub use command_schema::{
    ActiveSignatureHelp, COMMAND_SCHEMAS, CommandExample, CommandRuntimeContext, CommandSchema,
    ParamKind, ParamSpec, ValidatedLlmAction, candidates_for_command_slot, candidates_for_param,
    command_display_label, command_examples, command_schema_signature,
    extract_validated_llm_actions, find_command_schema, inspect_command_at_cursor,
    validate_single_llm_action,
};
pub use config::{
    ComfyUiConfig, ComfyWorkflowProfile, EditorConfig, JinraiConfig, OllamaConfig, OmarchyPalette,
    UiConfig, WorkspaceConfig, default_comfy_output_dir, load_omarchy_palette, parse_hex_rgb,
    relative_luminance,
};
pub use creative::{
    BoardCommand, CreativeSpark, DivergeCard, DivergePreset, DivergeRequest, MOODBOARD_FILENAME,
    MoodFrame, MoodRequest, SparkCategory, append_moodboard_note, append_moodboard_palette,
    append_moodboard_snippet, append_moodboard_visual, build_diverge_system_prompt,
    build_mood_strip_system_prompt, ensure_moodboard, extract_diverge_cards, extract_mood_frames,
    parse_board_args, parse_diverge_args, parse_mood_args, roll_spark,
};
pub use dataspace::{
    DataspaceAddress, DataspaceSegment, IntentOverride, MarkdownProseQuery, PromptIntent,
    classify_prompt_intent, detect_image_prompt_context_intent, detect_natural_web_search_intent,
    extract_dataspace_addresses, format_dataspace_ident, is_bare_dataspace_ident,
    is_question_prompt, join_dataspace_segment, parse_one_based_range, strip_file_anchor,
};
pub use diagrams::{
    ChartCommandSpec, ChartDataset, ChartKind, ChartPoint, DiagramPalette, RenderedSvg,
    build_chart_dataset_from_sheet, default_chart_columns, default_diagrams_cache_dir,
    ensure_cached_diagram_png, materialize_markdown_diagrams, parse_chart_command,
    rasterize_svg_to_png_bytes, render_chart_fence_to_svg, render_chart_to_svg,
    render_mermaid_to_svg,
};
pub use editorial::{
    AutocorrectEdit, CONSISTENCY_PAIRS, CRUTCH_WORDS, CrutchWordStat, PreflightCounts,
    PreflightItem, PreflightReport, RULE_ACRONYM_FIRST_USE, RULE_CLARITY_BLOAT,
    RULE_CONFUSABLE_WORD, RULE_MARKDOWN_STRUCTURE, RULE_PROJECT_TYPO, RULE_STYLE_CONSISTENCY,
    RULE_STYLE_GUIDE, RULE_WORD_ECHO, RuleDismissalStat, StyleGuideRules, StylePov, StyleTense,
    TypoPairStat, WorkspaceStyleBaseline, WritingVoiceSnapshot, build_preflight_report,
    build_workspace_style_baseline, check_acronym_issues, check_clarity_issues,
    check_confusable_issues, check_consistency_issues, check_echo_issues,
    check_markdown_structure_issues, check_project_typo_issues, check_safe_autocorrect,
    check_style_guide_issues, compute_prose_mask, compute_prose_mask_for_file,
    format_voice_analytics_markdown, match_replacement_case, parse_style_guide_rules,
    scan_crutch_words_and_cadence,
};
pub use embeddings::{
    BGE_QUERY_INSTRUCTION, CandleBertEngine, DEFAULT_CANDLE_MAX_SEQ_LEN, EmbeddingsConfig,
    LOCAL_MODEL_KEY_FAST, LOCAL_MODEL_KEY_PRECISION, LocalModelKind, LocalModelProgress,
    LocalSemanticCache, Model2VecEngine, SemanticEngineMode, cosine_similarity_f32,
    cosine_similarity_q8, default_local_models_dir, download_local_model, is_local_model_installed,
    local_model_dir, local_model_disk_bytes, quantize_l2_normalized, remove_local_model,
    write_synthetic_candle_bert_fixture, write_synthetic_model2vec_fixture,
};
pub use error_ux::{
    ErrorCategory, ErrorDomain, FriendlyError, diagnose_error, extract_retry_after_secs,
};
pub use export::{
    ExportDocument, ExportFormat, ExportOutcome, ExportPreset, ExportRequest,
    export_workspace_document, load_single_file_as_export_markdown, parse_export_args,
    prepare_workspace_export, render_export_docx, render_export_html, render_export_pdf,
};
pub use gallery::{
    DECK_TRASH_DIR_NAME, DeckItem, DeckMetaDiffEntry, DeckScope, MatrixAxis, MatrixRunSpec,
    PngComfyMeta, count_deck_trash, count_deck_trash_for_session, delete_trashed_deck_image,
    diff_deck_items, empty_deck_trash, empty_deck_trash_for_session, extract_png_comfy_meta,
    import_images_into_session_gallery, is_supported_image_ext, parse_deck_matrix_args,
    rename_session_image_folder, restore_trashed_deck_image, scan_deck_items, trash_deck_image,
};
pub use grammar::{
    GrammarCommand, GrammarDialect, GrammarIssue, GrammarMode, GrammarSeverity, GrammarSuggestion,
    JinraiGrammarChecker, build_proofread_system_prompt, format_grammar_report_markdown,
    parse_grammar_args,
};
pub use guide::{
    CONTROL_REGISTRY, ControlMeta, GuideEntryKind, GuideIndexEntry, GuideJourney, GuideSearchHit,
    GuideStage, HarvestedShortcut, LiveAppStateSnapshot, PLAYBOOKS, Playbook, PlaybookAction,
    build_app_guide_catalog, build_guide_llm_system_prompt, control_tooltip,
    decode_guide_uri_component, encode_guide_uri_component, find_playbook,
    format_guide_action_link, format_guide_grounded_footer, format_instant_guide_markdown,
};
pub use image_ref::{
    ImageRefAction, ImageResolution, ResolvedImageMatch, SessionImageDescriptor, derive_image_slug,
    extract_image_time_hhmm, extract_workflow_from_filename, find_session_image_by_hint,
    infer_image_role, resolve_image_reference,
};
pub use kobo_finish::{
    AutoToneResult, CubeLut, DEFAULT_FINISH_PROXY_MAX_EDGE, FinishLiveRetouchSession,
    FinishLookPreset, FinishRecipe, FinishWorkingProxy, HSL_BAND_NAMES, Histogram256, HslBand,
    ImageExportFormat, MaskLiveSurface, OklabColorStats, RetouchBrushKind, RetouchStroke,
    SeamBlendSpec, SmartExportOptions, SplitTone, ToneCurve, VisionAutoGradePatch,
    apply_finish_to_file, apply_seam_harmonizer_linear, build_checkerboard_bgra_bytes,
    builtin_look_presets, compute_auto_tone, compute_auto_white_balance, compute_image_oklab_stats,
    compute_transform_quad, default_kobo_looks_path, estimate_horizon_angle,
    eyedropper_white_balance, invert_3x3, load_seam_mask_for_size, load_user_look_presets,
    parse_vision_auto_grade_response, project_homography_point, rasterize_mask_bgra_bytes,
    save_user_look_presets, smart_export_image, solve_unit_to_quad_homography,
    vision_auto_grade_json_schema, vision_auto_grade_system_prompt,
};
pub use kobo_image::{
    CropRectPx, CutoutOutputMode, CutoutPlacementPlan, InpaintStitchPlan, MAX_INPAINT_WORK_PIXELS,
    MaskBrushMode, MaskStroke, OutpaintPadding, apply_cutout_placement_plan,
    apply_inpaint_stitch_plan, build_outpaint_canvas_and_mask,
    build_outpaint_canvas_and_mask_with_plan, compute_outpaint_padding_for_aspect,
    crop_image_to_png, image_has_meaningful_alpha, next_non_destructive_sibling_path,
    prepare_inpaint_crop_and_mask, rasterize_mask_luma, rasterize_mask_png_bytes,
    rasterize_mask_preview_rects, write_mask_png,
};
pub use kobo_timeline::{BranchTipInfo, KoboTimeline, MilestoneNode, MilestoneOp, SwimlaneRow};
pub use kobo_vision::{
    KoboVisionCritiqueResult, KoboVisionFixItem, KoboVisionFixTarget, KoboVisionReverseResult,
    kobo_vision_critique_json_schema, kobo_vision_critique_system_prompt,
    kobo_vision_reverse_json_schema, kobo_vision_reverse_system_prompt, parse_kobo_vision_critique,
    parse_kobo_vision_reverse,
};
pub use lexicon::{
    LexiconEmbedCandidate, LexiconEntry, LexiconInstallOptions, LexiconPack, LexiconProgress,
    LexiconRegister, LexiconSense, LexiconStatus, LexiconStore, LexiconSynonym,
    PositionedWordWebLeaf, PositionedWordWebSpoke, ReverseLookupHit, SensoryTexture,
    WordWebConstellation, WordWebLayout, WordWebLeaf, WordWebNode, WordWebSpoke,
    build_ai_fit_prompt, build_ai_reverse_prompt, build_lexicon_nuance_prompt,
    default_lexicon_db_path, extract_sentence_at_cursor, install_lexicon,
    install_lexicon_with_options, is_reverse_lookup_query, is_tls_cert_error,
    layout_word_web_constellation, match_word_case, merge_reverse_hits_hybrid,
    normalize_lexicon_ai_markdown, parse_ai_fit_response, parse_ai_reverse_response,
    sanitize_lexicon_error_for_ui, strip_reverse_query_prefix, word_span_at_cursor,
};
pub use manuscript::{
    ContinuityHit, ManuscriptChapterInfo, ManuscriptContextPack, ManuscriptStats,
    ProjectScaffoldKind, ProseEcho, ProseFlag, ProseReport, analyze_manuscript, analyze_prose,
    build_chapter_summary_prompt, build_manuscript_context_pack, detect_style_guide_register,
    estimate_reading_minutes, export_manuscript_markdown, is_manuscript_workspace,
    parse_style_guide_banned_words, parse_style_guide_target_words, read_style_guide,
    scaffold_manuscript_workspace, scaffold_project_workspace, search_manuscript_continuity,
    upsert_chapter_summary,
};
pub use markdown_tree::{
    MarkdownNode, MarkdownNodeKind, MarkdownTree, markdown_node_slug, parse_markdown_tree,
    splice_markdown_node,
};
pub use ollama::{
    ChatMessage, ChatOptions, OllamaClient, OllamaModelInfo, OllamaWireMessage, ReasoningEffort,
    RunningModelPs, StreamDelta, build_compaction_messages, build_ollama_wire_messages,
    is_muse_glimmer_model, is_ollama_cloud_model, parse_ollama_show_thinking,
    parse_ollama_show_vision, prepare_ollama_chat_request,
};
pub use online::{
    OnlineClient, WEB_FETCH_MAX_CHARS, WebSearchResult, WikimediaPhoto, build_search_query,
    clean_wikimedia_title, extract_readable_html_text, format_web_search_context_for_llm,
    format_wikimedia_photos_markdown, html_unescape, is_non_public_ip, normalize_ddg_link,
    parse_commons_imageinfo_json, parse_ddg_lite_html, parse_wikipedia_pageimages_json,
    validate_public_http_url, wikimedia_basename_key,
};
pub use output_normalizer::{
    NormalizedAssistantOutput, build_validator_repair_prompt, clean_extracted_prompt_card,
    extract_best_snippet, extract_inline_think_blocks, extract_json_image_prompt,
    looks_like_raw_json_blob, normalize_assistant_output, normalize_markdown_structure,
};
pub use prompt_engine::{
    CompletionItem, PredictiveContext, SLASH_COMMANDS, SLASH_COMMAND_ALIASES, SlashCommandSpec,
    SuggestionSource, VisionActionKind, build_vision_action_prompts, compute_ghost_suggestion,
    extract_session_turn_images, extract_session_vocab, filter_slash_commands,
    is_known_slash_command, list_comfy_session_images, parse_slash_command,
    sanitize_session_folder, search_prompt_history, suggest_completions, token_at_cursor,
};
pub use provider_adapters::{
    AnthropicAdapter, EncodedVisionImage, GeminiAdapter, GeminiThinkingMode, OpenAiAdapter,
    ProviderCapabilities, VISION_HISTORY_IMAGE_TURNS, VISION_MAX_ATTACHMENTS_PER_TURN,
    VISION_MAX_EDGE_PX, anthropic_supports_thinking, coalesce_strict_alternating_turns,
    encode_vision_image, gemini_thinking_mode, is_known_thinking_model, is_known_vision_model,
    is_openai_reasoning_model, ollama_default_supports_thinking, provider_capabilities,
    provider_capabilities_with_probe, provider_capabilities_with_probes,
    prune_history_message_images,
};
pub use providers::{
    BrowserAuthKind, BrowserAuthOutcome, BrowserAuthStart, ComfyAuthMode, ComfyProviderConfig,
    DEFAULT_LOCAL_COMFY_ID, DEFAULT_LOCAL_PROVIDER_ID, DiscoveredServer, DiscoveryTargetKind,
    LOCAL_COMFY_DISCOVERY_PORTS, LOCAL_LLM_DISCOVERY_PORTS, LlmProtocol, LlmProviderConfig,
    LocalSubnetInfo, ModelProbeOutcome, OAuthTokenRecord, ProviderPreflightReport,
    ProviderPreflightStep, ProvidersConfig, SecretsStore, api_key_fingerprint,
    build_provider_preflight_report, chat_once_provider, detect_api_key_provider_mismatch,
    detect_local_ipv4_subnet, discover_lan_servers, discover_local_servers,
    enforce_global_online_gate, enforce_model_online_gate, ensure_fresh_oauth_credential,
    fingerprint_local_server, format_provider_http_error, gemini_model_sort_key,
    generate_pkce_pair, is_chat_capable_gemini_model, is_chat_capable_openai_model,
    is_local_or_lan_url, is_standard_cloud_preset, is_unusable_model_error, list_provider_models,
    openai_model_sort_key, parse_llama_server_props_thinking, pkce_challenge_s256,
    probe_provider_model_capabilities, probe_provider_model_thinking,
    probe_provider_model_usability,
    probe_provider_models_batch, provider_billing_url, provider_browser_auth_kind,
    provider_console_key_url, provider_setup_guide, refresh_google_oauth_token,
    replace_url_host_preserving_port_path, resolve_secret_value, run_browser_oauth_pkce,
    stream_provider_chat,
};
pub use reader::{
    DeckBullet, DeckKind, DeckSlide, DeckTable, HtmlSection, LoadedDeckDoc, LoadedHtmlDoc,
    LoadedPdfDoc, LoadedWordDoc, PdfPage, ReadOnlyDocKind, WordComment, WordDocKind, WordSection,
    build_deck_context_for_llm, build_html_context_for_llm, build_pdf_context_for_llm,
    build_word_doc_context_for_llm, decode_html_entities, has_pdftoppm, is_deck_path,
    is_docx_path, is_html_path, is_odp_path, is_odt_path, is_pdf_path, is_pptx_path,
    is_readonly_doc_path, is_word_doc_path, load_deck_file, load_html_file, load_pdf_file,
    load_word_doc_file, parse_html_document, render_pdf_page_image, resolve_deck_prompt_slides,
    resolve_pdf_prompt_pages,
};
pub use skills::{
    SkillEntry, auto_feature_skills, build_effective_skill_system_message,
    build_effective_skill_system_message_for_turn, build_effective_skill_system_message_scoped,
    bundled_skills_dir, discover_skills_in_dirs, discover_user_skills, is_diffusion_prompt_skill,
    parse_skill_file,
};
pub use spell::{
    JinraiSpellChecker, ProjectTerm, default_personal_dictionary_path,
    harvest_workspace_project_terms,
};
pub use storage::{
    CollageCard, CollageCardKind, JinraiStore, ModelSamplingProfile, SearchHit, SessionRecord,
    TurnKind, TurnRecord, WorkspaceLayoutMode, format_local_iso_minute,
    format_local_iso_minute_from_ns, format_local_timeline_stamp, parse_search_snippet,
    timeline_needs_date,
};
pub use stream_guard::{
    DEFAULT_MAX_THINKING_TOKENS, GuardStatus, GuardTripReason, ModelFamilyHint, StreamGuard,
    detect_tail_repetition, model_family_hint, repeat_penalty_warning,
};
pub use structured::{
    LineIndex, LoadedStructuredDoc, MarkdownParagraph, MarkdownSection, MarkdownSentence,
    MarkdownWord, NodeKind, ProposedStructuredSplice, StructuralNode, StructuredFormat,
    StructuredTargetSlice, StructuredValidation, analyze_structured_doc, apply_structured_splice,
    apply_text_or_markdown_splice, build_structured_context_for_llm, extract_markdown_prose_slice,
    extract_structured_splices, find_markdown_section, format_structured_document,
    index_markdown_paragraphs, index_markdown_sections, index_paragraph_sentences,
    index_sentence_words, index_span_words, is_structured_path, resolve_structured_targets,
    splice_markdown_prose_slice, splice_markdown_section,
};
pub use tables::{
    CellValue, ColumnProfile, ColumnType, DelimitedConfig, LoadedWorkbook, MAX_TABLE_FILE_BYTES,
    ProposedTablePatch, QuoteWritePolicy, TableEditOp, TableFileKind, TableFilterClause,
    TableFilterOp, TablePatchParseError, TableSheet, TableSliceRequest, TableSnippetTarget,
    TableSortDir, TableSortSpec, apply_table_patch, apply_table_snippet,
    build_table_context_for_llm, compute_column_stats_for_rows, compute_filtered_sorted_rows,
    detect_delimited_config, excel_col_letter, export_workbook_to_path,
    extract_markdown_tables_as_csv, extract_table_patch_errors, extract_table_patches,
    extract_table_snippet, format_number_commas, format_number_compact, format_rows_delimited,
    format_table_patch_json, is_excel_path, is_table_path, load_delimited_str, load_workbook_file,
    normalize_column_key, parse_a1_cell, parse_excel_col_letter, parse_pasted_delimited_grid,
    parse_table_filter, parse_table_slice_requests, parse_table_snippet_target,
    serialize_sheet_delimited, workbook_diff_representation, write_workbook_file_with_backup,
    write_workbook_file_with_source, write_workbook_xlsx_bytes,
};
pub use thumbs::{
    default_thumbs_cache_dir, ensure_thumbnail, extract_local_file_paths, lookup_cached_thumbnail,
    path_to_file_uri, percent_decode_file_path,
};
pub use router::{
    RouteInput, TurnMode, TurnRoute, append_volatile_system_context, compile_system_messages,
    is_non_visual_false_positive_phrase, normalize_structured_table_patch_reply,
    preferred_diffusion_skill_for_workflow, route_turn, strip_polite_imperative_prefix,
    table_patch_json_schema,
};
pub use vim::{
    VIM_EX_BUILTINS, VIM_HELP_MARKDOWN, VimEffect, VimEngine, VimExAction, VimMode,
    complete_vim_ex_commands,
};
pub use workspace::{
    BackupDiffPreview, BackupSource, DiffSummary, EditorialRedline, FileBackupEntry,
    MAX_BACKUPS_PER_FILE, ProposedFileWrite, RedlineDecision, RedlineSegment, RestoreOutcome,
    TrashedWorkspaceFile, WORKSPACE_TRASH_DIR_NAME, WorkspaceFileEntry, WorkspaceMode,
    build_starter_example_markdown, build_workspace_system_prompt, count_workspace_trash,
    create_empty_workspace_file, create_empty_workspace_files, create_file_backup_snapshot,
    create_session_starter_workspace, create_session_starter_workspace_in,
    create_workspace_folder, default_session_workspace_dir, default_session_workspace_dir_in,
    default_workspaces_root, delete_trashed_workspace_file, detect_natural_rollback_intent,
    detect_workspace_write_intent, diff_file_against_backup, empty_workspace_trash,
    extract_file_proposal, extract_file_proposal_with_fallback, extract_file_proposals,
    extract_file_proposals_with_fallback, find_mentioned_workspace_file, is_binary_workspace_path,
    is_valid_backup_snapshot, list_file_backups, list_workspace_files, list_workspace_trash,
    read_workspace_file, rename_session_workspace_folder, resolve_workspace_path,
    restore_file_from_backup, restore_trashed_workspace_file, sanitize_workspace_session_slug,
    strip_file_proposal_blocks, trash_workspace_file, unified_diff, write_workspace_file,
    write_workspace_file_with_source,
};
pub use workspace_index::{
    FileStatStamp, MAX_PIN_BYTES, MAX_WORKSPACE_PINS, PIN_BUDGET_WARN_RATIO, ResolvedPin,
    WorkspaceChunk, WorkspaceDiskDiff, WorkspaceIndexReport, WorkspacePin, WorkspaceSearchHit,
    build_pinned_context_system_message, diff_workspace_stamps, estimate_tokens,
    extract_file_chunks, format_compact_tokens, resolve_workspace_pin, scan_workspace_file_stamps,
};
