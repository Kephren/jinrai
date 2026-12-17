pub mod config;
pub mod ollama;
pub mod prompt_engine;
pub mod spell;
pub mod storage;
pub mod thumbs;
pub mod vim;
pub mod workspace;

pub use config::{
    ComfyUiConfig, EditorConfig, JinraiConfig, OllamaConfig, OmarchyPalette, UiConfig,
    WorkspaceConfig, load_omarchy_palette, parse_hex_rgb,
};
pub use ollama::{
    ChatMessage, ChatOptions, OllamaClient, OllamaModelInfo, RunningModelPs, StreamDelta,
    build_compaction_messages,
};
pub use prompt_engine::{
    CompletionItem, PredictiveContext, SLASH_COMMANDS, SlashCommandSpec, SuggestionSource,
    compute_ghost_suggestion, extract_session_vocab, filter_slash_commands,
    list_comfy_session_images, parse_slash_command, sanitize_session_folder,
    search_prompt_history, suggest_completions,
};
pub use spell::{JinraiSpellChecker, default_personal_dictionary_path};
pub use vim::{VIM_HELP_MARKDOWN, VimEffect, VimEngine, VimExAction, VimMode};
pub use storage::{JinraiStore, SearchHit, SessionRecord, TurnRecord};
pub use thumbs::{
    default_thumbs_cache_dir, ensure_thumbnail, extract_local_file_paths, lookup_cached_thumbnail,
};
pub use workspace::{
    DiffSummary, ProposedFileWrite, WorkspaceFileEntry, WorkspaceMode,
    build_workspace_system_prompt, create_empty_workspace_file, create_workspace_folder,
    detect_workspace_write_intent, extract_file_proposal, list_workspace_files,
    read_workspace_file, resolve_workspace_path, unified_diff, write_workspace_file,
};
