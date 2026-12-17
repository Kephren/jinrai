pub mod ollama;
pub mod storage;
pub mod workspace;

pub use ollama::{ChatMessage, OllamaClient, OllamaModelInfo, StreamDelta};
pub use storage::{JinraiStore, SearchHit, SessionRecord, TurnRecord};
pub use workspace::{
    DiffSummary, WorkspaceFileEntry, WorkspaceMode, list_workspace_files, read_workspace_file,
    resolve_workspace_path, unified_diff, write_workspace_file,
};
