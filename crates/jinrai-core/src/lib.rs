pub mod config;
pub mod ollama;
pub mod storage;
pub mod thumbs;
pub mod workspace;

pub use config::{
    ComfyUiConfig, EditorConfig, JinraiConfig, OllamaConfig, OmarchyPalette, UiConfig,
    WorkspaceConfig, load_omarchy_palette, parse_hex_rgb,
};
pub use ollama::{
    ChatMessage, ChatOptions, OllamaClient, OllamaModelInfo, RunningModelPs, StreamDelta,
    build_compaction_messages,
};
pub use storage::{JinraiStore, SearchHit, SessionRecord, TurnRecord};
pub use thumbs::{
    default_thumbs_cache_dir, ensure_thumbnail, extract_local_file_paths, lookup_cached_thumbnail,
};
pub use workspace::{
    DiffSummary, WorkspaceFileEntry, WorkspaceMode, list_workspace_files, read_workspace_file,
    resolve_workspace_path, unified_diff, write_workspace_file,
};
