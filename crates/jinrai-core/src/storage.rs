use anyhow::{Context, Result, anyhow};
use chrono::Utc;
use directories::ProjectDirs;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use uuid::Uuid;

use crate::ollama::DEFAULT_OLLAMA_URL;
use crate::workspace_index::{
    FileStatStamp, WorkspaceChunk, WorkspaceIndexReport, WorkspacePin, WorkspaceSearchHit,
    diff_workspace_stamps, extract_file_chunks, scan_workspace_file_stamps,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WorkspaceLayoutMode {
    #[default]
    Chat,
    Shosai,
    Kobo,
}

impl WorkspaceLayoutMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::Shosai => "shosai",
            Self::Kobo => "kobo",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "shosai" | "zen" => Self::Shosai,
            "kobo" | "studio" => Self::Kobo,
            _ => Self::Chat,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionRecord {
    pub id: String,
    pub name: String,
    pub sort_order: i64,
    pub provider_id: String,
    pub provider_models: HashMap<String, String>,
    pub api_base: String,
    pub model: String,
    pub thinking: bool,
    pub reasoning_effort: crate::ReasoningEffort,
    pub online: bool,
    pub images: bool,
    pub comfy_enabled: bool,
    pub comfy_workflow: Option<String>,
    pub active_comfy_prompt: Option<String>,
    pub active_comfy_prompt_source: Option<String>,
    pub active_comfy_negative: Option<String>,
    pub active_comfy_image: Option<String>,
    pub manual_skills: Vec<String>,
    pub ctx_override: Option<u32>,
    pub temp_override: Option<f32>,
    pub repeat_penalty: Option<f32>,
    pub workspace_dir: Option<String>,
    pub workspace_mode: String,
    pub workspace_pane_open: bool,
    pub collage_mode: bool,
    pub workspace_layout_mode: WorkspaceLayoutMode,
    pub workspace_active_doc: Option<String>,
    pub pinned_context: Vec<WorkspacePin>,
    pub sidebar_open: Option<bool>,
    pub sidebar_width: Option<f32>,
    pub doc_width: Option<f32>,
    pub prompt_height: Option<f32>,
    pub last_accessed_at: i64,
    pub updated_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CollageCardKind {
    Word,
    Note,
    Spark,
    Palette,
    Image,
}

impl CollageCardKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Word => "word",
            Self::Note => "note",
            Self::Spark => "spark",
            Self::Palette => "palette",
            Self::Image => "image",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "word" => Self::Word,
            "spark" => Self::Spark,
            "palette" => Self::Palette,
            "image" => Self::Image,
            _ => Self::Note,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Word => "Word",
            Self::Note => "Note",
            Self::Spark => "Spark",
            Self::Palette => "Palette",
            Self::Image => "Visual",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollageCard {
    pub id: String,
    pub session_id: String,
    pub kind: CollageCardKind,
    pub title: String,
    pub body: String,
    pub media_path: Option<String>,
    pub hex_colors: Vec<String>,
    pub created_at: String,
}

impl CollageCard {
    /// Formats a card concisely for composing into the Prompt or exporting to `moodboard.md`.
    pub fn prompt_fragment(&self) -> String {
        match self.kind {
            CollageCardKind::Word => {
                if self.body.trim().is_empty() {
                    self.title.clone()
                } else {
                    format!("{} ({})", self.title.trim(), self.body.trim())
                }
            }
            CollageCardKind::Palette => {
                let swatches = self.hex_colors.join(", ");
                if self.body.trim().is_empty() {
                    format!("Palette — {}: {}", self.title.trim(), swatches)
                } else {
                    format!(
                        "Palette — {} ({}): {}",
                        self.title.trim(),
                        swatches,
                        self.body.trim()
                    )
                }
            }
            CollageCardKind::Image => {
                if self.body.trim().is_empty() {
                    format!("Visual ref: {}", self.title.trim())
                } else {
                    format!("Visual ref ({}): {}", self.title.trim(), self.body.trim())
                }
            }
            CollageCardKind::Spark | CollageCardKind::Note => {
                if self.title.trim().is_empty() {
                    self.body.trim().to_string()
                } else if self.body.trim().is_empty() {
                    self.title.trim().to_string()
                } else {
                    format!("{}: {}", self.title.trim(), self.body.trim())
                }
            }
        }
    }
}

/// Explicit semantic kind for a persisted conversation turn.
/// Stored directly in SQLite (`turns.kind`) so Results rendering and action menus dispatch on
/// known turn identity instead of guessing from arbitrary Markdown headings or prose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnKind {
    /// Normal chat prompt or assistant prose reply — never misclassified as cards or renders.
    #[default]
    Chat,
    /// `/diverge` creative angles (auto / story / product).
    Diverge,
    /// `/diverge --visual` visual creative angles (eligible for Draw).
    DivergeVisual,
    /// `/storyboard` 3-frame visual storyboard.
    Mood,
    /// `/spark` offline creative spark card.
    Spark,
    /// `/render-image-prompt` or `/draft-image-prompt` Create prompt card turn.
    DrawPrompt,
    /// `/draft-image-edit` or `/render-image-edit` Vision-grounded Edit prompt card turn.
    EditPrompt,
    /// ComfyUI rendered image output turn.
    ComfyRender,
    /// Offline diagnostic / utility report (`/grammar`, `/guide`, `/radar`, `/continuity`, etc.).
    Report,
    /// Visual-only error note (`role == "error"`).
    Error,
}

impl TurnKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::Diverge => "diverge",
            Self::DivergeVisual => "diverge_visual",
            Self::Mood => "mood",
            Self::Spark => "spark",
            Self::DrawPrompt => "draw_prompt",
            Self::EditPrompt => "edit_prompt",
            Self::ComfyRender => "comfy_render",
            Self::Report => "report",
            Self::Error => "error",
        }
    }

    pub fn from_db_str(s: &str, role: &str, model: &str) -> Self {
        match s.trim() {
            "diverge" => Self::Diverge,
            "diverge_visual" => Self::DivergeVisual,
            "mood" => Self::Mood,
            "spark" => Self::Spark,
            "draw_prompt" => Self::DrawPrompt,
            "edit_prompt" => Self::EditPrompt,
            "comfy_render" => Self::ComfyRender,
            "report" => Self::Report,
            "error" => Self::Error,
            _ => Self::infer_default(role, model),
        }
    }

    /// Safe default for legacy rows or direct `append_turn` calls that don't pass an explicit kind.
    pub fn infer_default(role: &str, model: &str) -> Self {
        if role == "error" {
            Self::Error
        } else if model.starts_with("ComfyUI") {
            Self::ComfyRender
        } else if model.starts_with("Spark") {
            Self::Spark
        } else {
            Self::Chat
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TurnRecord {
    pub id: String,
    pub session_id: String,
    pub seq: i64,
    pub role: String,
    pub content: String,
    pub thinking: String,
    pub model: String,
    #[serde(default)]
    pub kind: TurnKind,
    /// Optional local image file paths attached to a user turn for Vision LLMs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModelSamplingProfile {
    pub ctx_override: Option<u32>,
    pub temp_override: Option<f32>,
    pub repeat_penalty: Option<f32>,
}

#[derive(Debug, Clone)]
pub struct SearchHit {
    pub session_id: String,
    pub session_name: String,
    pub turn_id: String,
    pub role: String,
    pub model: String,
    pub snippet: String,
    pub created_at: String,
}

/// Format an RFC3339 timestamp into fixed compact local ISO-ish time (`YYYY-MM-DD HH:MM`).
pub fn format_local_iso_minute(rfc3339: &str) -> String {
    let trimmed = rfc3339.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(trimmed) {
        return dt
            .with_timezone(&chrono::Local)
            .format("%Y-%m-%d %H:%M")
            .to_string();
    }
    // Graceful fallback for non-RFC3339 timestamps (e.g. `YYYY-MM-DD HH:MM:SS`)
    let compact: String = trimmed.chars().take(16).collect();
    compact.replace('T', " ")
}

/// Format a Unix epoch nanosecond timestamp (e.g. workspace file `mtime_ns`) into fixed
/// compact local ISO-ish time (`YYYY-MM-DD HH:MM`). Returns empty string when `mtime_ns == 0`.
pub fn format_local_iso_minute_from_ns(mtime_ns: u64) -> String {
    if mtime_ns == 0 {
        return String::new();
    }
    let secs = (mtime_ns / 1_000_000_000) as i64;
    let nanos = (mtime_ns % 1_000_000_000) as u32;
    chrono::DateTime::<Utc>::from_timestamp(secs, nanos)
        .map(|dt| {
            dt.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

/// Returns `true` when any RFC3339 timestamp in `timestamps` falls on a local date
/// other than today (e.g. a multi-day or older session), so Timeline cards include `MM-DD`.
pub fn timeline_needs_date<'a, I>(timestamps: I) -> bool
where
    I: IntoIterator<Item = &'a str>,
{
    let today = chrono::Local::now().date_naive();
    timestamps.into_iter().any(|raw| {
        chrono::DateTime::parse_from_rfc3339(raw.trim())
            .map(|dt| dt.with_timezone(&chrono::Local).date_naive() != today)
            .unwrap_or(false)
    })
}

/// Format an RFC3339 timestamp in the user's local timezone for Timeline cards:
/// `HH:MM` for same-day sessions, or `MM-DD HH:MM` when the session spans/comes from earlier days.
pub fn format_local_timeline_stamp(rfc3339: &str, include_date: bool) -> String {
    let trimmed = rfc3339.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(trimmed) {
        let local = dt.with_timezone(&chrono::Local);
        return if include_date {
            local.format("%m-%d %H:%M").to_string()
        } else {
            local.format("%H:%M").to_string()
        };
    }
    if let Some(t_idx) = trimmed.find('T').or_else(|| trimmed.find(' ')) {
        let rest = &trimmed[t_idx + 1..];
        let hhmm: String = rest.chars().take(5).collect();
        if !hhmm.is_empty() {
            return hhmm;
        }
    }
    trimmed.chars().take(8).collect()
}

/// Sentinel characters emitted by `search_global`'s SQLite FTS5 `snippet()`.
pub const SEARCH_MATCH_START: char = '\u{0001}';
pub const SEARCH_MATCH_END: char = '\u{0002}';

/// Clean an FTS5 snippet (or metadata string) into a single readable line with
/// collapsed whitespace (no raw newlines/tabs) and exact UTF-8 byte ranges for
/// matched terms.
pub fn parse_search_snippet(
    raw: &str,
    fallback_query: &str,
) -> (String, Vec<std::ops::Range<usize>>) {
    let mut out = String::with_capacity(raw.len());
    let mut ranges: Vec<std::ops::Range<usize>> = Vec::new();
    let mut in_match = false;
    let mut match_start = 0usize;
    let mut prev_ws = true; // trims leading whitespace automatically

    for ch in raw.chars() {
        if ch == SEARCH_MATCH_START {
            if !in_match {
                in_match = true;
                match_start = out.len();
            }
            continue;
        }
        if ch == SEARCH_MATCH_END {
            if in_match {
                in_match = false;
                let end = out.trim_end().len();
                if end > match_start {
                    ranges.push(match_start..end);
                }
            }
            continue;
        }
        if ch.is_whitespace() {
            if !prev_ws {
                out.push(' ');
                prev_ws = true;
            }
        } else {
            out.push(ch);
            prev_ws = false;
        }
    }
    if in_match {
        let end = out.trim_end().len();
        if end > match_start {
            ranges.push(match_start..end);
        }
    }
    // Trim trailing space
    while out.ends_with(' ') {
        out.pop();
    }
    let final_len = out.len();
    for r in &mut ranges {
        if r.end > final_len {
            r.end = final_len;
        }
    }
    ranges.retain(|r| r.start < r.end && out.is_char_boundary(r.start) && out.is_char_boundary(r.end));

    // Fallback case-insensitive highlighting (e.g. for metadata/settings hits)
    if ranges.is_empty() && !fallback_query.trim().is_empty() {
        let lower_out = out.to_lowercase();
        if lower_out.len() == out.len() {
            for tok in fallback_query.split_whitespace() {
                let needle = tok.to_lowercase();
                if needle.is_empty() {
                    continue;
                }
                let mut offset = 0usize;
                while let Some(pos) = lower_out[offset..].find(&needle) {
                    let s = offset + pos;
                    let e = s + needle.len();
                    if out.is_char_boundary(s) && out.is_char_boundary(e) {
                        ranges.push(s..e);
                    }
                    offset = e;
                }
            }
            ranges.sort_by_key(|r| (r.start, r.end));
            // Merge overlapping ranges
            let mut merged: Vec<std::ops::Range<usize>> = Vec::with_capacity(ranges.len());
            for r in ranges {
                if let Some(last) = merged.last_mut()
                    && r.start <= last.end
                {
                    last.end = last.end.max(r.end);
                    continue;
                }
                merged.push(r);
            }
            ranges = merged;
        }
    }

    (out, ranges)
}

pub struct JinraiStore {
    conn: Connection,
    db_path: PathBuf,
}

impl JinraiStore {
    pub fn default_db_path() -> Result<PathBuf> {
        let proj = ProjectDirs::from("ai", "jinr", "jinrai")
            .ok_or_else(|| anyhow!("could not resolve OS data directory for jinrai"))?;
        let data_dir = proj.data_local_dir();
        std::fs::create_dir_all(data_dir)
            .with_context(|| format!("failed to create data dir {}", data_dir.display()))?;
        Ok(data_dir.join("jinrai.db"))
    }

    pub fn open_default() -> Result<Self> {
        let path = Self::default_db_path()?;
        Self::open(&path)
    }

    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)
            .with_context(|| format!("failed to open SQLite DB at {}", path.display()))?;
        conn.pragma_update(None, "busy_timeout", 5000)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        let store = Self {
            conn,
            db_path: path.to_path_buf(),
        };
        store.migrate()?;
        Ok(store)
    }

    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    fn migrate(&self) -> Result<()> {
        self.conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS sessions (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL UNIQUE,
                sort_order INTEGER NOT NULL DEFAULT 0,
                api_base TEXT NOT NULL DEFAULT 'http://localhost:11434',
                model TEXT NOT NULL DEFAULT '',
                thinking INTEGER NOT NULL DEFAULT 1,
                online INTEGER NOT NULL DEFAULT 0,
                images INTEGER NOT NULL DEFAULT 1,
                comfy_enabled INTEGER NOT NULL DEFAULT 1,
                workspace_dir TEXT,
                workspace_mode TEXT NOT NULL DEFAULT 'approval',
                workspace_pane_open INTEGER NOT NULL DEFAULT 0,
                workspace_active_doc TEXT,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS turns (
                id TEXT PRIMARY KEY,
                session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
                seq INTEGER NOT NULL,
                role TEXT NOT NULL,
                content TEXT NOT NULL,
                thinking TEXT NOT NULL DEFAULT '',
                model TEXT NOT NULL DEFAULT '',
                kind TEXT NOT NULL DEFAULT 'chat',
                created_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_turns_session_seq ON turns(session_id, seq);

            CREATE VIRTUAL TABLE IF NOT EXISTS turns_fts USING fts5(
                turn_id UNINDEXED,
                session_id UNINDEXED,
                content,
                thinking,
                tokenize='unicode61'
            );

            CREATE TABLE IF NOT EXISTS prompt_history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
                prompt TEXT NOT NULL,
                created_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_prompt_history_session ON prompt_history(session_id, id DESC);

            CREATE TABLE IF NOT EXISTS model_availability (
                provider_id TEXT NOT NULL,
                key_hash TEXT NOT NULL,
                model TEXT NOT NULL,
                usable INTEGER NOT NULL,
                reason TEXT NOT NULL DEFAULT '',
                checked_at INTEGER NOT NULL,
                PRIMARY KEY (provider_id, key_hash, model)
            );

            CREATE TABLE IF NOT EXISTS model_profiles (
                provider_id TEXT NOT NULL,
                model TEXT NOT NULL,
                ctx_override INTEGER,
                temp_override REAL,
                repeat_penalty REAL,
                updated_at TEXT NOT NULL,
                PRIMARY KEY (provider_id, model)
            );

            CREATE TABLE IF NOT EXISTS workspace_files_meta (
                workspace_root TEXT NOT NULL,
                rel_path TEXT NOT NULL,
                mtime_ns INTEGER NOT NULL,
                size_bytes INTEGER NOT NULL,
                indexed_at TEXT NOT NULL,
                PRIMARY KEY (workspace_root, rel_path)
            );

            CREATE TABLE IF NOT EXISTS workspace_chunks (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                workspace_root TEXT NOT NULL,
                rel_path TEXT NOT NULL,
                node_addr TEXT NOT NULL,
                title TEXT NOT NULL,
                body TEXT NOT NULL,
                est_tokens INTEGER NOT NULL DEFAULT 0
            );

            CREATE INDEX IF NOT EXISTS idx_ws_chunks_root_file
                ON workspace_chunks(workspace_root, rel_path);

            CREATE TABLE IF NOT EXISTS workspace_chunk_embeddings (
                chunk_id INTEGER NOT NULL,
                workspace_root TEXT NOT NULL,
                model_key TEXT NOT NULL,
                dim INTEGER NOT NULL,
                vec_q8 BLOB NOT NULL,
                updated_at TEXT NOT NULL,
                PRIMARY KEY (chunk_id, model_key)
            );

            CREATE INDEX IF NOT EXISTS idx_ws_chunk_emb_root_model
                ON workspace_chunk_embeddings(workspace_root, model_key);

            CREATE VIRTUAL TABLE IF NOT EXISTS workspace_chunks_fts USING fts5(
                chunk_id UNINDEXED,
                workspace_root UNINDEXED,
                rel_path,
                node_addr,
                title,
                body,
                tokenize='unicode61'
            );

            CREATE TABLE IF NOT EXISTS deck_stars (
                rel_key TEXT PRIMARY KEY,
                starred INTEGER NOT NULL DEFAULT 1,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS writing_typo_pairs (
                from_word TEXT NOT NULL,
                to_word TEXT NOT NULL,
                count INTEGER NOT NULL DEFAULT 1,
                last_seen TEXT NOT NULL,
                PRIMARY KEY (from_word, to_word)
            );

            CREATE TABLE IF NOT EXISTS writing_rule_dismissals (
                rule_name TEXT PRIMARY KEY,
                count INTEGER NOT NULL DEFAULT 1,
                last_seen TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS writing_crutch_counts (
                word TEXT PRIMARY KEY,
                count INTEGER NOT NULL DEFAULT 0,
                last_seen TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS writing_voice_stats (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                total_words INTEGER NOT NULL DEFAULT 0,
                total_sentences INTEGER NOT NULL DEFAULT 0,
                prompts_analyzed INTEGER NOT NULL DEFAULT 0,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS app_guide_meta (
                key TEXT PRIMARY KEY,
                val TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS app_guide_entries (
                id TEXT PRIMARY KEY,
                kind TEXT NOT NULL,
                title TEXT NOT NULL,
                ui_location TEXT NOT NULL,
                shortcut TEXT NOT NULL,
                command TEXT NOT NULL,
                summary TEXT NOT NULL,
                body TEXT NOT NULL,
                aliases TEXT NOT NULL,
                open_action TEXT NOT NULL DEFAULT ''
            );

            CREATE VIRTUAL TABLE IF NOT EXISTS app_guide_fts USING fts5(
                entry_id UNINDEXED,
                title,
                summary,
                body,
                aliases,
                shortcut,
                command,
                ui_location,
                tokenize='porter unicode61'
            );

            CREATE TABLE IF NOT EXISTS collage_cards (
                id TEXT PRIMARY KEY,
                session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
                kind TEXT NOT NULL,
                title TEXT NOT NULL DEFAULT '',
                body TEXT NOT NULL DEFAULT '',
                media_path TEXT,
                hex_colors_json TEXT NOT NULL DEFAULT '[]',
                created_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_collage_cards_session ON collage_cards(session_id, created_at);

            CREATE TABLE IF NOT EXISTS kobo_timelines (
                root_id TEXT PRIMARY KEY,
                timeline_json TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS kobo_timeline_paths (
                image_path TEXT PRIMARY KEY,
                root_id TEXT NOT NULL REFERENCES kobo_timelines(root_id) ON DELETE CASCADE,
                node_id TEXT NOT NULL
            );
            "#,
        )?;
        // Idempotent column migrations for existing DBs (zero data loss)
        for alter in [
            "ALTER TABLE sessions ADD COLUMN ctx_override INTEGER",
            "ALTER TABLE sessions ADD COLUMN temp_override REAL",
            "ALTER TABLE sessions ADD COLUMN repeat_penalty REAL",
            "ALTER TABLE sessions ADD COLUMN comfy_workflow TEXT",
            "ALTER TABLE sessions ADD COLUMN skills_json TEXT",
            "ALTER TABLE sessions ADD COLUMN sidebar_open INTEGER",
            "ALTER TABLE sessions ADD COLUMN sidebar_width REAL",
            "ALTER TABLE sessions ADD COLUMN doc_width REAL",
            "ALTER TABLE sessions ADD COLUMN prompt_height REAL",
            "ALTER TABLE sessions ADD COLUMN last_accessed_at INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE sessions ADD COLUMN provider_id TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE sessions ADD COLUMN provider_models_json TEXT NOT NULL DEFAULT '{}'",
            "ALTER TABLE sessions ADD COLUMN pinned_context_json TEXT NOT NULL DEFAULT '[]'",
            "ALTER TABLE sessions ADD COLUMN collage_mode INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE sessions ADD COLUMN active_comfy_prompt TEXT",
            "ALTER TABLE sessions ADD COLUMN active_comfy_prompt_source TEXT",
            "ALTER TABLE sessions ADD COLUMN active_comfy_negative TEXT",
            "ALTER TABLE sessions ADD COLUMN active_comfy_image TEXT",
            "ALTER TABLE sessions ADD COLUMN prompt_history_seeded INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE sessions ADD COLUMN reasoning_effort TEXT NOT NULL DEFAULT 'auto'",
            "ALTER TABLE sessions ADD COLUMN workspace_layout_mode TEXT NOT NULL DEFAULT 'chat'",
            "ALTER TABLE turns ADD COLUMN kind TEXT NOT NULL DEFAULT 'chat'",
            "ALTER TABLE turns ADD COLUMN images_json TEXT NOT NULL DEFAULT '[]'",
        ] {
            let _ = self.conn.execute(alter, []);
        }
        // Zero-loss migration: upgrade single-PK `workspace_chunk_embeddings(chunk_id)` to
        // composite `PRIMARY KEY (chunk_id, model_key)` so switching providers caches every
        // model's vectors side-by-side without overwriting earlier indexes.
        let ws_emb_pk_cols: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('workspace_chunk_embeddings') WHERE pk > 0",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if ws_emb_pk_cols == 1 {
            let _ = self.conn.execute_batch(
                "BEGIN IMMEDIATE;
                 CREATE TABLE workspace_chunk_embeddings_v2 (
                     chunk_id INTEGER NOT NULL,
                     workspace_root TEXT NOT NULL,
                     model_key TEXT NOT NULL,
                     dim INTEGER NOT NULL,
                     vec_q8 BLOB NOT NULL,
                     updated_at TEXT NOT NULL,
                     PRIMARY KEY (chunk_id, model_key)
                 );
                 INSERT OR REPLACE INTO workspace_chunk_embeddings_v2
                     (chunk_id, workspace_root, model_key, dim, vec_q8, updated_at)
                 SELECT chunk_id, workspace_root, model_key, dim, vec_q8, updated_at
                 FROM workspace_chunk_embeddings;
                 DROP TABLE workspace_chunk_embeddings;
                 ALTER TABLE workspace_chunk_embeddings_v2 RENAME TO workspace_chunk_embeddings;
                 CREATE INDEX IF NOT EXISTS idx_ws_chunk_emb_root_model
                     ON workspace_chunk_embeddings(workspace_root, model_key);
                 COMMIT;",
            );
        }
        // Backfill legacy rows (where last_accessed_at == 0) from their updated_at timestamp if available
        let _ = self.conn.execute(
            "UPDATE sessions
             SET last_accessed_at = CAST(strftime('%s', substr(updated_at, 1, 19)) AS INTEGER) * 1000
             WHERE last_accessed_at = 0 AND updated_at IS NOT NULL AND length(updated_at) >= 19",
            [],
        );
        // Idempotently rewrite renamed legacy slash commands in `prompt_history`, `turns`, and
        // `turns_fts` (e.g. `/web` -> `/search-web`, `/find-picture` -> `/search-picture`,
        // `/edit` -> `/edit-file`, etc.) so `Ctrl+R` history and editable turns stay current.
        let _ = self.migrate_legacy_slash_command_history();
        Ok(())
    }

    fn migrate_legacy_slash_command_history(&self) -> Result<()> {
        let mut hist_updates: Vec<(i64, String)> = Vec::new();
        {
            let mut stmt = self
                .conn
                .prepare("SELECT id, prompt FROM prompt_history WHERE prompt LIKE '/%'")?;
            let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
            for row in rows.flatten() {
                if let Some(updated) = rewrite_legacy_slash_command_prefix(&row.1) {
                    hist_updates.push((row.0, updated));
                }
            }
        }
        for (id, new_prompt) in hist_updates {
            let _ = self.conn.execute(
                "UPDATE prompt_history SET prompt = ?1 WHERE id = ?2",
                params![new_prompt, id],
            );
        }

        let mut turn_updates: Vec<(String, String, String)> = Vec::new();
        {
            let mut stmt = self.conn.prepare(
                "SELECT id, content, thinking FROM turns WHERE role = 'user' AND content LIKE '/%'",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?;
            for (id, content, thinking) in rows.flatten() {
                if let Some(updated) = rewrite_legacy_slash_command_prefix(&content) {
                    turn_updates.push((id, updated, thinking));
                }
            }
        }
        for (turn_id, new_content, thinking) in turn_updates {
            let _ = self.conn.execute(
                "UPDATE turns SET content = ?1 WHERE id = ?2",
                params![new_content, turn_id],
            );
            let _ = self.conn.execute(
                "UPDATE turns_fts SET content = ?1, thinking = ?2 WHERE turn_id = ?3",
                params![new_content, thinking, turn_id],
            );
        }
        Ok(())
    }

    pub fn list_sessions(&self) -> Result<Vec<SessionRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, sort_order, api_base, model, thinking, online, images, comfy_enabled,
                    comfy_workflow, skills_json, ctx_override, temp_override, repeat_penalty,
                    workspace_dir, workspace_mode, workspace_pane_open, workspace_active_doc,
                    sidebar_open, sidebar_width, doc_width, prompt_height, last_accessed_at, updated_at,
                    provider_id, provider_models_json, pinned_context_json, collage_mode,
                    active_comfy_prompt, active_comfy_prompt_source, active_comfy_negative,
                    active_comfy_image, reasoning_effort, workspace_layout_mode
             FROM sessions
             ORDER BY sort_order ASC, name COLLATE NOCASE ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let skills_raw: Option<String> = row.get(10)?;
            let manual_skills: Vec<String> = skills_raw
                .as_deref()
                .and_then(|s| serde_json::from_str(s).ok())
                .unwrap_or_default();
            let provider_id = row.get::<_, Option<String>>(24)?.unwrap_or_default();
            let model: String = row.get(4)?;
            let pm_raw: Option<String> = row.get(25)?;
            let mut provider_models: HashMap<String, String> = pm_raw
                .as_deref()
                .and_then(|s| serde_json::from_str(s).ok())
                .unwrap_or_default();
            if !provider_id.trim().is_empty()
                && !model.trim().is_empty()
                && !provider_models.contains_key(provider_id.trim())
            {
                provider_models.insert(provider_id.trim().to_string(), model.clone());
            }
            let pins_raw: Option<String> = row.get(26)?;
            let pinned_context: Vec<WorkspacePin> = pins_raw
                .as_deref()
                .and_then(|s| serde_json::from_str(s).ok())
                .unwrap_or_default();
            let collage_mode = row.get::<_, Option<i64>>(27)?.unwrap_or(0) != 0;
            Ok(SessionRecord {
                id: row.get(0)?,
                name: row.get(1)?,
                sort_order: row.get(2)?,
                provider_id,
                provider_models,
                api_base: row.get(3)?,
                model,
                thinking: row.get::<_, i64>(5)? != 0,
                reasoning_effort: row
                    .get::<_, Option<String>>(32)?
                    .as_deref()
                    .map(crate::ReasoningEffort::from_str_lossy)
                    .unwrap_or_default(),
                online: row.get::<_, i64>(6)? != 0,
                images: row.get::<_, i64>(7)? != 0,
                comfy_enabled: row.get::<_, i64>(8)? != 0,
                comfy_workflow: row.get(9)?,
                active_comfy_prompt: row.get(28)?,
                active_comfy_prompt_source: row.get(29)?,
                active_comfy_negative: row.get(30)?,
                active_comfy_image: row.get(31)?,
                manual_skills,
                ctx_override: row.get::<_, Option<i64>>(11)?.map(|v| v as u32),
                temp_override: row.get::<_, Option<f64>>(12)?.map(|v| v as f32),
                repeat_penalty: row.get::<_, Option<f64>>(13)?.map(|v| v as f32),
                workspace_dir: row.get(14)?,
                workspace_mode: row.get(15)?,
                workspace_pane_open: row.get::<_, i64>(16)? != 0,
                collage_mode,
                workspace_layout_mode: row
                    .get::<_, Option<String>>(33)?
                    .as_deref()
                    .map(WorkspaceLayoutMode::from_str_lossy)
                    .unwrap_or_default(),
                workspace_active_doc: row.get(17)?,
                pinned_context,
                sidebar_open: row.get::<_, Option<i64>>(18)?.map(|v| v != 0),
                sidebar_width: row.get::<_, Option<f64>>(19)?.map(|v| v as f32),
                doc_width: row.get::<_, Option<f64>>(20)?.map(|v| v as f32),
                prompt_height: row.get::<_, Option<f64>>(21)?.map(|v| v as f32),
                last_accessed_at: row.get(22)?,
                updated_at: row.get(23)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn ensure_default_session(&self) -> Result<SessionRecord> {
        let existing = self.list_sessions()?;
        if let Some(first) = existing.into_iter().next() {
            return Ok(first);
        }
        self.create_session("Default", DEFAULT_OLLAMA_URL, "")
    }

    pub fn create_session(&self, name: &str, api_base: &str, model: &str) -> Result<SessionRecord> {
        let clean_name = name.trim();
        if clean_name.is_empty() {
            return Err(anyhow!("session name cannot be empty"));
        }
        let next_order: i64 = self
            .conn
            .query_row("SELECT COALESCE(MAX(sort_order) + 1, 0) FROM sessions", [], |r| r.get(0))?;
        let rec = SessionRecord {
            id: Uuid::new_v4().to_string(),
            name: clean_name.to_string(),
            sort_order: next_order,
            provider_id: String::new(),
            provider_models: HashMap::new(),
            api_base: api_base.to_string(),
            model: model.to_string(),
            thinking: true,
            reasoning_effort: crate::ReasoningEffort::Auto,
            online: false,
            images: true,
            comfy_enabled: true,
            comfy_workflow: None,
            active_comfy_prompt: None,
            active_comfy_prompt_source: None,
            active_comfy_negative: None,
            active_comfy_image: None,
            manual_skills: Vec::new(),
            ctx_override: None,
            temp_override: None,
            repeat_penalty: None,
            workspace_dir: None,
            workspace_mode: "approval".to_string(),
            workspace_pane_open: false,
            collage_mode: false,
            workspace_layout_mode: WorkspaceLayoutMode::Chat,
            workspace_active_doc: None,
            pinned_context: Vec::new(),
            sidebar_open: None,
            sidebar_width: None,
            doc_width: None,
            prompt_height: None,
            last_accessed_at: 0,
            updated_at: Utc::now().to_rfc3339(),
        };
        self.conn.execute(
            "INSERT INTO sessions
             (id, name, sort_order, api_base, model, thinking, online, images, comfy_enabled,
              workspace_dir, workspace_mode, workspace_pane_open, workspace_active_doc, last_accessed_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            params![
                rec.id,
                rec.name,
                rec.sort_order,
                rec.api_base,
                rec.model,
                i64::from(rec.thinking),
                i64::from(rec.online),
                i64::from(rec.images),
                i64::from(rec.comfy_enabled),
                rec.workspace_dir,
                rec.workspace_mode,
                i64::from(rec.workspace_pane_open),
                rec.workspace_active_doc,
                rec.last_accessed_at,
                rec.updated_at,
            ],
        )?;
        Ok(rec)
    }

    /// Stamps `session_id` with a strictly monotonic UTC millisecond `last_accessed_at`
    /// so sorting by Last Accessed and reopening the last active session on launch are exact.
    pub fn touch_session_accessed(&self, session_id: &str) -> Result<i64> {
        let max_prev: i64 = self.conn.query_row(
            "SELECT COALESCE(MAX(last_accessed_at), 0) FROM sessions",
            [],
            |r| r.get(0),
        )?;
        let ts = Utc::now().timestamp_millis().max(max_prev + 1);
        self.conn.execute(
            "UPDATE sessions SET last_accessed_at = ?1 WHERE id = ?2",
            params![ts, session_id],
        )?;
        Ok(ts)
    }

    pub fn update_session_model(&self, session_id: &str, model: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET model = ?1, updated_at = ?2 WHERE id = ?3",
            params![model, Utc::now().to_rfc3339(), session_id],
        )?;
        Ok(())
    }

    /// Saves the selected model for a specific `(session_id, provider_id)` pair so switching
    /// between providers inside a session always restores the last model chosen for each provider.
    pub fn update_session_provider_model(
        &self,
        session_id: &str,
        provider_id: &str,
        model: &str,
    ) -> Result<()> {
        let pid = provider_id.trim();
        let m = model.trim();
        let existing_raw: Option<String> = self
            .conn
            .query_row(
                "SELECT provider_models_json FROM sessions WHERE id = ?1",
                params![session_id],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        let mut map: HashMap<String, String> = existing_raw
            .as_deref()
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_default();
        if !pid.is_empty() && !m.is_empty() {
            map.insert(pid.to_string(), m.to_string());
        }
        let json = serde_json::to_string(&map)?;
        self.conn.execute(
            "UPDATE sessions SET model = ?1, provider_models_json = ?2, updated_at = ?3 WHERE id = ?4",
            params![m, json, Utc::now().to_rfc3339(), session_id],
        )?;
        Ok(())
    }

    pub fn update_session_provider_models(
        &self,
        session_id: &str,
        provider_models: &HashMap<String, String>,
    ) -> Result<()> {
        let json = serde_json::to_string(provider_models)?;
        self.conn.execute(
            "UPDATE sessions SET provider_models_json = ?1, updated_at = ?2 WHERE id = ?3",
            params![json, Utc::now().to_rfc3339(), session_id],
        )?;
        Ok(())
    }

    /// Loads cached per-key model usability (`model -> usable`) for `(provider_id, key_hash)`.
    pub fn list_model_availability(
        &self,
        provider_id: &str,
        key_hash: &str,
    ) -> Result<HashMap<String, bool>> {
        let mut stmt = self.conn.prepare(
            "SELECT model, usable FROM model_availability WHERE provider_id = ?1 AND key_hash = ?2",
        )?;
        let rows = stmt.query_map(params![provider_id.trim(), key_hash.trim()], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? != 0))
        })?;
        let mut out = HashMap::new();
        for r in rows {
            let (m, ok) = r?;
            out.insert(m, ok);
        }
        Ok(out)
    }

    /// Persists a verified usability verdict (`true` = usable, `false` = retired/limit:0/denied)
    /// scoped to `(provider_id, key_hash, model)`.
    pub fn set_model_availability(
        &self,
        provider_id: &str,
        key_hash: &str,
        model: &str,
        usable: bool,
        reason: &str,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO model_availability (provider_id, key_hash, model, usable, reason, checked_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(provider_id, key_hash, model)
             DO UPDATE SET usable = excluded.usable, reason = excluded.reason, checked_at = excluded.checked_at",
            params![
                provider_id.trim(),
                key_hash.trim(),
                model.trim(),
                if usable { 1 } else { 0 },
                reason.trim(),
                Utc::now().timestamp(),
            ],
        )?;
        Ok(())
    }

    /// Clears cached model availability verdicts for `(provider_id, key_hash)` so re-testing
    /// after a billing/tier upgrade probes fresh.
    pub fn clear_model_availability(&self, provider_id: &str, key_hash: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM model_availability WHERE provider_id = ?1 AND key_hash = ?2",
            params![provider_id.trim(), key_hash.trim()],
        )?;
        Ok(())
    }

    pub fn update_session_model_params(
        &self,
        session_id: &str,
        ctx_override: Option<u32>,
        temp_override: Option<f32>,
        repeat_penalty: Option<f32>,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions
             SET ctx_override = ?1, temp_override = ?2, repeat_penalty = ?3, updated_at = ?4
             WHERE id = ?5",
            params![
                ctx_override.map(i64::from),
                temp_override.map(f64::from),
                repeat_penalty.map(f64::from),
                Utc::now().to_rfc3339(),
                session_id,
            ],
        )?;
        Ok(())
    }

    pub fn update_session_api_base(&self, session_id: &str, api_base: &str) -> Result<()> {
        let clean = api_base.trim().trim_end_matches('/');
        if clean.is_empty() {
            return Err(anyhow!("API URL cannot be empty"));
        }
        self.conn.execute(
            "UPDATE sessions SET api_base = ?1, updated_at = ?2 WHERE id = ?3",
            params![clean, Utc::now().to_rfc3339(), session_id],
        )?;
        Ok(())
    }

    pub fn update_session_provider(
        &self,
        session_id: &str,
        provider_id: &str,
        api_base: &str,
    ) -> Result<()> {
        let clean = api_base.trim().trim_end_matches('/');
        self.conn.execute(
            "UPDATE sessions SET provider_id = ?1, api_base = ?2, updated_at = ?3 WHERE id = ?4",
            params![provider_id.trim(), clean, Utc::now().to_rfc3339(), session_id],
        )?;
        Ok(())
    }

    pub fn get_model_profile(
        &self,
        provider_id: &str,
        model: &str,
    ) -> Result<Option<ModelSamplingProfile>> {
        let pid = provider_id.trim();
        let mdl = model.trim();
        if pid.is_empty() || mdl.is_empty() {
            return Ok(None);
        }
        let mut stmt = self.conn.prepare(
            "SELECT ctx_override, temp_override, repeat_penalty
             FROM model_profiles
             WHERE provider_id = ?1 AND model = ?2",
        )?;
        let mut rows = stmt.query(params![pid, mdl])?;
        if let Some(row) = rows.next()? {
            Ok(Some(ModelSamplingProfile {
                ctx_override: row.get::<_, Option<i64>>(0)?.map(|v| v as u32),
                temp_override: row.get::<_, Option<f64>>(1)?.map(|v| v as f32),
                repeat_penalty: row.get::<_, Option<f64>>(2)?.map(|v| v as f32),
            }))
        } else {
            Ok(None)
        }
    }

    pub fn upsert_model_profile(
        &self,
        provider_id: &str,
        model: &str,
        profile: &ModelSamplingProfile,
    ) -> Result<()> {
        let pid = provider_id.trim();
        let mdl = model.trim();
        if pid.is_empty() || mdl.is_empty() {
            return Ok(());
        }
        self.conn.execute(
            "INSERT INTO model_profiles (provider_id, model, ctx_override, temp_override, repeat_penalty, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(provider_id, model) DO UPDATE SET
               ctx_override = excluded.ctx_override,
               temp_override = excluded.temp_override,
               repeat_penalty = excluded.repeat_penalty,
               updated_at = excluded.updated_at",
            params![
                pid,
                mdl,
                profile.ctx_override.map(i64::from),
                profile.temp_override.map(f64::from),
                profile.repeat_penalty.map(f64::from),
                Utc::now().to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    pub fn duplicate_session(&self, session_id: &str) -> Result<SessionRecord> {
        self.clone_session_internal(session_id, None)
    }

    /// Forks a session up through `up_to_turn_id` (inclusive) into a new branch session
    /// named `<Session> (branch)` (auto-numbered if repeated), preserving layout, workspace,
    /// toggles, sampling params, and per-provider model memory.
    pub fn fork_session_at_turn(
        &self,
        session_id: &str,
        up_to_turn_id: &str,
    ) -> Result<SessionRecord> {
        self.clone_session_internal(session_id, Some(up_to_turn_id))
    }

    fn clone_session_internal(
        &self,
        session_id: &str,
        up_to_turn_id: Option<&str>,
    ) -> Result<SessionRecord> {
        let sessions = self.list_sessions()?;
        let src = sessions
            .iter()
            .find(|s| s.id == session_id)
            .ok_or_else(|| anyhow!("session not found"))?
            .clone();
        let new_name = if up_to_turn_id.is_some() {
            let base_cand = format!("{} (branch)", src.name);
            if !sessions.iter().any(|s| s.name.eq_ignore_ascii_case(&base_cand)) {
                base_cand
            } else {
                let mut n = 2usize;
                loop {
                    let cand = format!("{} (branch {n})", src.name);
                    if !sessions.iter().any(|s| s.name.eq_ignore_ascii_case(&cand)) {
                        break cand;
                    }
                    n += 1;
                }
            }
        } else {
            let mut suffix = 2usize;
            loop {
                let cand = format!("{} ({suffix})", src.name);
                if !sessions.iter().any(|s| s.name.eq_ignore_ascii_case(&cand)) {
                    break cand;
                }
                suffix += 1;
            }
        };
        let dup = self.create_session(&new_name, &src.api_base, &src.model)?;
        if !src.provider_id.is_empty() {
            let _ = self.update_session_provider(&dup.id, &src.provider_id, &src.api_base);
        }
        if !src.provider_models.is_empty() {
            let _ = self.update_session_provider_models(&dup.id, &src.provider_models);
        }
        self.update_session_toggles(
            &dup.id,
            src.thinking,
            src.online,
            src.images,
            src.comfy_enabled,
        )?;
        let _ = self.update_session_reasoning_effort(&dup.id, src.reasoning_effort);
        let _ = self.update_session_model_params(
            &dup.id,
            src.ctx_override,
            src.temp_override,
            src.repeat_penalty,
        );
        if src.comfy_workflow.is_some() {
            let _ = self.update_session_comfy_workflow(&dup.id, src.comfy_workflow.as_deref());
        }
        if src.active_comfy_prompt.is_some() {
            let _ = self.update_session_active_comfy_prompt(
                &dup.id,
                src.active_comfy_prompt.as_deref(),
                src.active_comfy_prompt_source.as_deref(),
            );
        }
        if src.active_comfy_negative.is_some() {
            let _ = self.update_session_active_comfy_negative(
                &dup.id,
                src.active_comfy_negative.as_deref(),
            );
        }
        if src.active_comfy_image.is_some() {
            let _ = self.update_session_active_comfy_image(
                &dup.id,
                src.active_comfy_image.as_deref(),
            );
        }
        if !src.manual_skills.is_empty() {
            let _ = self.update_session_skills(&dup.id, &src.manual_skills);
        }
        self.update_session_workspace(
            &dup.id,
            src.workspace_dir.as_deref(),
            src.workspace_pane_open,
            src.workspace_active_doc.as_deref(),
        )?;
        if !src.pinned_context.is_empty() {
            let _ = self.update_session_pinned_context(&dup.id, &src.pinned_context);
        }
        if src.collage_mode {
            let _ = self.update_session_collage_mode(&dup.id, true);
        }
        if src.workspace_layout_mode != WorkspaceLayoutMode::Chat {
            let _ = self.update_session_workspace_layout_mode(&dup.id, src.workspace_layout_mode);
        }
        if let Ok(cards) = self.list_collage_cards(&src.id) {
            for card in cards {
                let _ = self.add_collage_card(
                    &dup.id,
                    card.kind,
                    &card.title,
                    &card.body,
                    card.media_path.as_deref(),
                    &card.hex_colors,
                );
            }
        }
        if src.sidebar_open.is_some()
            || src.sidebar_width.is_some()
            || src.doc_width.is_some()
            || src.prompt_height.is_some()
        {
            self.conn.execute(
                "UPDATE sessions
                 SET sidebar_open = ?1, sidebar_width = ?2, doc_width = ?3, prompt_height = ?4, updated_at = ?5
                 WHERE id = ?6",
                params![
                    src.sidebar_open.map(i64::from),
                    src.sidebar_width.map(f64::from),
                    src.doc_width.map(f64::from),
                    src.prompt_height.map(f64::from),
                    Utc::now().to_rfc3339(),
                    dup.id,
                ],
            )?;
        }
        let all_turns = self.list_turns(&src.id)?;
        let copy_end = if let Some(target_tid) = up_to_turn_id {
            let idx = all_turns
                .iter()
                .position(|t| t.id == target_tid)
                .ok_or_else(|| anyhow!("target turn not found for fork"))?;
            idx + 1
        } else {
            all_turns.len()
        };
        for t in &all_turns[..copy_end] {
            self.append_turn_with_kind_and_images(
                &dup.id,
                &t.role,
                &t.content,
                &t.thinking,
                &t.model,
                t.kind,
                &t.images,
            )?;
        }
        let refreshed = self
            .list_sessions()?
            .into_iter()
            .find(|s| s.id == dup.id)
            .unwrap_or(dup);
        Ok(refreshed)
    }

    pub fn move_session(&self, session_id: &str, delta: i32) -> Result<bool> {
        let mut sessions = self.list_sessions()?;
        let Some(idx) = sessions.iter().position(|s| s.id == session_id) else {
            return Ok(false);
        };
        let target = idx as i32 + delta;
        if target < 0 || target >= sessions.len() as i32 {
            return Ok(false);
        }
        sessions.swap(idx, target as usize);
        for (i, s) in sessions.iter().enumerate() {
            self.conn.execute(
                "UPDATE sessions SET sort_order = ?1 WHERE id = ?2",
                params![i as i64, s.id],
            )?;
        }
        Ok(true)
    }

    pub fn update_session_layout(
        &self,
        session_id: &str,
        sidebar_open: bool,
        sidebar_width: f32,
        doc_col_open: bool,
        doc_width: f32,
        prompt_height: f32,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions
             SET sidebar_open = ?1,
                 sidebar_width = ?2,
                 workspace_pane_open = ?3,
                 doc_width = ?4,
                 prompt_height = ?5,
                 updated_at = ?6
             WHERE id = ?7",
            params![
                i64::from(sidebar_open),
                f64::from(sidebar_width),
                i64::from(doc_col_open),
                f64::from(doc_width),
                f64::from(prompt_height),
                Utc::now().to_rfc3339(),
                session_id,
            ],
        )?;
        Ok(())
    }

    pub fn update_session_toggles(
        &self,
        session_id: &str,
        thinking: bool,
        online: bool,
        images: bool,
        comfy_enabled: bool,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions
             SET thinking = ?1, online = ?2, images = ?3, comfy_enabled = ?4, updated_at = ?5
             WHERE id = ?6",
            params![
                i64::from(thinking),
                i64::from(online),
                i64::from(images),
                i64::from(comfy_enabled),
                Utc::now().to_rfc3339(),
                session_id,
            ],
        )?;
        Ok(())
    }

    pub fn update_session_reasoning_effort(
        &self,
        session_id: &str,
        effort: crate::ReasoningEffort,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET reasoning_effort = ?1, updated_at = ?2 WHERE id = ?3",
            params![effort.as_str(), Utc::now().to_rfc3339(), session_id],
        )?;
        Ok(())
    }

    pub fn update_session_workspace_layout_mode(
        &self,
        session_id: &str,
        mode: WorkspaceLayoutMode,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET workspace_layout_mode = ?1, updated_at = ?2 WHERE id = ?3",
            params![mode.as_str(), Utc::now().to_rfc3339(), session_id],
        )?;
        Ok(())
    }

    pub fn update_session_comfy_workflow(
        &self,
        session_id: &str,
        workflow: Option<&str>,
    ) -> Result<()> {
        let clean = workflow.map(str::trim).filter(|s| !s.is_empty());
        self.conn.execute(
            "UPDATE sessions SET comfy_workflow = ?1, updated_at = ?2 WHERE id = ?3",
            params![clean, Utc::now().to_rfc3339(), session_id],
        )?;
        Ok(())
    }

    pub fn update_session_active_comfy_prompt(
        &self,
        session_id: &str,
        prompt: Option<&str>,
        source: Option<&str>,
    ) -> Result<()> {
        let clean_prompt = prompt.map(str::trim).filter(|s| !s.is_empty());
        let clean_source = clean_prompt.and_then(|_| {
            source
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or(Some("user"))
        });
        self.conn.execute(
            "UPDATE sessions
             SET active_comfy_prompt = ?1, active_comfy_prompt_source = ?2, updated_at = ?3
             WHERE id = ?4",
            params![clean_prompt, clean_source, Utc::now().to_rfc3339(), session_id],
        )?;
        Ok(())
    }

    pub fn update_session_active_comfy_negative(
        &self,
        session_id: &str,
        negative: Option<&str>,
    ) -> Result<()> {
        // Note: preserve Some("") as an explicit "clear workflow default negative" override,
        // while None reverts to inheriting the workflow baseline (`✦`).
        let clean_neg = negative.map(|s| s.trim());
        self.conn.execute(
            "UPDATE sessions
             SET active_comfy_negative = ?1, updated_at = ?2
             WHERE id = ?3",
            params![clean_neg, Utc::now().to_rfc3339(), session_id],
        )?;
        Ok(())
    }

    pub fn update_session_active_comfy_image(
        &self,
        session_id: &str,
        image_path: Option<&str>,
    ) -> Result<()> {
        let clean_img = image_path.map(str::trim).filter(|s| !s.is_empty());
        self.conn.execute(
            "UPDATE sessions
             SET active_comfy_image = ?1, updated_at = ?2
             WHERE id = ?3",
            params![clean_img, Utc::now().to_rfc3339(), session_id],
        )?;
        Ok(())
    }

    pub fn update_session_skills(&self, session_id: &str, skills: &[String]) -> Result<()> {
        let json = serde_json::to_string(skills)?;
        self.conn.execute(
            "UPDATE sessions SET skills_json = ?1, updated_at = ?2 WHERE id = ?3",
            params![json, Utc::now().to_rfc3339(), session_id],
        )?;
        Ok(())
    }

    pub fn rename_session(&self, session_id: &str, new_name: &str) -> Result<()> {
        let clean = new_name.trim();
        if clean.is_empty() {
            return Err(anyhow!("session name cannot be empty"));
        }
        self.conn.execute(
            "UPDATE sessions SET name = ?1, updated_at = ?2 WHERE id = ?3",
            params![clean, Utc::now().to_rfc3339(), session_id],
        )?;
        Ok(())
    }

    pub fn delete_session(&self, session_id: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM turns_fts WHERE session_id = ?1",
            params![session_id],
        )?;
        self.conn.execute(
            "DELETE FROM prompt_history WHERE session_id = ?1",
            params![session_id],
        )?;
        self.conn.execute("DELETE FROM sessions WHERE id = ?1", params![session_id])?;
        Ok(())
    }

    pub fn push_prompt_history(&self, session_id: &str, prompt: &str) -> Result<()> {
        let trimmed = prompt.trim();
        if trimmed.is_empty() {
            return Ok(());
        }
        let last: Option<String> = self
            .conn
            .query_row(
                "SELECT prompt FROM prompt_history WHERE session_id = ?1 ORDER BY id DESC LIMIT 1",
                params![session_id],
                |r| r.get(0),
            )
            .optional()?;
        if last.as_deref() == Some(trimmed) {
            return Ok(());
        }
        self.conn.execute(
            "INSERT INTO prompt_history (session_id, prompt, created_at) VALUES (?1, ?2, ?3)",
            params![session_id, trimmed, Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    pub fn list_prompt_history(&self, session_id: &str, limit: usize) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT prompt FROM prompt_history WHERE session_id = ?1 ORDER BY id DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![session_id, limit as i64], |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        out.reverse();
        Ok(out)
    }

    pub fn is_prompt_history_seeded(&self, session_id: &str) -> Result<bool> {
        let seeded: Option<i64> = self
            .conn
            .query_row(
                "SELECT prompt_history_seeded FROM sessions WHERE id = ?1",
                params![session_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(seeded.unwrap_or(0) != 0)
    }

    /// Materializes a legacy session's merged prompt history into `prompt_history` and marks
    /// `prompt_history_seeded = 1` so subsequent per-item deletes or Clear History never
    /// resurrect deleted prompts from older `turns`.
    pub fn seed_prompt_history_from_turns(
        &self,
        session_id: &str,
        merged_entries: &[String],
    ) -> Result<()> {
        if self.is_prompt_history_seeded(session_id)? {
            return Ok(());
        }
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "DELETE FROM prompt_history WHERE session_id = ?1",
            params![session_id],
        )?;
        let mut prev: Option<&str> = None;
        for entry in merged_entries {
            let trimmed = entry.trim();
            if trimmed.is_empty() || prev == Some(trimmed) {
                continue;
            }
            self.conn.execute(
                "INSERT INTO prompt_history (session_id, prompt, created_at) VALUES (?1, ?2, ?3)",
                params![session_id, trimmed, &now],
            )?;
            prev = Some(trimmed);
        }
        self.conn.execute(
            "UPDATE sessions SET prompt_history_seeded = 1 WHERE id = ?1",
            params![session_id],
        )?;
        Ok(())
    }

    /// Permanently deletes all matching entries for `prompt` from `session_id`'s `prompt_history`
    /// and marks `prompt_history_seeded = 1`.
    pub fn delete_prompt_history_entry(&self, session_id: &str, prompt: &str) -> Result<usize> {
        let trimmed = prompt.trim();
        if trimmed.is_empty() {
            return Ok(0);
        }
        let deleted = self.conn.execute(
            "DELETE FROM prompt_history WHERE session_id = ?1 AND trim(prompt) = ?2",
            params![session_id, trimmed],
        )?;
        self.conn.execute(
            "UPDATE sessions SET prompt_history_seeded = 1 WHERE id = ?1",
            params![session_id],
        )?;
        Ok(deleted)
    }

    /// Permanently clears all `prompt_history` rows for `session_id` and marks
    /// `prompt_history_seeded = 1` so old chat turns are not re-imported.
    pub fn clear_prompt_history(&self, session_id: &str) -> Result<usize> {
        let deleted = self.conn.execute(
            "DELETE FROM prompt_history WHERE session_id = ?1",
            params![session_id],
        )?;
        self.conn.execute(
            "UPDATE sessions SET prompt_history_seeded = 1 WHERE id = ?1",
            params![session_id],
        )?;
        Ok(deleted)
    }

    pub fn update_session_workspace(
        &self,
        session_id: &str,
        workspace_dir: Option<&str>,
        pane_open: bool,
        active_doc: Option<&str>,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions
             SET workspace_dir = ?1, workspace_pane_open = ?2, workspace_active_doc = ?3, updated_at = ?4
             WHERE id = ?5",
            params![
                workspace_dir,
                i64::from(pane_open),
                active_doc,
                Utc::now().to_rfc3339(),
                session_id
            ],
        )?;
        Ok(())
    }

    pub fn update_session_workspace_mode(&self, session_id: &str, mode: &str) -> Result<()> {
        let norm = if mode.eq_ignore_ascii_case("yolo") {
            "yolo"
        } else {
            "approval"
        };
        self.conn.execute(
            "UPDATE sessions SET workspace_mode = ?1, updated_at = ?2 WHERE id = ?3",
            params![norm, Utc::now().to_rfc3339(), session_id],
        )?;
        Ok(())
    }

    pub fn update_session_pinned_context(
        &self,
        session_id: &str,
        pins: &[WorkspacePin],
    ) -> Result<()> {
        let json = serde_json::to_string(pins)?;
        self.conn.execute(
            "UPDATE sessions SET pinned_context_json = ?1, updated_at = ?2 WHERE id = ?3",
            params![json, Utc::now().to_rfc3339(), session_id],
        )?;
        Ok(())
    }

    pub fn update_session_collage_mode(&self, session_id: &str, collage_mode: bool) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET collage_mode = ?1, updated_at = ?2 WHERE id = ?3",
            params![i64::from(collage_mode), Utc::now().to_rfc3339(), session_id],
        )?;
        Ok(())
    }

    pub fn list_deck_stars(&self) -> Result<HashSet<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT rel_key FROM deck_stars WHERE starred != 0")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        let mut out = HashSet::new();
        for r in rows {
            out.insert(r?);
        }
        Ok(out)
    }

    pub fn set_deck_star(&self, rel_key: &str, starred: bool) -> Result<()> {
        let k = rel_key.trim();
        if k.is_empty() {
            return Ok(());
        }
        if starred {
            self.conn.execute(
                "INSERT INTO deck_stars (rel_key, starred, updated_at)
                 VALUES (?1, 1, ?2)
                 ON CONFLICT(rel_key) DO UPDATE SET starred = 1, updated_at = excluded.updated_at",
                params![k, Utc::now().to_rfc3339()],
            )?;
        } else {
            self.conn.execute("DELETE FROM deck_stars WHERE rel_key = ?1", params![k])?;
        }
        Ok(())
    }

    /// Rewrites `deck_stars.rel_key` prefixes (`<old_slug>/<file>` -> `<new_slug>/<file>`)
    /// when a session is renamed so Favorites stay attached to the renamed session's images.
    pub fn rename_deck_stars_prefix(&self, old_slug: &str, new_slug: &str) -> Result<()> {
        if old_slug.is_empty() || new_slug.is_empty() || old_slug == new_slug {
            return Ok(());
        }
        let old_prefix = format!("{old_slug}/");
        let new_prefix = format!("{new_slug}/");
        let existing: Vec<String> = {
            let mut stmt = self
                .conn
                .prepare("SELECT rel_key FROM deck_stars WHERE starred != 0")?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            rows.filter_map(|r| r.ok())
                .filter(|k| k.starts_with(&old_prefix))
                .collect()
        };
        let now = Utc::now().to_rfc3339();
        for old_key in existing {
            if let Some(rest) = old_key.strip_prefix(&old_prefix) {
                let new_key = format!("{new_prefix}{rest}");
                self.conn.execute(
                    "INSERT INTO deck_stars (rel_key, starred, updated_at)
                     VALUES (?1, 1, ?2)
                     ON CONFLICT(rel_key) DO UPDATE SET starred = 1, updated_at = excluded.updated_at",
                    params![new_key, now],
                )?;
                self.conn.execute(
                    "DELETE FROM deck_stars WHERE rel_key = ?1",
                    params![old_key],
                )?;
            }
        }
        Ok(())
    }

    /// Updates saved turn content paths (`<old_dir>` -> `<new_dir>`) for `session_id` after
    /// renaming a session's ComfyUI output subfolder so inline Results images stay intact.
    pub fn rewrite_session_turn_paths(
        &self,
        session_id: &str,
        old_dir: &std::path::Path,
        new_dir: &std::path::Path,
    ) -> Result<()> {
        let old_s = old_dir.to_string_lossy();
        let new_s = new_dir.to_string_lossy();
        if old_s.is_empty() || old_s == new_s {
            return Ok(());
        }
        let old_fwd = old_s.replace('\\', "/");
        let new_fwd = new_s.replace('\\', "/");
        let turns: Vec<(String, String)> = {
            let mut stmt = self
                .conn
                .prepare("SELECT id, content FROM turns WHERE session_id = ?1")?;
            let rows = stmt.query_map(params![session_id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })?;
            rows.filter_map(|r| r.ok()).collect()
        };
        for (turn_id, content) in turns {
            let mut updated = content.replace(old_s.as_ref(), new_s.as_ref());
            if old_fwd != old_s {
                updated = updated.replace(&old_fwd, &new_fwd);
            }
            if updated != content {
                self.conn.execute(
                    "UPDATE turns SET content = ?1 WHERE id = ?2",
                    params![updated, turn_id],
                )?;
                self.conn.execute(
                    "UPDATE turns_fts SET content = ?1 WHERE turn_id = ?2",
                    params![updated, turn_id],
                )?;
            }
        }
        Ok(())
    }

    pub fn list_collage_cards(&self, session_id: &str) -> Result<Vec<CollageCard>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, session_id, kind, title, body, media_path, hex_colors_json, created_at
             FROM collage_cards
             WHERE session_id = ?1
             ORDER BY rowid ASC",
        )?;
        let rows = stmt.query_map(params![session_id], |row| {
            let kind_s: String = row.get(2)?;
            let hex_json: String = row.get(6)?;
            let hex_colors: Vec<String> = serde_json::from_str(&hex_json).unwrap_or_default();
            Ok(CollageCard {
                id: row.get(0)?,
                session_id: row.get(1)?,
                kind: CollageCardKind::parse(&kind_s),
                title: row.get(3)?,
                body: row.get(4)?,
                media_path: row.get(5)?,
                hex_colors,
                created_at: row.get(7)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn add_collage_card(
        &self,
        session_id: &str,
        kind: CollageCardKind,
        title: &str,
        body: &str,
        media_path: Option<&str>,
        hex_colors: &[String],
    ) -> Result<CollageCard> {
        let rec = CollageCard {
            id: Uuid::new_v4().to_string(),
            session_id: session_id.to_string(),
            kind,
            title: title.trim().to_string(),
            body: body.trim().to_string(),
            media_path: media_path.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
            hex_colors: hex_colors.to_vec(),
            created_at: Utc::now().to_rfc3339(),
        };
        let hex_json = serde_json::to_string(&rec.hex_colors)?;
        self.conn.execute(
            "INSERT INTO collage_cards (id, session_id, kind, title, body, media_path, hex_colors_json, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                rec.id,
                rec.session_id,
                rec.kind.as_str(),
                rec.title,
                rec.body,
                rec.media_path,
                hex_json,
                rec.created_at,
            ],
        )?;
        Ok(rec)
    }

    pub fn delete_collage_card(&self, card_id: &str) -> Result<()> {
        self.conn.execute("DELETE FROM collage_cards WHERE id = ?1", params![card_id])?;
        Ok(())
    }

    pub fn clear_collage_cards(&self, session_id: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM collage_cards WHERE session_id = ?1",
            params![session_id],
        )?;
        Ok(())
    }

    pub fn list_turns(&self, session_id: &str) -> Result<Vec<TurnRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, session_id, seq, role, content, thinking, model, kind, images_json, created_at
             FROM turns
             WHERE session_id = ?1
             ORDER BY seq ASC",
        )?;
        let rows = stmt.query_map(params![session_id], |row| {
            let role: String = row.get(3)?;
            let model: String = row.get(6)?;
            let kind_raw: String = row.get::<_, Option<String>>(7)?.unwrap_or_default();
            let kind = TurnKind::from_db_str(&kind_raw, &role, &model);
            let images_raw: String = row.get::<_, Option<String>>(8)?.unwrap_or_default();
            let images: Vec<String> = if images_raw.trim().is_empty() || images_raw == "[]" {
                Vec::new()
            } else {
                serde_json::from_str(&images_raw).unwrap_or_default()
            };
            Ok(TurnRecord {
                id: row.get(0)?,
                session_id: row.get(1)?,
                seq: row.get(2)?,
                role,
                content: row.get(4)?,
                thinking: row.get(5)?,
                model,
                kind,
                images,
                created_at: row.get(9)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn append_turn(
        &self,
        session_id: &str,
        role: &str,
        content: &str,
        thinking: &str,
        model: &str,
    ) -> Result<TurnRecord> {
        let kind = TurnKind::infer_default(role, model);
        self.append_turn_with_kind_and_images(session_id, role, content, thinking, model, kind, &[])
    }

    pub fn append_turn_with_kind(
        &self,
        session_id: &str,
        role: &str,
        content: &str,
        thinking: &str,
        model: &str,
        kind: TurnKind,
    ) -> Result<TurnRecord> {
        self.append_turn_with_kind_and_images(session_id, role, content, thinking, model, kind, &[])
    }

    #[allow(clippy::too_many_arguments)]
    pub fn append_turn_with_kind_and_images(
        &self,
        session_id: &str,
        role: &str,
        content: &str,
        thinking: &str,
        model: &str,
        kind: TurnKind,
        images: &[String],
    ) -> Result<TurnRecord> {
        let seq: i64 = self.conn.query_row(
            "SELECT COALESCE(MAX(seq) + 1, 0) FROM turns WHERE session_id = ?1",
            params![session_id],
            |r| r.get(0),
        )?;
        let rec = TurnRecord {
            id: Uuid::new_v4().to_string(),
            session_id: session_id.to_string(),
            seq,
            role: role.to_string(),
            content: content.to_string(),
            thinking: thinking.to_string(),
            model: model.to_string(),
            kind,
            images: images.to_vec(),
            created_at: Utc::now().to_rfc3339(),
        };
        let images_json = if rec.images.is_empty() {
            "[]".to_string()
        } else {
            serde_json::to_string(&rec.images).unwrap_or_else(|_| "[]".to_string())
        };
        self.conn.execute(
            "INSERT INTO turns (id, session_id, seq, role, content, thinking, model, kind, images_json, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                rec.id,
                rec.session_id,
                rec.seq,
                rec.role,
                rec.content,
                rec.thinking,
                rec.model,
                rec.kind.as_str(),
                images_json,
                rec.created_at,
            ],
        )?;
        if rec.role != "error" {
            self.conn.execute(
                "INSERT INTO turns_fts (turn_id, session_id, content, thinking) VALUES (?1, ?2, ?3, ?4)",
                params![rec.id, rec.session_id, rec.content, rec.thinking],
            )?;
        }
        self.conn.execute(
            "UPDATE sessions SET updated_at = ?1 WHERE id = ?2",
            params![rec.created_at, session_id],
        )?;
        Ok(rec)
    }

    pub fn update_turn_content(&self, turn_id: &str, new_content: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE turns SET content = ?1 WHERE id = ?2",
            params![new_content, turn_id],
        )?;
        self.conn.execute(
            "UPDATE turns_fts SET content = ?1 WHERE turn_id = ?2",
            params![new_content, turn_id],
        )?;
        Ok(())
    }

    /// Deletes a specific user entry (`turn_id`) and ALL immediately following chained assistant /
    /// error replies (such as a `/draw-image` prompt card + its ComfyUI image turn), or deletes a single
    /// standalone/orphaned assistant turn directly, preserving all earlier and later entries.
    pub fn delete_entry_by_user_turn_id(
        &self,
        session_id: &str,
        user_turn_id: &str,
    ) -> Result<usize> {
        let turns = self.list_turns(session_id)?;
        let Some(idx) = turns.iter().position(|t| t.id == user_turn_id) else {
            return Ok(0);
        };
        let mut to_delete = vec![turns[idx].id.clone()];
        if turns[idx].role == "user" {
            let mut j = idx + 1;
            while j < turns.len() && matches!(turns[j].role.as_str(), "assistant" | "error") {
                to_delete.push(turns[j].id.clone());
                j += 1;
            }
        }
        let count = to_delete.len();
        for tid in to_delete {
            self.conn
                .execute("DELETE FROM turns_fts WHERE turn_id = ?1", params![tid])?;
            self.conn
                .execute("DELETE FROM turns WHERE id = ?1", params![tid])?;
        }
        self.conn.execute(
            "UPDATE sessions SET updated_at = ?1 WHERE id = ?2",
            params![Utc::now().to_rfc3339(), session_id],
        )?;
        Ok(count)
    }

    /// Replaces the assistant reply immediately following `user_turn_id` in place (preserving
    /// subsequent turns in the session), or inserts one right after `user_turn_id` if none existed.
    pub fn replace_assistant_reply_for_user_turn(
        &self,
        session_id: &str,
        user_turn_id: &str,
        new_content: &str,
        new_thinking: &str,
        model: &str,
    ) -> Result<TurnRecord> {
        let kind = TurnKind::infer_default("assistant", model);
        self.replace_assistant_reply_for_user_turn_with_kind(
            session_id,
            user_turn_id,
            new_content,
            new_thinking,
            model,
            kind,
        )
    }

    pub fn replace_assistant_reply_for_user_turn_with_kind(
        &self,
        session_id: &str,
        user_turn_id: &str,
        new_content: &str,
        new_thinking: &str,
        model: &str,
        kind: TurnKind,
    ) -> Result<TurnRecord> {
        let turns = self.list_turns(session_id)?;
        let idx = turns
            .iter()
            .position(|t| t.id == user_turn_id)
            .ok_or_else(|| anyhow!("user turn '{user_turn_id}' not found"))?;
        let now = Utc::now().to_rfc3339();

        if idx + 1 < turns.len() && matches!(turns[idx + 1].role.as_str(), "assistant" | "error") {
            let mut reply = turns[idx + 1].clone();
            let was_error = reply.role == "error";
            self.conn.execute(
                "UPDATE turns SET role = 'assistant', content = ?1, thinking = ?2, model = ?3, kind = ?4, created_at = ?5 WHERE id = ?6",
                params![new_content, new_thinking, model, kind.as_str(), now, reply.id],
            )?;
            if was_error {
                self.conn.execute(
                    "DELETE FROM turns_fts WHERE turn_id = ?1",
                    params![reply.id],
                )?;
                self.conn.execute(
                    "INSERT INTO turns_fts (turn_id, session_id, content, thinking) VALUES (?1, ?2, ?3, ?4)",
                    params![reply.id, session_id, new_content, new_thinking],
                )?;
            } else {
                self.conn.execute(
                    "UPDATE turns_fts SET content = ?1, thinking = ?2 WHERE turn_id = ?3",
                    params![new_content, new_thinking, reply.id],
                )?;
            }
            self.conn.execute(
                "UPDATE sessions SET updated_at = ?1 WHERE id = ?2",
                params![now, session_id],
            )?;
            reply.role = "assistant".to_string();
            reply.content = new_content.to_string();
            reply.thinking = new_thinking.to_string();
            reply.model = model.to_string();
            reply.kind = kind;
            reply.created_at = now;
            return Ok(reply);
        }

        // No paired assistant reply yet — shift later turns by +1 and insert immediately after user_turn
        let insert_seq = turns[idx].seq + 1;
        self.conn.execute(
            "UPDATE turns SET seq = seq + 1 WHERE session_id = ?1 AND seq >= ?2",
            params![session_id, insert_seq],
        )?;
        let turn = TurnRecord {
            id: Uuid::new_v4().to_string(),
            session_id: session_id.to_string(),
            seq: insert_seq,
            role: "assistant".to_string(),
            content: new_content.to_string(),
            thinking: new_thinking.to_string(),
            model: model.to_string(),
            kind,
            images: Vec::new(),
            created_at: now.clone(),
        };
        self.conn.execute(
            "INSERT INTO turns (id, session_id, seq, role, content, thinking, model, kind, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                turn.id,
                turn.session_id,
                turn.seq,
                turn.role,
                turn.content,
                turn.thinking,
                turn.model,
                turn.kind.as_str(),
                turn.created_at,
            ],
        )?;
        self.conn.execute(
            "INSERT INTO turns_fts (turn_id, session_id, content, thinking) VALUES (?1, ?2, ?3, ?4)",
            params![turn.id, turn.session_id, turn.content, turn.thinking],
        )?;
        self.conn.execute(
            "UPDATE sessions SET updated_at = ?1 WHERE id = ?2",
            params![now, session_id],
        )?;
        Ok(turn)
    }

    /// Records a visual-only `role = "error"` failure note right after `user_turn_id` in place
    /// (replacing any existing paired reply/error and excluding it from FTS5 and LLM context).
    pub fn replace_error_note_for_user_turn(
        &self,
        session_id: &str,
        user_turn_id: &str,
        error_note: &str,
        model: &str,
    ) -> Result<TurnRecord> {
        let turns = self.list_turns(session_id)?;
        let idx = turns
            .iter()
            .position(|t| t.id == user_turn_id)
            .ok_or_else(|| anyhow!("user turn '{user_turn_id}' not found"))?;
        let now = Utc::now().to_rfc3339();

        if idx + 1 < turns.len() && matches!(turns[idx + 1].role.as_str(), "assistant" | "error") {
            let mut reply = turns[idx + 1].clone();
            self.conn.execute(
                "UPDATE turns SET role = 'error', content = ?1, thinking = '', model = ?2, kind = 'error', created_at = ?3 WHERE id = ?4",
                params![error_note, model, now, reply.id],
            )?;
            self.conn.execute(
                "DELETE FROM turns_fts WHERE turn_id = ?1",
                params![reply.id],
            )?;
            self.conn.execute(
                "UPDATE sessions SET updated_at = ?1 WHERE id = ?2",
                params![now, session_id],
            )?;
            reply.role = "error".to_string();
            reply.content = error_note.to_string();
            reply.thinking.clear();
            reply.model = model.to_string();
            reply.kind = TurnKind::Error;
            reply.created_at = now;
            return Ok(reply);
        }

        let insert_seq = turns[idx].seq + 1;
        self.conn.execute(
            "UPDATE turns SET seq = seq + 1 WHERE session_id = ?1 AND seq >= ?2",
            params![session_id, insert_seq],
        )?;
        let turn = TurnRecord {
            id: Uuid::new_v4().to_string(),
            session_id: session_id.to_string(),
            seq: insert_seq,
            role: "error".to_string(),
            content: error_note.to_string(),
            thinking: String::new(),
            model: model.to_string(),
            kind: TurnKind::Error,
            images: Vec::new(),
            created_at: now.clone(),
        };
        self.conn.execute(
            "INSERT INTO turns (id, session_id, seq, role, content, thinking, model, kind, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                turn.id,
                turn.session_id,
                turn.seq,
                turn.role,
                turn.content,
                turn.thinking,
                turn.model,
                turn.kind.as_str(),
                turn.created_at,
            ],
        )?;
        self.conn.execute(
            "UPDATE sessions SET updated_at = ?1 WHERE id = ?2",
            params![now, session_id],
        )?;
        Ok(turn)
    }

    /// Deletes a single turn (and if it's a user prompt immediately followed by an assistant reply,
    /// removes that paired reply too so chat context stays balanced). Returns number of deleted rows.
    pub fn delete_last_entry_pair(&self, session_id: &str) -> Result<usize> {
        let turns = self.list_turns(session_id)?;
        let Some(last) = turns.last() else {
            return Ok(0);
        };
        let mut to_delete = vec![last.id.clone()];
        if last.role == "assistant"
            && turns.len() >= 2
            && turns[turns.len() - 2].role == "user"
        {
            to_delete.push(turns[turns.len() - 2].id.clone());
        }
        let count = to_delete.len();
        for tid in to_delete {
            self.conn
                .execute("DELETE FROM turns_fts WHERE turn_id = ?1", params![tid])?;
            self.conn
                .execute("DELETE FROM turns WHERE id = ?1", params![tid])?;
        }
        self.conn.execute(
            "UPDATE sessions SET updated_at = ?1 WHERE id = ?2",
            params![Utc::now().to_rfc3339(), session_id],
        )?;
        Ok(count)
    }

    /// Deletes all turns in `session_id` with `seq > after_seq` (used when re-streaming after Alt+E edit).
    pub fn delete_turns_after_seq(&self, session_id: &str, after_seq: i64) -> Result<usize> {
        let mut stmt = self.conn.prepare(
            "SELECT id FROM turns WHERE session_id = ?1 AND seq > ?2",
        )?;
        let ids: Vec<String> = stmt
            .query_map(params![session_id, after_seq], |r| r.get(0))?
            .flatten()
            .collect();
        let count = ids.len();
        for tid in ids {
            self.conn
                .execute("DELETE FROM turns_fts WHERE turn_id = ?1", params![tid])?;
            self.conn
                .execute("DELETE FROM turns WHERE id = ?1", params![tid])?;
        }
        Ok(count)
    }

    /// Replaces all older turns in `session_id` (keeping the latest `keep_recent` messages)
    /// with a single compacted summary turn, re-sequencing cleanly and syncing FTS5.
    /// Returns the number of older messages that were compacted.
    pub fn compact_session_turns(
        &self,
        session_id: &str,
        keep_recent: usize,
        summary_text: &str,
    ) -> Result<usize> {
        let turns = self.list_turns(session_id)?;
        if turns.len() <= keep_recent {
            return Ok(0);
        }
        let split_at = turns.len() - keep_recent;
        let compacted_count = split_at;
        let recent = &turns[split_at..];

        let summary_content = format!(
            "**[Compacted Context Summary — {compacted_count} earlier messages]**\n\n{}",
            summary_text.trim()
        );
        let summary_id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();

        self.conn.execute_batch("BEGIN IMMEDIATE;")?;
        let res = (|| -> Result<()> {
            self.conn.execute(
                "DELETE FROM turns_fts WHERE session_id = ?1",
                params![session_id],
            )?;
            self.conn.execute(
                "DELETE FROM turns WHERE session_id = ?1",
                params![session_id],
            )?;
            self.conn.execute(
                "INSERT INTO turns (id, session_id, seq, role, content, thinking, model, kind, created_at)
                 VALUES (?1, ?2, 0, 'assistant', ?3, '', 'jinrai-compact', 'report', ?4)",
                params![summary_id, session_id, summary_content, now],
            )?;
            self.conn.execute(
                "INSERT INTO turns_fts (turn_id, session_id, content, thinking) VALUES (?1, ?2, ?3, '')",
                params![summary_id, session_id, summary_content],
            )?;
            for (idx, t) in recent.iter().enumerate() {
                let new_seq = (idx + 1) as i64;
                let images_json = if t.images.is_empty() {
                    "[]".to_string()
                } else {
                    serde_json::to_string(&t.images).unwrap_or_else(|_| "[]".to_string())
                };
                self.conn.execute(
                    "INSERT INTO turns (id, session_id, seq, role, content, thinking, model, kind, images_json, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                    params![
                        t.id,
                        session_id,
                        new_seq,
                        t.role,
                        t.content,
                        t.thinking,
                        t.model,
                        t.kind.as_str(),
                        images_json,
                        t.created_at,
                    ],
                )?;
                self.conn.execute(
                    "INSERT INTO turns_fts (turn_id, session_id, content, thinking) VALUES (?1, ?2, ?3, ?4)",
                    params![t.id, session_id, t.content, t.thinking],
                )?;
            }
            self.conn.execute(
                "UPDATE sessions SET updated_at = ?1 WHERE id = ?2",
                params![now, session_id],
            )?;
            Ok(())
        })();

        match res {
            Ok(()) => {
                self.conn.execute_batch("COMMIT;")?;
                Ok(compacted_count)
            }
            Err(err) => {
                let _ = self.conn.execute_batch("ROLLBACK;");
                Err(err)
            }
        }
    }

    pub fn search_global(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>> {
        self.search_global_sorted(query, limit, false)
    }

    pub fn search_global_sorted(
        &self,
        query: &str,
        limit: usize,
        newest_first: bool,
    ) -> Result<Vec<SearchHit>> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        // Quote bare tokens for safe FTS5 prefix search
        let fts_query = q
            .split_whitespace()
            .map(|tok| format!("\"{}\"*", tok.replace('"', "")))
            .collect::<Vec<_>>()
            .join(" ");
        let sql = if newest_first {
            "SELECT s.id, s.name, t.id, t.role, t.model,
                    snippet(turns_fts, -1, char(1), char(2), '…', 20),
                    t.created_at
             FROM turns_fts
             JOIN turns t ON t.id = turns_fts.turn_id
             JOIN sessions s ON s.id = turns_fts.session_id
             WHERE turns_fts MATCH ?1
             ORDER BY t.created_at DESC, rank
             LIMIT ?2"
        } else {
            "SELECT s.id, s.name, t.id, t.role, t.model,
                    snippet(turns_fts, -1, char(1), char(2), '…', 20),
                    t.created_at
             FROM turns_fts
             JOIN turns t ON t.id = turns_fts.turn_id
             JOIN sessions s ON s.id = turns_fts.session_id
             WHERE turns_fts MATCH ?1
             ORDER BY rank
             LIMIT ?2"
        };
        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map(params![fts_query, limit as i64], |r| {
            Ok(SearchHit {
                session_id: r.get(0)?,
                session_name: r.get(1)?,
                turn_id: r.get(2)?,
                role: r.get(3)?,
                model: r.get(4)?,
                snippet: r.get(5)?,
                created_at: r.get(6)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn list_workspace_file_stamps(
        &self,
        workspace_root: &str,
    ) -> Result<HashMap<String, FileStatStamp>> {
        let mut stmt = self.conn.prepare(
            "SELECT rel_path, mtime_ns, size_bytes
             FROM workspace_files_meta
             WHERE workspace_root = ?1",
        )?;
        let rows = stmt.query_map(params![workspace_root], |r| {
            Ok((
                r.get::<_, String>(0)?,
                FileStatStamp {
                    mtime_ns: r.get(1)?,
                    size_bytes: r.get::<_, i64>(2)?.max(0) as u64,
                },
            ))
        })?;
        let mut out = HashMap::new();
        for r in rows {
            let (k, v) = r?;
            out.insert(k, v);
        }
        Ok(out)
    }

    pub fn delete_workspace_file_chunks(
        &self,
        workspace_root: &str,
        rel_path: &str,
    ) -> Result<()> {
        self.conn.execute(
            "DELETE FROM workspace_chunk_embeddings
             WHERE workspace_root = ?1 AND chunk_id IN (
                 SELECT id FROM workspace_chunks WHERE workspace_root = ?1 AND rel_path = ?2
             )",
            params![workspace_root, rel_path],
        )?;
        let deleted_fts = self.conn.execute(
            "DELETE FROM workspace_chunks_fts
             WHERE rowid IN (
                 SELECT id FROM workspace_chunks WHERE workspace_root = ?1 AND rel_path = ?2
             )",
            params![workspace_root, rel_path],
        )?;
        if deleted_fts == 0 {
            self.conn.execute(
                "DELETE FROM workspace_chunks_fts
                 WHERE workspace_root = ?1 AND chunk_id IN (
                     SELECT id FROM workspace_chunks WHERE workspace_root = ?1 AND rel_path = ?2
                 )",
                params![workspace_root, rel_path],
            )?;
        }
        self.conn.execute(
            "DELETE FROM workspace_chunks WHERE workspace_root = ?1 AND rel_path = ?2",
            params![workspace_root, rel_path],
        )?;
        self.conn.execute(
            "DELETE FROM workspace_files_meta WHERE workspace_root = ?1 AND rel_path = ?2",
            params![workspace_root, rel_path],
        )?;
        Ok(())
    }

    pub fn replace_workspace_file_chunks(
        &self,
        workspace_root: &str,
        rel_path: &str,
        stamp: FileStatStamp,
        chunks: &[WorkspaceChunk],
    ) -> Result<usize> {
        let now = Utc::now().to_rfc3339();
        self.conn.execute_batch("BEGIN IMMEDIATE;")?;
        let res = (|| -> Result<usize> {
            self.conn.execute(
                "DELETE FROM workspace_chunk_embeddings
                 WHERE workspace_root = ?1 AND chunk_id IN (
                     SELECT id FROM workspace_chunks WHERE workspace_root = ?1 AND rel_path = ?2
                 )",
                params![workspace_root, rel_path],
            )?;
            let deleted_fts = self.conn.execute(
                "DELETE FROM workspace_chunks_fts
                 WHERE rowid IN (
                     SELECT id FROM workspace_chunks WHERE workspace_root = ?1 AND rel_path = ?2
                 )",
                params![workspace_root, rel_path],
            )?;
            if deleted_fts == 0 {
                self.conn.execute(
                    "DELETE FROM workspace_chunks_fts
                     WHERE workspace_root = ?1 AND chunk_id IN (
                         SELECT id FROM workspace_chunks WHERE workspace_root = ?1 AND rel_path = ?2
                     )",
                    params![workspace_root, rel_path],
                )?;
            }
            self.conn.execute(
                "DELETE FROM workspace_chunks WHERE workspace_root = ?1 AND rel_path = ?2",
                params![workspace_root, rel_path],
            )?;
            let mut written = 0usize;
            for ch in chunks {
                self.conn.execute(
                    "INSERT INTO workspace_chunks (workspace_root, rel_path, node_addr, title, body, est_tokens)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        workspace_root,
                        ch.rel_path,
                        ch.node_addr,
                        ch.title,
                        ch.body,
                        ch.est_tokens as i64,
                    ],
                )?;
                let chunk_id = self.conn.last_insert_rowid();
                self.conn.execute(
                    "INSERT INTO workspace_chunks_fts (rowid, chunk_id, workspace_root, rel_path, node_addr, title, body)
                     VALUES (?1, ?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        chunk_id,
                        workspace_root,
                        ch.rel_path,
                        ch.node_addr,
                        ch.title,
                        ch.body,
                    ],
                )?;
                written += 1;
            }
            self.conn.execute(
                "INSERT INTO workspace_files_meta (workspace_root, rel_path, mtime_ns, size_bytes, indexed_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(workspace_root, rel_path) DO UPDATE SET
                   mtime_ns = excluded.mtime_ns,
                   size_bytes = excluded.size_bytes,
                   indexed_at = excluded.indexed_at",
                params![
                    workspace_root,
                    rel_path,
                    stamp.mtime_ns,
                    stamp.size_bytes as i64,
                    now,
                ],
            )?;
            Ok(written)
        })();
        match res {
            Ok(w) => {
                self.conn.execute_batch("COMMIT;")?;
                Ok(w)
            }
            Err(err) => {
                let _ = self.conn.execute_batch("ROLLBACK;");
                Err(err)
            }
        }
    }

    /// Incrementally synchronizes the SQLite FTS5 workspace index for `root`.
    /// Unchanged files (matching `mtime_ns` + `size_bytes`) are skipped in `<5 ms`.
    pub fn sync_workspace_index(&self, root: &Path) -> Result<WorkspaceIndexReport> {
        let canon = root
            .canonicalize()
            .unwrap_or_else(|_| root.to_path_buf());
        let ws_key = canon.to_string_lossy().to_string();
        let curr_stamps = scan_workspace_file_stamps(&canon, 400);
        let prev_stamps = self.list_workspace_file_stamps(&ws_key)?;
        let diff = diff_workspace_stamps(&prev_stamps, &curr_stamps);

        let mut report = WorkspaceIndexReport {
            scanned: curr_stamps.len(),
            reindexed: 0,
            removed: 0,
            chunks_written: 0,
        };
        for rel in &diff.removed {
            let _ = self.delete_workspace_file_chunks(&ws_key, rel);
            report.removed += 1;
        }
        for rel in diff.added.iter().chain(diff.modified.iter()) {
            let Some(&stamp) = curr_stamps.get(rel) else {
                continue;
            };
            if let Ok(chunks) = extract_file_chunks(&canon, rel) {
                let written = self.replace_workspace_file_chunks(&ws_key, rel, stamp, &chunks)?;
                report.reindexed += 1;
                report.chunks_written += written;
            }
        }
        Ok(report)
    }

    /// Runs a BM25-ranked SQLite FTS5 query across all indexed chunks in `root`,
    /// returning exact canonical `rel_path` + `node_addr` jump targets, highlighted snippets,
    /// and file last-modified timestamps (`mtime_ns`).
    pub fn search_workspace(
        &self,
        root: &Path,
        query: &str,
        limit: usize,
    ) -> Result<Vec<WorkspaceSearchHit>> {
        self.search_workspace_sorted(root, query, limit, false)
    }

    pub fn search_workspace_sorted(
        &self,
        root: &Path,
        query: &str,
        limit: usize,
        newest_first: bool,
    ) -> Result<Vec<WorkspaceSearchHit>> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let canon = root
            .canonicalize()
            .unwrap_or_else(|_| root.to_path_buf());
        let ws_key = canon.to_string_lossy().to_string();
        let fts_query = q
            .split_whitespace()
            .map(|tok| format!("\"{}\"*", tok.replace('"', "")))
            .collect::<Vec<_>>()
            .join(" ");
        if fts_query.is_empty() {
            return Ok(Vec::new());
        }
        let sql = if newest_first {
            "SELECT c.rel_path, c.node_addr, c.title,
                    snippet(workspace_chunks_fts, 5, char(1), char(2), '…', 20),
                    c.est_tokens,
                    COALESCE(m.mtime_ns, 0)
             FROM workspace_chunks_fts
             JOIN workspace_chunks c ON c.id = workspace_chunks_fts.chunk_id
             LEFT JOIN workspace_files_meta m
               ON m.workspace_root = c.workspace_root AND m.rel_path = c.rel_path
             WHERE workspace_chunks_fts.workspace_root = ?1
               AND workspace_chunks_fts MATCH ?2
             ORDER BY COALESCE(m.mtime_ns, 0) DESC, rank
             LIMIT ?3"
        } else {
            "SELECT c.rel_path, c.node_addr, c.title,
                    snippet(workspace_chunks_fts, 5, char(1), char(2), '…', 20),
                    c.est_tokens,
                    COALESCE(m.mtime_ns, 0)
             FROM workspace_chunks_fts
             JOIN workspace_chunks c ON c.id = workspace_chunks_fts.chunk_id
             LEFT JOIN workspace_files_meta m
               ON m.workspace_root = c.workspace_root AND m.rel_path = c.rel_path
             WHERE workspace_chunks_fts.workspace_root = ?1
               AND workspace_chunks_fts MATCH ?2
             ORDER BY rank
             LIMIT ?3"
        };
        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map(params![ws_key, fts_query, limit as i64], |r| {
            Ok(WorkspaceSearchHit {
                rel_path: r.get(0)?,
                node_addr: r.get(1)?,
                title: r.get(2)?,
                snippet: r.get(3)?,
                est_tokens: r.get::<_, i64>(4)?.max(0) as usize,
                mtime_ns: r.get::<_, i64>(5)?.max(0) as u64,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    // ── Phase 1.1B: Cached Workspace Semantic Embeddings (Opt-In Concept Search) ──

    /// Lists up to `limit` chunks in `root` missing a cached semantic embedding for `model_key`,
    /// returning `(chunk_id, rel_path, title, text_for_embedding)`.
    pub fn list_unembedded_workspace_chunks(
        &self,
        root: &Path,
        model_key: &str,
        limit: usize,
    ) -> Result<Vec<(i64, String, String, String)>> {
        if limit == 0 || model_key.trim().is_empty() {
            return Ok(Vec::new());
        }
        let canon = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        let ws_key = canon.to_string_lossy().to_string();
        let mut stmt = self.conn.prepare(
            "SELECT c.id, c.rel_path, c.title, c.body
             FROM workspace_chunks c
             LEFT JOIN workspace_chunk_embeddings e
               ON e.chunk_id = c.id AND e.model_key = ?2
             WHERE c.workspace_root = ?1
               AND e.chunk_id IS NULL
             ORDER BY c.id ASC
             LIMIT ?3",
        )?;
        let rows = stmt.query_map(params![ws_key, model_key, limit as i64], |r| {
            let id: i64 = r.get(0)?;
            let rel: String = r.get(1)?;
            let title: String = r.get(2)?;
            let body: String = r.get(3)?;
            let combined = if title.trim().is_empty() {
                format!("{rel}\n{}", body.chars().take(1200).collect::<String>())
            } else {
                format!(
                    "{rel} — {title}\n{}",
                    body.chars().take(1200).collect::<String>()
                )
            };
            Ok((id, rel, title, combined))
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Persists a batch of quantized `q8` workspace chunk embeddings for `(root, model_key)`.
    pub fn upsert_workspace_chunk_embeddings(
        &self,
        root: &Path,
        model_key: &str,
        dim: usize,
        entries: &[(i64, Vec<u8>)],
    ) -> Result<usize> {
        if entries.is_empty() || dim == 0 || model_key.trim().is_empty() {
            return Ok(0);
        }
        let canon = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        let ws_key = canon.to_string_lossy().to_string();
        let now = Utc::now().to_rfc3339();
        self.conn.execute_batch("BEGIN IMMEDIATE;")?;
        let res = (|| -> Result<usize> {
            let mut stmt = self.conn.prepare(
                "INSERT INTO workspace_chunk_embeddings (chunk_id, workspace_root, model_key, dim, vec_q8, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(chunk_id, model_key) DO UPDATE SET
                   workspace_root = excluded.workspace_root,
                   dim = excluded.dim,
                   vec_q8 = excluded.vec_q8,
                   updated_at = excluded.updated_at",
            )?;
            let mut written = 0usize;
            for (chunk_id, vec_q8) in entries {
                stmt.execute(params![
                    chunk_id,
                    ws_key,
                    model_key,
                    dim as i64,
                    vec_q8,
                    now
                ])?;
                written += 1;
            }
            Ok(written)
        })();
        match res {
            Ok(w) => {
                self.conn.execute_batch("COMMIT;")?;
                Ok(w)
            }
            Err(err) => {
                let _ = self.conn.execute_batch("ROLLBACK;");
                Err(err)
            }
        }
    }

    /// Returns `(embedded_chunks_for_model, total_chunks)` for `root`.
    pub fn workspace_embedding_stats(&self, root: &Path, model_key: &str) -> Result<(usize, usize)> {
        let canon = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        let ws_key = canon.to_string_lossy().to_string();
        let total: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM workspace_chunks WHERE workspace_root = ?1",
            params![&ws_key],
            |r| r.get(0),
        )?;
        let embedded: i64 = if model_key.trim().is_empty() {
            0
        } else {
            self.conn.query_row(
                "SELECT COUNT(*)
                 FROM workspace_chunk_embeddings e
                 JOIN workspace_chunks c ON c.id = e.chunk_id
                 WHERE e.workspace_root = ?1 AND e.model_key = ?2",
                params![&ws_key, model_key],
                |r| r.get(0),
            )?
        };
        Ok((embedded.max(0) as usize, total.max(0) as usize))
    }

    /// Clears all cached semantic embeddings for `root`.
    pub fn clear_workspace_embeddings(&self, root: &Path) -> Result<usize> {
        let canon = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        let ws_key = canon.to_string_lossy().to_string();
        let n = self.conn.execute(
            "DELETE FROM workspace_chunk_embeddings WHERE workspace_root = ?1",
            params![ws_key],
        )?;
        Ok(n)
    }

    /// Clears cached semantic embeddings for a single `(root, model_key)` without disturbing
    /// other cached local models.
    pub fn clear_workspace_embeddings_for_model(
        &self,
        root: &Path,
        model_key: &str,
    ) -> Result<usize> {
        if model_key.trim().is_empty() {
            return Ok(0);
        }
        let canon = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        let ws_key = canon.to_string_lossy().to_string();
        let n = self.conn.execute(
            "DELETE FROM workspace_chunk_embeddings WHERE workspace_root = ?1 AND model_key = ?2",
            params![ws_key, model_key],
        )?;
        Ok(n)
    }

    /// Loads all cached workspace chunk embeddings for `(root, model_key)` in one shot to hydrate
    /// the hot contiguous RAM vector slab (`< 0.5 ms` cosine scan).
    /// Returns `(chunk_id, WorkspaceSearchHit, embed_text, vec_q8)`.
    pub fn load_all_workspace_embeddings(
        &self,
        root: &Path,
        model_key: &str,
    ) -> Result<Vec<(i64, WorkspaceSearchHit, String, Vec<u8>)>> {
        if model_key.trim().is_empty() {
            return Ok(Vec::new());
        }
        let canon = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        let ws_key = canon.to_string_lossy().to_string();
        let mut stmt = self.conn.prepare(
            "SELECT c.id, c.rel_path, c.node_addr, c.title, c.body, c.est_tokens,
                    COALESCE(m.mtime_ns, 0), e.vec_q8
             FROM workspace_chunk_embeddings e
             JOIN workspace_chunks c ON c.id = e.chunk_id
             LEFT JOIN workspace_files_meta m
               ON m.workspace_root = c.workspace_root AND m.rel_path = c.rel_path
             WHERE e.workspace_root = ?1 AND e.model_key = ?2",
        )?;
        let rows = stmt.query_map(params![ws_key, model_key], |r| {
            let chunk_id: i64 = r.get(0)?;
            let rel_path: String = r.get(1)?;
            let node_addr: String = r.get(2)?;
            let title: String = r.get(3)?;
            let body: String = r.get(4)?;
            let est_tokens: usize = r.get::<_, i64>(5)?.max(0) as usize;
            let mtime_ns: u64 = r.get::<_, i64>(6)?.max(0) as u64;
            let vec_q8: Vec<u8> = r.get(7)?;
            let embed_text = if title.trim().is_empty() {
                format!("{rel_path}\n{}", body.chars().take(1200).collect::<String>())
            } else {
                format!(
                    "{rel_path} — {title}\n{}",
                    body.chars().take(1200).collect::<String>()
                )
            };
            let compact_body: String = body
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(160)
                .collect();
            let snippet = if compact_body.is_empty() {
                title.clone()
            } else if compact_body.len() >= 158 {
                format!("{compact_body}…")
            } else {
                compact_body
            };
            Ok((
                chunk_id,
                WorkspaceSearchHit {
                    rel_path,
                    node_addr,
                    title,
                    snippet,
                    est_tokens,
                    mtime_ns,
                },
                embed_text,
                vec_q8,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Fetches cached `vec_q8` blobs for a specific set of `chunk_ids` under `(root, model_key)`.
    /// Used by Hybrid Cascade Stage 2 (`bge-small-en-v1.5`) to reuse previously reranked chunks.
    pub fn fetch_workspace_embeddings_map(
        &self,
        root: &Path,
        model_key: &str,
        chunk_ids: &[i64],
    ) -> Result<std::collections::HashMap<i64, Vec<u8>>> {
        let mut out = std::collections::HashMap::new();
        if model_key.trim().is_empty() || chunk_ids.is_empty() {
            return Ok(out);
        }
        let canon = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        let ws_key = canon.to_string_lossy().to_string();
        let mut stmt = self.conn.prepare_cached(
            "SELECT vec_q8 FROM workspace_chunk_embeddings
             WHERE chunk_id = ?1 AND workspace_root = ?2 AND model_key = ?3",
        )?;
        for &cid in chunk_ids {
            if let Ok(vec_q8) = stmt.query_row(params![cid, &ws_key, model_key], |r| {
                r.get::<_, Vec<u8>>(0)
            }) {
                out.insert(cid, vec_q8);
            }
        }
        Ok(out)
    }

    /// Runs a fast integer-cosine semantic search over cached `workspace_chunk_embeddings`
    /// for `(root, model_key)`, returning `(WorkspaceSearchHit, similarity_score)` pairs sorted
    /// descending by similarity.
    pub fn search_workspace_semantic(
        &self,
        root: &Path,
        model_key: &str,
        query_q8: &[u8],
        min_score: f32,
        limit: usize,
    ) -> Result<Vec<(WorkspaceSearchHit, f32)>> {
        if query_q8.is_empty() || limit == 0 || model_key.trim().is_empty() {
            return Ok(Vec::new());
        }
        let canon = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        let ws_key = canon.to_string_lossy().to_string();
        let mut stmt = self.conn.prepare(
            "SELECT c.rel_path, c.node_addr, c.title, c.body, c.est_tokens,
                    COALESCE(m.mtime_ns, 0), e.vec_q8
             FROM workspace_chunk_embeddings e
             JOIN workspace_chunks c ON c.id = e.chunk_id
             LEFT JOIN workspace_files_meta m
               ON m.workspace_root = c.workspace_root AND m.rel_path = c.rel_path
             WHERE e.workspace_root = ?1 AND e.model_key = ?2",
        )?;
        let rows = stmt.query_map(params![ws_key, model_key], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, i64>(4)?.max(0) as usize,
                r.get::<_, i64>(5)?.max(0) as u64,
                r.get::<_, Vec<u8>>(6)?,
            ))
        })?;
        let mut scored: Vec<(f32, WorkspaceSearchHit)> = Vec::new();
        for row in rows {
            let (rel_path, node_addr, title, body, est_tokens, mtime_ns, vec_q8) = row?;
            let sim = crate::embeddings::cosine_similarity_q8(query_q8, &vec_q8);
            if sim < min_score {
                continue;
            }
            let compact_body: String = body
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(160)
                .collect();
            let snippet = if compact_body.is_empty() {
                title.clone()
            } else if compact_body.len() >= 158 {
                format!("{compact_body}…")
            } else {
                compact_body
            };
            scored.push((
                sim,
                WorkspaceSearchHit {
                    rel_path,
                    node_addr,
                    title,
                    snippet,
                    est_tokens,
                    mtime_ns,
                },
            ));
        }
        scored.sort_by(|a, b| {
            b.0.partial_cmp(&a.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.1.rel_path.cmp(&b.1.rel_path))
        });
        Ok(scored
            .into_iter()
            .take(limit)
            .map(|(s, h)| (h, s))
            .collect())
    }

    // ── Phase 30B: Local Writing Voice Fingerprint & Personal Typo Analytics (#14) ──

    /// Records a user-accepted spelling, autocorrect, or confusable replacement (`from_word -> to_word`)
    /// and returns the updated lifetime count for that pair.
    pub fn record_typo_pair(&self, from_word: &str, to_word: &str) -> Result<usize> {
        let from = from_word.trim().to_ascii_lowercase();
        let to = to_word.trim().to_ascii_lowercase();
        if from.is_empty() || to.is_empty() || from == to {
            return Ok(0);
        }
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO writing_typo_pairs (from_word, to_word, count, last_seen)
             VALUES (?1, ?2, 1, ?3)
             ON CONFLICT(from_word, to_word)
             DO UPDATE SET count = count + 1, last_seen = excluded.last_seen",
            params![from, to, now],
        )?;
        let count: i64 = self.conn.query_row(
            "SELECT count FROM writing_typo_pairs WHERE from_word = ?1 AND to_word = ?2",
            params![from, to],
            |r| r.get(0),
        )?;
        Ok(count.max(0) as usize)
    }

    /// Returns the user's highest-count personal correction for `word` (used to promote personal
    /// typo pairs to suggestion #1 in spellcheck menus).
    pub fn preferred_typo_correction(&self, word: &str) -> Result<Option<String>> {
        let low = word.trim().to_ascii_lowercase();
        if low.is_empty() {
            return Ok(None);
        }
        let res = self
            .conn
            .query_row(
                "SELECT to_word FROM writing_typo_pairs
                 WHERE from_word = ?1
                 ORDER BY count DESC, last_seen DESC
                 LIMIT 1",
                params![low],
                |r| r.get::<_, String>(0),
            )
            .optional()?;
        Ok(res)
    }

    /// Loads all personal typo pairs `(from_word -> (best_to_word, count))` ordered by frequency
    /// so spellcheck menus can promote `count >= 1` to #1 and safe auto-correct can graduate `count >= 3`.
    pub fn load_typo_pair_map(&self) -> Result<HashMap<String, (String, usize)>> {
        let mut stmt = self.conn.prepare(
            "SELECT from_word, to_word, count
             FROM writing_typo_pairs
             ORDER BY count DESC, last_seen DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?.max(0) as usize,
            ))
        })?;
        let mut map = HashMap::new();
        for row in rows {
            let (from, to, cnt) = row?;
            map.entry(from).or_insert((to, cnt));
        }
        Ok(map)
    }

    /// Loads high-confidence learned personal typo pairs (`count >= min_count`) for safe auto-correct (#17).
    pub fn load_learned_autocorrect_pairs(
        &self,
        min_count: usize,
    ) -> Result<HashMap<String, String>> {
        let mut stmt = self.conn.prepare(
            "SELECT from_word, to_word, count
             FROM writing_typo_pairs
             WHERE count >= ?1
             ORDER BY count DESC, last_seen DESC",
        )?;
        let rows = stmt.query_map(params![min_count as i64], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        let mut map = HashMap::new();
        for row in rows {
            let (from, to) = row?;
            map.entry(from).or_insert(to);
        }
        Ok(map)
    }

    /// Records a grammar rule mute/dismissal and returns its cumulative count.
    pub fn record_rule_dismissal(&self, rule_name: &str) -> Result<usize> {
        let rule = rule_name.trim();
        if rule.is_empty() {
            return Ok(0);
        }
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO writing_rule_dismissals (rule_name, count, last_seen)
             VALUES (?1, 1, ?2)
             ON CONFLICT(rule_name)
             DO UPDATE SET count = count + 1, last_seen = excluded.last_seen",
            params![rule, now],
        )?;
        let count: i64 = self.conn.query_row(
            "SELECT count FROM writing_rule_dismissals WHERE rule_name = ?1",
            params![rule],
            |r| r.get(0),
        )?;
        Ok(count.max(0) as usize)
    }

    /// Updates local word/sentence cadence baseline and crutch-word counts from a prompt or saved doc.
    pub fn record_voice_sample(&self, text: &str) -> Result<()> {
        let (words, sentences, crutches) = crate::editorial::scan_crutch_words_and_cadence(text);
        if words == 0 {
            return Ok(());
        }
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO writing_voice_stats (id, total_words, total_sentences, prompts_analyzed, updated_at)
             VALUES (1, ?1, ?2, 1, ?3)
             ON CONFLICT(id) DO UPDATE SET
               total_words = total_words + excluded.total_words,
               total_sentences = total_sentences + excluded.total_sentences,
               prompts_analyzed = prompts_analyzed + 1,
               updated_at = excluded.updated_at",
            params![words as i64, sentences as i64, now],
        )?;
        for (word, cnt) in crutches {
            self.conn.execute(
                "INSERT INTO writing_crutch_counts (word, count, last_seen)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(word) DO UPDATE SET
                   count = count + excluded.count,
                   last_seen = excluded.last_seen",
                params![word, cnt as i64, now],
            )?;
        }
        Ok(())
    }

    /// Loads the local Writing Voice Fingerprint & Personal Analytics snapshot.
    pub fn load_writing_voice_snapshot(&self) -> Result<crate::editorial::WritingVoiceSnapshot> {
        let mut snap = crate::editorial::WritingVoiceSnapshot::default();
        if let Some((w, s, p)) = self
            .conn
            .query_row(
                "SELECT total_words, total_sentences, prompts_analyzed FROM writing_voice_stats WHERE id = 1",
                [],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?.max(0) as usize,
                        r.get::<_, i64>(1)?.max(0) as usize,
                        r.get::<_, i64>(2)?.max(0) as usize,
                    ))
                },
            )
            .optional()?
        {
            snap.total_words = w;
            snap.total_sentences = s;
            snap.prompts_analyzed = p;
        }
        {
            let mut stmt = self.conn.prepare(
                "SELECT from_word, to_word, count FROM writing_typo_pairs
                 ORDER BY count DESC, last_seen DESC LIMIT 12",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok(crate::editorial::TypoPairStat {
                    from_word: r.get(0)?,
                    to_word: r.get(1)?,
                    count: r.get::<_, i64>(2)?.max(0) as usize,
                })
            })?;
            for r in rows {
                snap.top_typos.push(r?);
            }
        }
        {
            let mut stmt = self.conn.prepare(
                "SELECT word, count FROM writing_crutch_counts
                 ORDER BY count DESC, word ASC LIMIT 12",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok(crate::editorial::CrutchWordStat {
                    word: r.get(0)?,
                    count: r.get::<_, i64>(1)?.max(0) as usize,
                })
            })?;
            for r in rows {
                snap.top_crutches.push(r?);
            }
        }
        {
            let mut stmt = self.conn.prepare(
                "SELECT rule_name, count FROM writing_rule_dismissals
                 ORDER BY count DESC, last_seen DESC LIMIT 10",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok(crate::editorial::RuleDismissalStat {
                    rule_name: r.get(0)?,
                    count: r.get::<_, i64>(1)?.max(0) as usize,
                })
            })?;
            for r in rows {
                snap.top_dismissed_rules.push(r?);
            }
        }
        Ok(snap)
    }

    /// Clears all local writing analytics tables (typo pairs, crutch counts, dismissals, voice baseline).
    pub fn reset_writing_analytics(&self) -> Result<()> {
        self.conn.execute_batch(
            "DELETE FROM writing_typo_pairs;
             DELETE FROM writing_rule_dismissals;
             DELETE FROM writing_crutch_counts;
             DELETE FROM writing_voice_stats;",
        )?;
        Ok(())
    }

    /// Syncs Jinrai's compiled App Capability & Playbook catalog into SQLite FTS5 (`app_guide_fts`).
    /// Uses `fingerprint` to skip work in 0 ms when the catalog has not changed since the last build.
    pub fn sync_app_guide_index(
        &self,
        fingerprint: &str,
        entries: &[crate::guide::GuideIndexEntry],
    ) -> Result<bool> {
        let existing: Option<String> = self
            .conn
            .query_row(
                "SELECT val FROM app_guide_meta WHERE key = 'fingerprint'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        if existing.as_deref() == Some(fingerprint) {
            return Ok(false);
        }

        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM app_guide_fts", [])?;
        tx.execute("DELETE FROM app_guide_entries", [])?;
        {
            let mut ins_entry = tx.prepare(
                "INSERT INTO app_guide_entries
                 (id, kind, title, ui_location, shortcut, command, summary, body, aliases, open_action)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            )?;
            let mut ins_fts = tx.prepare(
                "INSERT INTO app_guide_fts
                 (entry_id, title, summary, body, aliases, shortcut, command, ui_location)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            )?;
            for e in entries {
                ins_entry.execute(params![
                    e.id,
                    e.kind.as_str(),
                    e.title,
                    e.ui_location,
                    e.shortcut,
                    e.command,
                    e.summary,
                    e.body,
                    e.aliases,
                    e.open_action,
                ])?;
                ins_fts.execute(params![
                    e.id,
                    e.title,
                    e.summary,
                    e.body,
                    e.aliases,
                    e.shortcut,
                    e.command,
                    e.ui_location,
                ])?;
            }
        }
        tx.execute(
            "INSERT INTO app_guide_meta (key, val) VALUES ('fingerprint', ?1)
             ON CONFLICT(key) DO UPDATE SET val = excluded.val",
            params![fingerprint],
        )?;
        tx.commit()?;
        Ok(true)
    }

    /// Queries Jinrai's SQLite FTS5 App Knowledge Index (`app_guide_fts`) by intent, command,
    /// shortcut, or natural-language question, returning BM25-ranked `GuideSearchHit`s in <1 ms.
    pub fn search_app_guide(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<crate::guide::GuideSearchHit>> {
        let terms = extract_guide_query_terms(query);
        if terms.is_empty() {
            return Ok(Vec::new());
        }

        let run_fts = |fts_expr: &str, lim: usize| -> Result<Vec<crate::guide::GuideSearchHit>> {
            let mut stmt = self.conn.prepare(
                "SELECT e.id, e.kind, e.title, e.ui_location, e.shortcut, e.command,
                        e.summary, e.body, e.open_action,
                        bm25(app_guide_fts, 0.0, 6.0, 3.5, 1.5, 5.0, 4.5, 5.5, 2.0) AS score
                 FROM app_guide_fts
                 JOIN app_guide_entries e ON e.id = app_guide_fts.entry_id
                 WHERE app_guide_fts MATCH ?1
                 ORDER BY score ASC, CASE e.kind WHEN 'playbook' THEN 0 WHEN 'control' THEN 1 WHEN 'command' THEN 2 ELSE 3 END
                 LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![fts_expr, lim as i64], |r| {
                let kind_s: String = r.get(1)?;
                Ok(crate::guide::GuideSearchHit {
                    id: r.get(0)?,
                    kind: crate::guide::GuideEntryKind::from_str_tag(&kind_s),
                    title: r.get(2)?,
                    ui_location: r.get(3)?,
                    shortcut: r.get(4)?,
                    command: r.get(5)?,
                    summary: r.get(6)?,
                    body: r.get(7)?,
                    open_action: r.get(8)?,
                    score: r.get(9)?,
                })
            })?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        };

        // 1. Tight AND prefix match first for precision on short queries (1-3 terms)
        let mut results = if terms.len() <= 3 {
            let and_q = terms
                .iter()
                .map(|t| format!("\"{t}\"*"))
                .collect::<Vec<_>>()
                .join(" ");
            run_fts(&and_q, limit).unwrap_or_default()
        } else {
            Vec::new()
        };

        // 2. Natural-language / broader OR match ranked by BM25 when AND yields few hits
        if results.len() < limit.min(4) && terms.len() > 1 {
            let or_q = terms
                .iter()
                .map(|t| format!("\"{t}\"*"))
                .collect::<Vec<_>>()
                .join(" OR ");
            let or_hits = run_fts(&or_q, limit).unwrap_or_default();
            let mut seen: std::collections::HashSet<String> =
                results.iter().map(|h| h.id.clone()).collect();
            for h in or_hits {
                if seen.insert(h.id.clone()) {
                    results.push(h);
                    if results.len() >= limit {
                        break;
                    }
                }
            }
        } else if results.is_empty() && terms.len() == 1 {
            let q1 = format!("\"{}\"*", terms[0]);
            results = run_fts(&q1, limit).unwrap_or_default();
        }
        Ok(results)
    }

    /// Returns featured Help hubs & Playbooks in deterministic order (used when `guide:` or
    /// `help:` is entered in Global Search with no filter terms yet).
    pub fn list_featured_app_guides(
        &self,
        limit: usize,
    ) -> Result<Vec<crate::guide::GuideSearchHit>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, kind, title, ui_location, shortcut, command, summary, body, open_action
             FROM app_guide_entries
             WHERE id IN (
                 'ctl:help-guides',
                 'ctl:help-shortcuts',
                 'ctl:help-commands',
                 'ctl:help-whats-new',
                 'ctl:help-vim',
                 'ctl:help-lexicon',
                 'ctl:about-jinrai'
             ) OR kind = 'playbook'
             ORDER BY
                 CASE id
                     WHEN 'ctl:help-guides' THEN 0
                     WHEN 'playbook-first-run-setup' THEN 1
                     WHEN 'ctl:help-shortcuts' THEN 2
                     WHEN 'ctl:help-commands' THEN 3
                     WHEN 'ctl:help-whats-new' THEN 4
                     WHEN 'ctl:about-jinrai' THEN 5
                     WHEN 'ctl:help-vim' THEN 6
                     WHEN 'ctl:help-lexicon' THEN 7
                     ELSE 10
                 END,
                 rowid ASC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            let kind_s: String = r.get(1)?;
            Ok(crate::guide::GuideSearchHit {
                id: r.get(0)?,
                kind: crate::guide::GuideEntryKind::from_str_tag(&kind_s),
                title: r.get(2)?,
                ui_location: r.get(3)?,
                shortcut: r.get(4)?,
                command: r.get(5)?,
                summary: r.get(6)?,
                body: r.get(7)?,
                open_action: r.get(8)?,
                score: 0.0,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    // -------------------------------------------------------------------------
    // Kōbō (工房) Mode: Persistent Fusion-Style Milestone Timelines
    // -------------------------------------------------------------------------

    /// Persists a `KoboTimeline` DAG and indexes every node's cached `output_path` so opening any
    /// image from that lineage later automatically restores its full milestone history & branches.
    pub fn save_kobo_timeline(&self, timeline: &crate::kobo_timeline::KoboTimeline) -> Result<()> {
        let json = serde_json::to_string(timeline)
            .context("Failed to serialize Kōbō milestone timeline")?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO kobo_timelines (root_id, timeline_json, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(root_id) DO UPDATE SET timeline_json = excluded.timeline_json, updated_at = excluded.updated_at",
            params![timeline.root_id, json, now],
        )?;
        tx.execute(
            "DELETE FROM kobo_timeline_paths WHERE root_id = ?1",
            params![timeline.root_id],
        )?;
        for node in &timeline.nodes {
            if !node.output_path.is_empty() && !node.trashed {
                tx.execute(
                    "INSERT INTO kobo_timeline_paths (image_path, root_id, node_id)
                     VALUES (?1, ?2, ?3)
                     ON CONFLICT(image_path) DO UPDATE SET root_id = excluded.root_id, node_id = excluded.node_id",
                    params![node.output_path, timeline.root_id, node.id],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Syncs persisted SQLite Kōbō timelines when `image_path` is moved to Deck Trash
    /// (`trashed = true`, hidden from active lineage, recoverable on Restore).
    pub fn sync_kobo_timeline_path_trashed(&self, image_path: &str) -> Result<bool> {
        let root_id: Option<String> = self
            .conn
            .query_row(
                "SELECT root_id FROM kobo_timeline_paths WHERE image_path = ?1",
                params![image_path],
                |r| r.get(0),
            )
            .optional()?;
        let Some(root_id) = root_id else {
            return Ok(false);
        };
        let json: Option<String> = self
            .conn
            .query_row(
                "SELECT timeline_json FROM kobo_timelines WHERE root_id = ?1",
                params![root_id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(json) = json else {
            return Ok(false);
        };
        let mut tl: crate::kobo_timeline::KoboTimeline = serde_json::from_str(&json)?;
        if tl.mark_path_trashed(image_path) {
            self.save_kobo_timeline(&tl)?;
            return Ok(true);
        }
        Ok(false)
    }

    /// Syncs persisted SQLite Kōbō timelines when `image_path` is restored from Deck Trash.
    pub fn sync_kobo_timeline_path_restored(&self, image_path: &str) -> Result<bool> {
        let mut stmt = self
            .conn
            .prepare("SELECT root_id, timeline_json FROM kobo_timelines")?;
        let rows: Vec<(String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .filter_map(Result::ok)
            .collect();
        drop(stmt);
        let mut any = false;
        for (_, json) in rows {
            if !json.contains(image_path) {
                continue;
            }
            if let Ok(mut tl) = serde_json::from_str::<crate::kobo_timeline::KoboTimeline>(&json)
                && tl.mark_path_restored(image_path)
            {
                self.save_kobo_timeline(&tl)?;
                any = true;
            }
        }
        Ok(any)
    }

    /// Syncs persisted SQLite Kōbō timelines when `image_path` is permanently deleted (or after
    /// Empty Trash), pruning missing files and deleting empty timelines cleanly.
    pub fn sync_kobo_timeline_path_deleted(&self, image_path: &str) -> Result<bool> {
        let mut stmt = self
            .conn
            .prepare("SELECT root_id, timeline_json FROM kobo_timelines")?;
        let rows: Vec<(String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .filter_map(Result::ok)
            .collect();
        drop(stmt);
        let mut any = false;
        for (old_root_id, json) in rows {
            if !json.contains(image_path) {
                continue;
            }
            if let Ok(mut tl) = serde_json::from_str::<crate::kobo_timeline::KoboTimeline>(&json)
                && tl.prune_path_permanently(image_path)
            {
                if tl.nodes.is_empty() {
                    self.conn.execute(
                        "DELETE FROM kobo_timelines WHERE root_id = ?1",
                        params![old_root_id],
                    )?;
                } else {
                    if tl.root_id != old_root_id {
                        self.conn.execute(
                            "DELETE FROM kobo_timelines WHERE root_id = ?1",
                            params![old_root_id],
                        )?;
                    }
                    self.save_kobo_timeline(&tl)?;
                }
                any = true;
            }
        }
        Ok(any)
    }

    /// Prunes any trashed nodes across persisted SQLite timelines whose files were wiped by
    /// Empty Trash (keeps SQLite timelines 100% consistent with disk).
    pub fn prune_trashed_kobo_timelines(&self) -> Result<usize> {
        let mut stmt = self
            .conn
            .prepare("SELECT root_id, timeline_json FROM kobo_timelines")?;
        let rows: Vec<(String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .filter_map(Result::ok)
            .collect();
        drop(stmt);
        let mut pruned = 0usize;
        for (old_root_id, json) in rows {
            if let Ok(mut tl) = serde_json::from_str::<crate::kobo_timeline::KoboTimeline>(&json) {
                let dead_paths: Vec<String> = tl
                    .nodes
                    .iter()
                    .filter(|n| n.trashed && !std::path::Path::new(&n.output_path).is_file())
                    .map(|n| n.output_path.clone())
                    .collect();
                if dead_paths.is_empty() {
                    continue;
                }
                for p in dead_paths {
                    if tl.prune_path_permanently(&p) {
                        pruned += 1;
                    }
                }
                if tl.nodes.is_empty() {
                    self.conn.execute(
                        "DELETE FROM kobo_timelines WHERE root_id = ?1",
                        params![old_root_id],
                    )?;
                } else {
                    if tl.root_id != old_root_id {
                        self.conn.execute(
                            "DELETE FROM kobo_timelines WHERE root_id = ?1",
                            params![old_root_id],
                        )?;
                    }
                    self.save_kobo_timeline(&tl)?;
                }
            }
        }
        Ok(pruned)
    }

    /// Looks up the persisted `KoboTimeline` containing `image_path` (if any) and positions its
    /// active cursor directly on the matching milestone node.
    pub fn load_kobo_timeline_for_path(
        &self,
        image_path: &str,
    ) -> Result<Option<crate::kobo_timeline::KoboTimeline>> {
        let found: Option<(String, String)> = self
            .conn
            .query_row(
                "SELECT t.timeline_json, p.node_id
                 FROM kobo_timeline_paths p
                 JOIN kobo_timelines t ON t.root_id = p.root_id
                 WHERE p.image_path = ?1",
                params![image_path],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((json, node_id)) = found else {
            return Ok(None);
        };
        let mut tl: crate::kobo_timeline::KoboTimeline = serde_json::from_str(&json)
            .context("Failed to deserialize persisted Kōbō timeline")?;
        if tl.node(&node_id).is_some() {
            tl.scrub_to(&node_id);
        }
        Ok(Some(tl))
    }

    /// Loads all persisted Kōbō timelines (used to build zero-lag Gallery Stacks showing every
    /// branch tip while collapsing intermediate steps).
    pub fn load_all_kobo_timelines(&self) -> Result<Vec<crate::kobo_timeline::KoboTimeline>> {
        let mut stmt = self
            .conn
            .prepare("SELECT timeline_json FROM kobo_timelines ORDER BY updated_at DESC")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for row in rows.flatten() {
            if let Ok(tl) = serde_json::from_str::<crate::kobo_timeline::KoboTimeline>(&row)
                && tl.has_live_nodes()
            {
                out.push(tl);
            }
        }
        Ok(out)
    }

    /// Removes a persisted Kōbō timeline row (and cascading path index rows) when all non-origin
    /// steps have been deleted so stale timelines are never resurrected on reload.
    pub fn delete_kobo_timeline(&self, root_id: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM kobo_timelines WHERE root_id = ?1",
            params![root_id],
        )?;
        Ok(())
    }
}

fn extract_guide_query_terms(raw: &str) -> Vec<String> {
    const STOP: &[&str] = &[
        "how", "do", "does", "did", "i", "to", "a", "an", "the", "is", "are", "was", "were",
        "can", "could", "would", "should", "what", "where", "when", "which", "who",
        "my", "me", "in", "on", "of", "for", "with", "from", "by", "at", "it", "this", "that",
        "get", "use", "using", "jinrai", "app", "there", "way", "into", "or", "and",
    ];
    let mut terms: Vec<String> = Vec::new();
    for tok in raw.split(|c: char| c.is_whitespace() || matches!(c, '?' | '!' | ',' | ';' | '(' | ')' | '"')) {
        let clean = tok
            .trim_matches(|c: char| matches!(c, '.' | ':' | '\'' | '’' | '`'))
            .replace(['\'', '’'], "");
        if clean.is_empty() {
            continue;
        }
        let low = clean.to_ascii_lowercase();
        let stripped = low.trim_start_matches('/');
        if stripped.is_empty() {
            continue;
        }
        if STOP.contains(&stripped) {
            continue;
        }
        if !terms.contains(&stripped.to_string()) {
            terms.push(stripped.to_string());
        }
    }
    if terms.is_empty() {
        for tok in raw.split_whitespace() {
            let clean = tok
                .replace(['\'', '’'], "")
                .trim_matches(|c: char| !c.is_alphanumeric())
                .to_ascii_lowercase();
            if !clean.is_empty() && !terms.contains(&clean) {
                terms.push(clean);
            }
        }
    }
    terms
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn app_guide_fts_indexes_skips_unchanged_and_retrieves_by_natural_intent() {
        let dir = TempDir::new().unwrap();
        let store = JinraiStore::open(&dir.path().join("jinrai.db")).unwrap();
        let shortcuts = vec![
            crate::guide::HarvestedShortcut {
                section: "Workspace".into(),
                combo: "Alt + Shift + E".into(),
                description: "Yank focused snippet".into(),
            },
            crate::guide::HarvestedShortcut {
                section: "Workspace".into(),
                combo: "Alt + Shift + D".into(),
                description: "Toggle Collage layout".into(),
            },
        ];
        let (fp, entries) = crate::guide::build_app_guide_catalog(&shortcuts);
        assert!(store.sync_app_guide_index(&fp, &entries).unwrap());
        // Second sync with identical fingerprint skips cleanly in 0 ms
        assert!(!store.sync_app_guide_index(&fp, &entries).unwrap());

        let undo_hits = store
            .search_app_guide("how do I rollback an AI edit?", 6)
            .unwrap();
        assert!(
            undo_hits.iter().any(|h| h.id == "playbook-time-travel-history"),
            "expected time-travel history playbook for rollback question, got: {undo_hits:?}"
        );

        let chart_hits = store
            .search_app_guide("plot graphing a csv spreadsheet", 6)
            .unwrap();
        assert!(
            chart_hits.iter().any(|h| h.id == "playbook-table-filter-chart"),
            "expected table chart playbook for plot/graphing question, got: {chart_hits:?}"
        );

        // Help, Guides, Shortcuts, Vim, Lexicon, What's New, About, Setup & Timeout must all surface cleanly
        let guide_hits = store.search_app_guide("guides", 6).unwrap();
        assert!(
            guide_hits.first().map(|h| h.id.as_str()) == Some("ctl:help-guides"),
            "expected Workflow Guides hub first for 'guides', got: {guide_hits:?}"
        );
        assert!(
            guide_hits.iter().any(|h| h.kind == crate::guide::GuideEntryKind::Playbook),
            "expected playbooks to match 'guides', got: {guide_hits:?}"
        );

        let about_hits = store.search_app_guide("about", 6).unwrap();
        assert!(
            about_hits.first().map(|h| h.id.as_str()) == Some("ctl:about-jinrai"),
            "expected About Jinr.ai first for 'about', got: {about_hits:?}"
        );

        for wn_q in ["what's new", "whats new", "changelog"] {
            let wn_hits = store.search_app_guide(wn_q, 6).unwrap();
            assert!(
                wn_hits.first().map(|h| h.id.as_str()) == Some("ctl:help-whats-new"),
                "expected What's New first for '{wn_q}', got: {wn_hits:?}"
            );
        }

        let sc_hits = store.search_app_guide("shortcuts", 6).unwrap();
        assert!(
            sc_hits.iter().any(|h| h.id == "ctl:help-shortcuts"),
            "expected Shortcuts hub for 'shortcuts', got: {sc_hits:?}"
        );

        let setup_hits = store.search_app_guide("first time setup", 6).unwrap();
        assert!(
            setup_hits.iter().any(|h| h.id == "playbook-first-run-setup"),
            "expected First-Time Setup playbook for 'first time setup', got: {setup_hits:?}"
        );

        let timeout_hits = store.search_app_guide("timeout", 6).unwrap();
        assert!(
            timeout_hits.iter().any(|h| h.id == "ctl:providers-btn" || h.id == "playbook-privacy-providers"),
            "expected Providers timeout guidance for 'timeout', got: {timeout_hits:?}"
        );

        let featured = store.list_featured_app_guides(8).unwrap();
        assert_eq!(featured[0].id, "ctl:help-guides");
        assert_eq!(featured[1].id, "playbook-first-run-setup");
        assert!(featured.iter().any(|h| h.id == "ctl:help-commands"));
        assert!(featured.iter().any(|h| h.id == "ctl:about-jinrai"));

        let cmd_help_hits = store.search_app_guide("slash commands examples", 6).unwrap();
        assert!(
            cmd_help_hits.iter().any(|h| h.id == "ctl:help-commands"),
            "expected Slash Commands hub for 'slash commands examples', got: {cmd_help_hits:?}"
        );
        let rev_hits = store.search_app_guide("reverse prompt", 6).unwrap();
        assert!(
            rev_hits.iter().any(|h| h.id == "cmd:/reverse-prompt"),
            "expected /reverse-prompt command for 'reverse prompt', got: {rev_hits:?}"
        );
        let vision_hits = store.search_app_guide("critique vision image", 6).unwrap();
        assert!(
            vision_hits
                .iter()
                .any(|h| h.id == "cmd:/critique" || h.id == "playbook-vision-multimodal"),
            "expected Vision critique/playbook for 'critique vision image', got: {vision_hits:?}"
        );
        let desc_hits = store.search_app_guide("describe ocr signage", 6).unwrap();
        assert!(
            desc_hits.iter().any(|h| h.id == "cmd:/describe"),
            "expected /describe indexed with its example keywords, got: {desc_hits:?}"
        );
    }

    #[test]
    fn sqlite_crud_and_fts5_search() {
        let dir = TempDir::new().unwrap();
        let store = JinraiStore::open(&dir.path().join("jinrai.db")).unwrap();
        let s = store
            .create_session("Planning", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();
        store
            .append_turn(&s.id, "user", "Design the thunderclap Rust architecture", "", "")
            .unwrap();
        store
            .append_turn(
                &s.id,
                "assistant",
                "Use SQLite FTS5 and a headless core crate.",
                "checking options",
                "gemma4:latest",
            )
            .unwrap();

        let turns = store.list_turns(&s.id).unwrap();
        assert_eq!(turns.len(), 2);
        assert_eq!(turns[0].role, "user");
        assert_eq!(turns[1].thinking, "checking options");

        let hits = store.search_global("thunderclap", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].session_name, "Planning");

        // Toggles + prompt history + rename + delete
        store
            .update_session_toggles(&s.id, false, true, false, true)
            .unwrap();
        store.push_prompt_history(&s.id, "first prompt").unwrap();
        store.push_prompt_history(&s.id, "first prompt").unwrap(); // dedup consecutive
        store.push_prompt_history(&s.id, "second prompt").unwrap();
        assert_eq!(
            store.list_prompt_history(&s.id, 10).unwrap(),
            vec!["first prompt".to_string(), "second prompt".to_string()]
        );
        assert!(!store.is_prompt_history_seeded(&s.id).unwrap());
        let removed = store
            .delete_prompt_history_entry(&s.id, "first prompt")
            .unwrap();
        assert_eq!(removed, 1);
        assert!(store.is_prompt_history_seeded(&s.id).unwrap());
        assert_eq!(
            store.list_prompt_history(&s.id, 10).unwrap(),
            vec!["second prompt".to_string()]
        );
        let cleared = store.clear_prompt_history(&s.id).unwrap();
        assert_eq!(cleared, 1);
        assert!(store.list_prompt_history(&s.id, 10).unwrap().is_empty());

        store.rename_session(&s.id, "Roadmap").unwrap();
        let reloaded = store.list_sessions().unwrap();
        assert_eq!(reloaded[0].name, "Roadmap");
        assert!(!reloaded[0].thinking);
        assert!(reloaded[0].online);
        assert!(!reloaded[0].images);
        assert!(reloaded[0].comfy_enabled);

        store
            .update_session_model_params(&s.id, Some(16384), Some(0.6), Some(1.15))
            .unwrap();
        let with_params = store.list_sessions().unwrap();
        assert_eq!(with_params[0].ctx_override, Some(16384));
        assert_eq!(with_params[0].temp_override, Some(0.6));
        assert_eq!(with_params[0].repeat_penalty, Some(1.15));

        // Update turn content + FTS5 sync + delete last pair
        let first_turn_id = turns[0].id.clone();
        store
            .update_turn_content(&first_turn_id, "Refined lightning prompt")
            .unwrap();
        assert!(store.search_global("lightning", 10).unwrap().len() == 1);
        assert_eq!(store.delete_last_entry_pair(&s.id).unwrap(), 2);
        assert!(store.list_turns(&s.id).unwrap().is_empty());

        store
            .update_session_api_base(&s.id, "http://192.168.1.50:11434/")
            .unwrap();
        let dup = store.duplicate_session(&s.id).unwrap();
        assert_eq!(dup.name, "Roadmap (2)");
        assert_eq!(dup.api_base, "http://192.168.1.50:11434");
        assert_eq!(store.list_turns(&dup.id).unwrap().len(), 0);

        assert!(store.move_session(&dup.id, -1).unwrap());
        let ordered = store.list_sessions().unwrap();
        assert_eq!(ordered[0].id, dup.id);
        assert_eq!(ordered[1].id, s.id);

        store.delete_session(&dup.id).unwrap();
        store.delete_session(&s.id).unwrap();
        assert!(store.list_sessions().unwrap().is_empty());
        assert!(store.search_global("thunderclap", 10).unwrap().is_empty());
    }

    #[test]
    fn compact_session_turns_replaces_older_and_syncs_fts5() {
        let dir = std::env::temp_dir().join(format!("jinrai_compact_{}", Uuid::new_v4()));
        let store = JinraiStore::open(&dir.join("jinrai.db")).unwrap();
        let s = store
            .create_session("Compaction", "http://127.0.0.1:11434", "gemma4:latest")
            .unwrap();
        store
            .append_turn(&s.id, "user", "Ancient noise zeppelin", "", "")
            .unwrap();
        store
            .append_turn(&s.id, "assistant", "Old reply", "", "gemma4:latest")
            .unwrap();
        store
            .append_turn(&s.id, "user", "Middle question", "", "")
            .unwrap();
        store
            .append_turn(&s.id, "assistant", "Middle answer", "", "gemma4:latest")
            .unwrap();
        store
            .append_turn(&s.id, "user", "Recent question", "", "")
            .unwrap();
        store
            .append_turn(&s.id, "assistant", "Recent answer", "", "gemma4:latest")
            .unwrap();

        let compacted = store
            .compact_session_turns(&s.id, 2, "- Goal: build fast native Rust app.")
            .unwrap();
        assert_eq!(compacted, 4);

        let turns = store.list_turns(&s.id).unwrap();
        assert_eq!(turns.len(), 3);
        assert_eq!(turns[0].model, "jinrai-compact");
        assert!(turns[0].content.contains("4 earlier messages"));
        assert_eq!(turns[1].content, "Recent question");
        assert_eq!(turns[2].content, "Recent answer");

        // Old noise removed from FTS5, summary & recent indexed
        assert!(store.search_global("zeppelin", 10).unwrap().is_empty());
        assert_eq!(store.search_global("fast native Rust", 10).unwrap().len(), 1);
        assert_eq!(store.search_global("Recent answer", 10).unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn session_panel_layout_persists_independently_and_clones_on_duplicate() {
        let dir = std::env::temp_dir().join(format!("jinrai_layout_test_{}", Uuid::new_v4()));
        let db = dir.join("jinrai.db");
        let store = JinraiStore::open(&db).unwrap();

        let s1 = store
            .create_session("Alpha", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();
        let s2 = store
            .create_session("Beta", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();

        store
            .update_session_layout(&s1.id, false, 188.0, true, 540.0, 290.0)
            .unwrap();
        store
            .update_session_workspace_layout_mode(&s1.id, WorkspaceLayoutMode::Kobo)
            .unwrap();
        store
            .update_session_layout(&s2.id, true, 310.0, false, 410.0, 175.0)
            .unwrap();
        store
            .update_session_workspace_layout_mode(&s2.id, WorkspaceLayoutMode::Shosai)
            .unwrap();

        let dup = store.duplicate_session(&s1.id).unwrap();

        drop(store);
        let reopened = JinraiStore::open(&db).unwrap();
        let all = reopened.list_sessions().unwrap();
        let r1 = all.iter().find(|s| s.id == s1.id).unwrap();
        let r2 = all.iter().find(|s| s.id == s2.id).unwrap();
        let rdup = all.iter().find(|s| s.id == dup.id).unwrap();

        assert_eq!(r1.sidebar_open, Some(false));
        assert_eq!(r1.sidebar_width, Some(188.0));
        assert!(r1.workspace_pane_open);
        assert_eq!(r1.doc_width, Some(540.0));
        assert_eq!(r1.prompt_height, Some(290.0));
        assert_eq!(r1.workspace_layout_mode, WorkspaceLayoutMode::Kobo);

        assert_eq!(r2.sidebar_open, Some(true));
        assert_eq!(r2.sidebar_width, Some(310.0));
        assert!(!r2.workspace_pane_open);
        assert_eq!(r2.doc_width, Some(410.0));
        assert_eq!(r2.prompt_height, Some(175.0));
        assert_eq!(r2.workspace_layout_mode, WorkspaceLayoutMode::Shosai);

        assert_eq!(rdup.sidebar_open, Some(false));
        assert_eq!(rdup.sidebar_width, Some(188.0));
        assert!(rdup.workspace_pane_open);
        assert_eq!(rdup.doc_width, Some(540.0));
        assert_eq!(rdup.prompt_height, Some(290.0));
        assert_eq!(rdup.workspace_layout_mode, WorkspaceLayoutMode::Kobo);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_search_snippet_collapses_newlines_and_extracts_highlights() {
        let dir = TempDir::new().unwrap();
        let store = JinraiStore::open(&dir.path().join("jinrai.db")).unwrap();
        let s = store
            .create_session("Notes", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();
        store
            .append_turn(
                &s.id,
                "assistant",
                "Line one\n\n### Heading\nThe thunderbolt   engine\trocks!",
                "Internal thought about quartz crystals",
                "gemma4:latest",
            )
            .unwrap();

        // Content match: newlines & tabs collapsed, sentinel highlights extracted cleanly
        let hits = store.search_global("thunderbolt", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].model, "gemma4:latest");
        let (clean, ranges) = parse_search_snippet(&hits[0].snippet, "thunderbolt");
        assert!(!clean.contains('\n'), "snippet must not contain newlines: {clean:?}");
        assert!(!clean.contains('\t'), "snippet must not contain tabs: {clean:?}");
        assert!(!clean.contains(SEARCH_MATCH_START));
        assert!(!clean.contains(SEARCH_MATCH_END));
        assert_eq!(ranges.len(), 1);
        assert_eq!(&clean[ranges[0].clone()].to_lowercase(), "thunderbolt");

        // Thinking-column match also returns snippet from thinking column (column -1)
        let think_hits = store.search_global("quartz", 10).unwrap();
        assert_eq!(think_hits.len(), 1);
        let (t_clean, t_ranges) = parse_search_snippet(&think_hits[0].snippet, "quartz");
        assert_eq!(t_ranges.len(), 1);
        assert_eq!(&t_clean[t_ranges[0].clone()].to_lowercase(), "quartz");

        // Metadata fallback highlighting (no sentinels)
        let (m_clean, m_ranges) = parse_search_snippet("Model: gemma4:latest  •  API: http://localhost:11434", "gemma4");
        assert_eq!(m_ranges.len(), 1);
        assert_eq!(&m_clean[m_ranges[0].clone()], "gemma4");
    }

    #[test]
    fn session_provider_models_persist_across_providers_and_duplicate() {
        let dir = TempDir::new().unwrap();
        let db = dir.path().join("jinrai.db");
        let store = JinraiStore::open(&db).unwrap();
        let s1 = store
            .create_session("Work", DEFAULT_OLLAMA_URL, "qwen3:32b")
            .unwrap();
        store
            .update_session_provider(&s1.id, "ollama-local", DEFAULT_OLLAMA_URL)
            .unwrap();
        store
            .update_session_provider_model(&s1.id, "ollama-local", "qwen3:32b")
            .unwrap();
        store
            .update_session_provider(&s1.id, "gemini", "https://generativelanguage.googleapis.com")
            .unwrap();
        store
            .update_session_provider_model(&s1.id, "gemini", "gemini-2.5-pro")
            .unwrap();
        store
            .update_session_provider(&s1.id, "openai", "https://api.openai.com/v1")
            .unwrap();
        store
            .update_session_provider_model(&s1.id, "openai", "gpt-4.1")
            .unwrap();

        let dup = store.duplicate_session(&s1.id).unwrap();
        drop(store);

        let reopened = JinraiStore::open(&db).unwrap();
        let all = reopened.list_sessions().unwrap();
        let r1 = all.iter().find(|s| s.id == s1.id).unwrap();
        assert_eq!(r1.provider_id, "openai");
        assert_eq!(r1.model, "gpt-4.1");
        assert_eq!(
            r1.provider_models.get("ollama-local").map(String::as_str),
            Some("qwen3:32b")
        );
        assert_eq!(
            r1.provider_models.get("gemini").map(String::as_str),
            Some("gemini-2.5-pro")
        );
        assert_eq!(
            r1.provider_models.get("openai").map(String::as_str),
            Some("gpt-4.1")
        );

        let rdup = all.iter().find(|s| s.id == dup.id).unwrap();
        assert_eq!(rdup.provider_models, r1.provider_models);

        // Per-(provider, key_hash) model availability cache persists and isolates keys cleanly
        reopened
            .set_model_availability("gemini", "free_hash", "gemini-2.5-flash", true, "ok")
            .unwrap();
        reopened
            .set_model_availability("gemini", "free_hash", "gemini-2.5-pro", false, "limit: 0")
            .unwrap();
        let avail_free = reopened.list_model_availability("gemini", "free_hash").unwrap();
        assert_eq!(avail_free.get("gemini-2.5-flash"), Some(&true));
        assert_eq!(avail_free.get("gemini-2.5-pro"), Some(&false));
        assert!(reopened.list_model_availability("gemini", "paid_hash").unwrap().is_empty());
        reopened.clear_model_availability("gemini", "free_hash").unwrap();
        assert!(reopened.list_model_availability("gemini", "free_hash").unwrap().is_empty());
    }

    #[test]
    fn model_sampling_profiles_and_fork_session_at_turn_work() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("jinrai.db");
        let store = JinraiStore::open(&db).unwrap();

        // 1. Per-model sampling profiles isolate models cleanly
        let gemma_prof = ModelSamplingProfile {
            ctx_override: Some(32768),
            temp_override: Some(1.0),
            repeat_penalty: Some(1.0),
        };
        let qwen_prof = ModelSamplingProfile {
            ctx_override: Some(65536),
            temp_override: Some(0.6),
            repeat_penalty: Some(1.15),
        };
        store
            .upsert_model_profile("ollama-local", "gemma4:26b", &gemma_prof)
            .unwrap();
        store
            .upsert_model_profile("ollama-local", "qwen3:32b", &qwen_prof)
            .unwrap();
        assert_eq!(
            store.get_model_profile("ollama-local", "gemma4:26b").unwrap(),
            Some(gemma_prof)
        );
        assert_eq!(
            store.get_model_profile("ollama-local", "qwen3:32b").unwrap(),
            Some(qwen_prof)
        );
        assert_eq!(
            store.get_model_profile("ollama-local", "unknown:latest").unwrap(),
            None
        );

        // 2. Forking at an intermediate assistant turn keeps turns 1..=target only
        let s = store
            .create_session("Story", "http://localhost:11434", "gemma4:26b")
            .unwrap();
        let _u1 = store.append_turn(&s.id, "user", "First beat", "", "").unwrap();
        let a1 = store
            .append_turn(&s.id, "assistant", "First reply", "think 1", "gemma4:26b")
            .unwrap();
        let _u2 = store.append_turn(&s.id, "user", "Bad direction", "", "").unwrap();
        let _a2 = store
            .append_turn(&s.id, "assistant", "Off the rails", "", "gemma4:26b")
            .unwrap();

        let branch1 = store.fork_session_at_turn(&s.id, &a1.id).unwrap();
        assert_eq!(branch1.name, "Story (branch)");
        let b1_turns = store.list_turns(&branch1.id).unwrap();
        assert_eq!(b1_turns.len(), 2);
        assert_eq!(b1_turns[0].content, "First beat");
        assert_eq!(b1_turns[1].content, "First reply");
        assert_eq!(b1_turns[1].thinking, "think 1");

        // Original session remains untouched; second branch auto-numbers cleanly
        assert_eq!(store.list_turns(&s.id).unwrap().len(), 4);
        let branch2 = store.fork_session_at_turn(&s.id, &a1.id).unwrap();
        assert_eq!(branch2.name, "Story (branch 2)");
    }

    #[test]
    fn workspace_fts5_incremental_index_and_session_pins_work() {
        let dir = TempDir::new().unwrap();
        let ws_dir = dir.path().join("ws");
        std::fs::create_dir_all(&ws_dir).unwrap();
        std::fs::write(
            ws_dir.join("spec.md"),
            "# Overview\nIntro.\n\n## Security\nZero-trust cryptography and sandboxing.\n",
        )
        .unwrap();
        std::fs::write(
            ws_dir.join("budget.csv"),
            "Department,Quarterly\nEngineering,42500\nMarketing,19000\n",
        )
        .unwrap();

        let store = JinraiStore::open(&dir.path().join("jinrai.db")).unwrap();

        // First sync indexes both files
        let r1 = store.sync_workspace_index(&ws_dir).unwrap();
        assert_eq!(r1.scanned, 2);
        assert_eq!(r1.reindexed, 2);
        assert!(r1.chunks_written >= 3);

        // Second sync with unchanged files skips everything
        let r2 = store.sync_workspace_index(&ws_dir).unwrap();
        assert_eq!(r2.scanned, 2);
        assert_eq!(r2.reindexed, 0);
        assert_eq!(r2.removed, 0);

        // FTS5 search hits exact dataspace addresses across Markdown & CSV
        let sec_hits = store.search_workspace(&ws_dir, "cryptography", 10).unwrap();
        assert_eq!(sec_hits.len(), 1);
        assert_eq!(sec_hits[0].rel_path, "spec.md");
        assert_eq!(sec_hits[0].node_addr, "Security");

        let csv_hits = store.search_workspace(&ws_dir, "Engineering", 10).unwrap();
        assert_eq!(csv_hits.len(), 1);
        assert_eq!(csv_hits[0].rel_path, "budget.csv");
        assert_eq!(csv_hits[0].node_addr, "row[1]");

        // Deleting a file removes its chunks from FTS5 cleanly
        std::fs::remove_file(ws_dir.join("budget.csv")).unwrap();
        let r3 = store.sync_workspace_index(&ws_dir).unwrap();
        assert_eq!(r3.removed, 1);
        assert!(store.search_workspace(&ws_dir, "Engineering", 10).unwrap().is_empty());

        // Per-session pins persist in SQLite and clone across duplicate & fork
        let s = store
            .create_session("Alpha", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();
        let _u1 = store.append_turn(&s.id, "user", "Hi", "", "").unwrap();
        let a1 = store
            .append_turn(&s.id, "assistant", "Hello", "", "gemma4:latest")
            .unwrap();
        let pins = vec![
            WorkspacePin::parse("spec.md::Security").unwrap(),
            WorkspacePin::parse("budget.csv").unwrap(),
        ];
        store.update_session_pinned_context(&s.id, &pins).unwrap();
        let reloaded = store
            .list_sessions()
            .unwrap()
            .into_iter()
            .find(|x| x.id == s.id)
            .unwrap();
        assert_eq!(reloaded.pinned_context, pins);

        let branch = store.fork_session_at_turn(&s.id, &a1.id).unwrap();
        assert_eq!(branch.pinned_context, pins);
    }

    #[test]
    fn collage_mode_and_deck_stars_persist_and_clone() {
        let dir = TempDir::new().unwrap();
        let store = JinraiStore::open(&dir.path().join("jinrai.db")).unwrap();

        let s = store
            .create_session("Visuals", DEFAULT_OLLAMA_URL, "gemma4:latest")
            .unwrap();
        assert!(!s.collage_mode);

        store.update_session_collage_mode(&s.id, true).unwrap();
        let reloaded = store
            .list_sessions()
            .unwrap()
            .into_iter()
            .find(|x| x.id == s.id)
            .unwrap();
        assert!(reloaded.collage_mode);

        let dup = store.duplicate_session(&s.id).unwrap();
        assert!(dup.collage_mode);

        let _u1 = store.append_turn(&s.id, "user", "Draw", "", "").unwrap();
        let a1 = store
            .append_turn(&s.id, "assistant", "Done", "", "gemma4:latest")
            .unwrap();
        let branch = store.fork_session_at_turn(&s.id, &a1.id).unwrap();
        assert!(branch.collage_mode);

        // Deck stars round-trip cleanly
        assert!(store.list_deck_stars().unwrap().is_empty());
        store.set_deck_star("Visuals/hero_01.png", true).unwrap();
        store.set_deck_star("Visuals/hero_02.png", true).unwrap();
        let stars = store.list_deck_stars().unwrap();
        assert_eq!(stars.len(), 2);
        assert!(stars.contains("Visuals/hero_01.png"));

        store.set_deck_star("Visuals/hero_01.png", false).unwrap();
        let stars2 = store.list_deck_stars().unwrap();
        assert_eq!(stars2.len(), 1);
        assert!(!stars2.contains("Visuals/hero_01.png"));

        // Collage cards persist per session, clone on duplicate/fork, and delete cleanly
        let c1 = store
            .add_collage_card(&s.id, CollageCardKind::Word, "lambent", "softly glowing", None, &[])
            .unwrap();
        let c2 = store
            .add_collage_card(
                &s.id,
                CollageCardKind::Palette,
                "Harbor Brass",
                "Muted coastal warmth",
                None,
                &["#1E2A32".into(), "#C89B3C".into()],
            )
            .unwrap();
        let loaded = store.list_collage_cards(&s.id).unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].title, "lambent");
        assert_eq!(loaded[1].hex_colors, vec!["#1E2A32", "#C89B3C"]);

        let dup = store.duplicate_session(&s.id).unwrap();
        let dup_cards = store.list_collage_cards(&dup.id).unwrap();
        assert_eq!(dup_cards.len(), 2);
        assert_eq!(dup_cards[0].title, "lambent");

        store.delete_collage_card(&c1.id).unwrap();
        assert_eq!(store.list_collage_cards(&s.id).unwrap().len(), 1);
        assert_eq!(store.list_collage_cards(&s.id).unwrap()[0].id, c2.id);
        store.clear_collage_cards(&s.id).unwrap();
        assert!(store.list_collage_cards(&s.id).unwrap().is_empty());
    }

    #[test]
    fn active_comfy_prompt_and_negative_persist_and_duplicate() {
        let dir = TempDir::new().unwrap();
        let store = JinraiStore::open(&dir.path().join("jinrai.db")).unwrap();
        let s = store
            .create_session("PromptFlow", DEFAULT_OLLAMA_URL, "qwen3:latest")
            .unwrap();

        store
            .update_session_active_comfy_prompt(&s.id, Some("misty lantern street"), Some("user"))
            .unwrap();
        store
            .update_session_active_comfy_negative(&s.id, Some("watermark, lowres"))
            .unwrap();

        let loaded = store
            .list_sessions()
            .unwrap()
            .into_iter()
            .find(|x| x.id == s.id)
            .unwrap();
        assert_eq!(
            loaded.active_comfy_prompt.as_deref(),
            Some("misty lantern street")
        );
        assert_eq!(loaded.active_comfy_prompt_source.as_deref(), Some("user"));
        assert_eq!(
            loaded.active_comfy_negative.as_deref(),
            Some("watermark, lowres")
        );

        let dup = store.duplicate_session(&s.id).unwrap();
        assert_eq!(
            dup.active_comfy_prompt.as_deref(),
            Some("misty lantern street")
        );
        assert_eq!(dup.active_comfy_prompt_source.as_deref(), Some("user"));
        assert_eq!(
            dup.active_comfy_negative.as_deref(),
            Some("watermark, lowres")
        );

        // Explicit empty string override clears workflow default, whereas None reverts to inheriting.
        store
            .update_session_active_comfy_negative(&s.id, Some(""))
            .unwrap();
        let cleared = store
            .list_sessions()
            .unwrap()
            .into_iter()
            .find(|x| x.id == s.id)
            .unwrap();
        assert_eq!(cleared.active_comfy_negative.as_deref(), Some(""));

        store
            .update_session_active_comfy_negative(&s.id, None)
            .unwrap();
        store
            .update_session_active_comfy_prompt(&s.id, None, None)
            .unwrap();
        let reset = store
            .list_sessions()
            .unwrap()
            .into_iter()
            .find(|x| x.id == s.id)
            .unwrap();
        assert_eq!(reset.active_comfy_prompt, None);
        assert_eq!(reset.active_comfy_prompt_source, None);
        assert_eq!(reset.active_comfy_negative, None);
    }

    #[test]
    fn search_timestamps_newest_sort_and_local_formatters_work() {
        let tmp = std::env::temp_dir().join(format!(
            "jinrai-ws-ts-sort-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let store = JinraiStore::open(&tmp.join("jinrai.db")).unwrap();
        let s = store
            .create_session("Chronicle", "http://localhost:11434", "gemma4:latest")
            .unwrap();
        let t_old = store
            .append_turn(
                &s.id,
                "user",
                "obsidian obsidian obsidian lantern note",
                "",
                "",
            )
            .unwrap();
        let t_new = store
            .append_turn(
                &s.id,
                "user",
                "obsidian dusk draft",
                "",
                "",
            )
            .unwrap();
        // Force distinct RFC3339 timestamps where the older turn has higher BM25 term frequency
        store
            .conn
            .execute(
                "UPDATE turns SET created_at = '2026-01-10T08:00:00+00:00' WHERE id = ?1",
                params![t_old.id],
            )
            .unwrap();
        store
            .conn
            .execute(
                "UPDATE turns SET created_at = '2026-12-20T18:30:00+00:00' WHERE id = ?1",
                params![t_new.id],
            )
            .unwrap();

        let by_rel = store.search_global_sorted("obsidian", 10, false).unwrap();
        assert_eq!(by_rel.len(), 2);
        assert_eq!(by_rel[0].turn_id, t_old.id, "BM25 relevance puts higher-TF turn first");
        assert_eq!(by_rel[0].created_at, "2026-01-10T08:00:00+00:00");

        let by_newest = store.search_global_sorted("obsidian", 10, true).unwrap();
        assert_eq!(by_newest.len(), 2);
        assert_eq!(by_newest[0].turn_id, t_new.id, "Newest sort puts newer created_at first");
        assert_eq!(by_newest[1].turn_id, t_old.id);

        // Workspace mtime_ns + newest sort
        let ws_dir = tmp.join("ws");
        std::fs::create_dir_all(&ws_dir).unwrap();
        std::fs::write(ws_dir.join("older.md"), "# Old\nstarlight starlight starlight").unwrap();
        std::fs::write(ws_dir.join("newer.md"), "# New\nstarlight single mention").unwrap();
        store.sync_workspace_index(&ws_dir).unwrap();
        let canon = ws_dir.canonicalize().unwrap().to_string_lossy().to_string();
        store
            .conn
            .execute(
                "UPDATE workspace_files_meta SET mtime_ns = 1700000000000000000 WHERE workspace_root = ?1 AND rel_path = 'older.md'",
                params![canon],
            )
            .unwrap();
        store
            .conn
            .execute(
                "UPDATE workspace_files_meta SET mtime_ns = 1760000000000000000 WHERE workspace_root = ?1 AND rel_path = 'newer.md'",
                params![canon],
            )
            .unwrap();

        let ws_newest = store.search_workspace_sorted(&ws_dir, "starlight", 10, true).unwrap();
        assert_eq!(ws_newest.len(), 2);
        assert_eq!(ws_newest[0].rel_path, "newer.md");
        assert_eq!(ws_newest[0].mtime_ns, 1760000000000000000);
        assert_eq!(ws_newest[1].rel_path, "older.md");
        assert!(!format_local_iso_minute_from_ns(ws_newest[0].mtime_ns).is_empty());
        assert_eq!(format_local_iso_minute_from_ns(0), "");

        // Local timestamp formatters produce fixed YYYY-MM-DD HH:MM and timeline date awareness
        let iso = format_local_iso_minute("2026-12-20T18:30:00+00:00");
        assert_eq!(iso.len(), 16, "expected YYYY-MM-DD HH:MM, got {iso}");
        assert_eq!(&iso[4..5], "-");
        assert_eq!(&iso[10..11], " ");
        assert_eq!(&iso[13..14], ":");

        let today_rfc = Utc::now().to_rfc3339();
        assert!(!timeline_needs_date([today_rfc.as_str()]));
        assert!(timeline_needs_date([today_rfc.as_str(), "2025-05-01T12:00:00+00:00"]));
        assert_eq!(format_local_timeline_stamp(&today_rfc, false).len(), 5);
        assert_eq!(format_local_timeline_stamp("2025-05-01T12:00:00+00:00", true).len(), 11);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn writing_voice_analytics_typo_pairs_dismissals_and_reset_work() {
        let tmp = std::env::temp_dir().join(format!(
            "jinrai-voice-analytics-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let store = JinraiStore::open(&tmp.join("jinrai.db")).unwrap();

        assert_eq!(store.record_typo_pair("jinari", "jinrai").unwrap(), 1);
        assert_eq!(store.record_typo_pair("jinari", "jinrai").unwrap(), 2);
        assert_eq!(
            store.preferred_typo_correction("Jinari").unwrap().as_deref(),
            Some("jinrai")
        );
        // Not yet graduated to auto-correct (threshold = 3)
        assert!(store.load_learned_autocorrect_pairs(3).unwrap().is_empty());
        assert_eq!(store.record_typo_pair("jinari", "jinrai").unwrap(), 3);
        assert_eq!(
            store
                .load_learned_autocorrect_pairs(3)
                .unwrap()
                .get("jinari")
                .map(String::as_str),
            Some("jinrai")
        );

        assert_eq!(store.record_rule_dismissal("WordEcho").unwrap(), 1);
        assert_eq!(store.record_rule_dismissal("WordEcho").unwrap(), 2);
        store
            .record_voice_sample("I just really think this draft is very clear. Really sharp.")
            .unwrap();

        let snap = store.load_writing_voice_snapshot().unwrap();
        assert_eq!(snap.prompts_analyzed, 1);
        assert_eq!(snap.total_sentences, 2);
        assert_eq!(snap.top_typos[0].from_word, "jinari");
        assert_eq!(snap.top_typos[0].count, 3);
        assert_eq!(snap.top_dismissed_rules[0].rule_name, "WordEcho");
        assert_eq!(snap.top_dismissed_rules[0].count, 2);
        assert!(snap.top_crutches.iter().any(|c| c.word == "really" && c.count == 2));

        store.reset_writing_analytics().unwrap();
        assert!(store.load_writing_voice_snapshot().unwrap().is_empty());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn workspace_semantic_embeddings_cache_search_and_invalidate_on_file_update() {
        let tmp = std::env::temp_dir().join(format!(
            "jinrai_ws_sem_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let ws = tmp.join("ws");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::write(
            ws.join("finance.md"),
            "# Margins\n\nSupplier cost increases create a severe margin squeeze.\n",
        )
        .unwrap();
        std::fs::write(
            ws.join("story.md"),
            "# Harbor\n\nFog drifted gently across the brass lanterns.\n",
        )
        .unwrap();

        let store = JinraiStore::open(&tmp.join("jinrai.db")).unwrap();
        store.sync_workspace_index(&ws).unwrap();

        let mk = "ollama:nomic-embed-text";
        let unembedded = store.list_unembedded_workspace_chunks(&ws, mk, 32).unwrap();
        assert!(unembedded.len() >= 2);
        let (emb0, tot0) = store.workspace_embedding_stats(&ws, mk).unwrap();
        assert_eq!(emb0, 0);
        assert_eq!(tot0, unembedded.len());

        let v_finance = crate::embeddings::quantize_l2_normalized(&[0.95, 0.1, 0.05]).unwrap();
        let v_story = crate::embeddings::quantize_l2_normalized(&[0.05, 0.95, 0.1]).unwrap();
        let entries: Vec<(i64, Vec<u8>)> = unembedded
            .iter()
            .map(|(id, rel, _, _)| {
                let v = if rel == "finance.md" {
                    v_finance.clone()
                } else {
                    v_story.clone()
                };
                (*id, v)
            })
            .collect();
        store
            .upsert_workspace_chunk_embeddings(&ws, mk, 3, &entries)
            .unwrap();
        assert_eq!(
            store.workspace_embedding_stats(&ws, mk).unwrap(),
            (tot0, tot0)
        );
        // Multi-provider caching: indexing a second provider/model MUST keep the first cached side-by-side!
        let mk2 = "openai:text-embedding-3-small";
        assert_eq!(store.workspace_embedding_stats(&ws, mk2).unwrap().0, 0);
        store
            .upsert_workspace_chunk_embeddings(&ws, mk2, 3, &entries)
            .unwrap();
        assert_eq!(
            store.workspace_embedding_stats(&ws, mk2).unwrap(),
            (tot0, tot0)
        );
        // Switching back to original Ollama model retains 100% of its cached vectors!
        assert_eq!(
            store.workspace_embedding_stats(&ws, mk).unwrap(),
            (tot0, tot0),
            "indexing a second provider must NEVER overwrite the first provider's cached vectors"
        );

        let q_pricing = crate::embeddings::quantize_l2_normalized(&[0.92, 0.12, 0.04]).unwrap();
        let hits = store
            .search_workspace_semantic(&ws, mk, &q_pricing, 0.4, 5)
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].0.rel_path, "finance.md");
        assert!(hits[0].1 > 0.9);

        // Updating finance.md invalidates its stale chunk embedding automatically
        std::fs::write(
            ws.join("finance.md"),
            "# Margins\n\nUpdated cashflow buffer covers Q4.\n",
        )
        .unwrap();
        store.sync_workspace_index(&ws).unwrap();
        let remaining = store.list_unembedded_workspace_chunks(&ws, mk, 32).unwrap();
        assert!(
            remaining.iter().any(|(_, rel, _, _)| rel == "finance.md"),
            "modified finance.md must require re-embedding"
        );

        store.clear_workspace_embeddings(&ws).unwrap();
        assert_eq!(store.workspace_embedding_stats(&ws, mk).unwrap().0, 0);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn migrates_legacy_slash_commands_in_prompt_history_and_turns_idempotently() {
        let tmp = std::env::temp_dir().join(format!(
            "jinrai_legacy_cmd_mig_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let db_path = tmp.join("jinrai.db");

        {
            let store = JinraiStore::open(&db_path).unwrap();
            let sess = store
                .create_session("Migration", "http://localhost:11434", "gemma4:latest")
                .unwrap();
            store
                .push_prompt_history(&sess.id, "/web rust gpui")
                .unwrap();
            store
                .push_prompt_history(&sess.id, "/find-picture snow leopard")
                .unwrap();
            store
                .push_prompt_history(&sess.id, "/edit notes.md")
                .unwrap();
            store
                .push_prompt_history(&sess.id, "/edit-image\nMake it brighter")
                .unwrap();
            store
                .push_prompt_history(&sess.id, "/draw-image\nA rainy Tokyo alley")
                .unwrap();
            store
                .push_prompt_history(&sess.id, "/draft-prompt 16:9\nBrutalist lighthouse")
                .unwrap();
            store
                .append_turn(&sess.id, "user", "/web latest news", "", "")
                .unwrap();
            store
                .append_turn(&sess.id, "user", "/find-picture red panda", "", "")
                .unwrap();
            store
                .append_turn(&sess.id, "user", "/draw-image\nA red fox", "", "")
                .unwrap();
            store
                .append_turn(&sess.id, "user", "/draft-prompt\nA moody forest", "", "")
                .unwrap();
            store
                .append_turn(&sess.id, "assistant", "/web should not be rewritten in assistant replies", "", "gemma4:latest")
                .unwrap();
        }

        // Re-opening runs `init_schema()` -> `migrate_legacy_slash_command_history()` automatically!
        let reopened = JinraiStore::open(&db_path).unwrap();
        let sess = reopened.list_sessions().unwrap().into_iter().next().unwrap();
        let hist = reopened.list_prompt_history(&sess.id, 20).unwrap();
        assert!(hist.contains(&"/search-web rust gpui".to_string()));
        assert!(hist.contains(&"/search-picture snow leopard".to_string()));
        assert!(hist.contains(&"/edit-file notes.md".to_string()));
        assert!(hist.contains(&"/edit-image\nMake it brighter".to_string()));
        assert!(hist.contains(&"/render-image-prompt\nA rainy Tokyo alley".to_string()));
        assert!(hist.contains(&"/draft-image-prompt 16:9\nBrutalist lighthouse".to_string()));
        assert!(!hist.iter().any(|h| h.starts_with("/web ")));
        assert!(!hist.iter().any(|h| h.starts_with("/find-picture ")));
        assert!(!hist.iter().any(|h| h.starts_with("/draw-image")));
        assert!(!hist.iter().any(|h| h.starts_with("/draft-prompt")));

        let turns = reopened.list_turns(&sess.id).unwrap();
        assert_eq!(turns[0].content, "/search-web latest news");
        assert_eq!(turns[1].content, "/search-picture red panda");
        assert_eq!(turns[2].content, "/render-image-prompt\nA red fox");
        assert_eq!(turns[3].content, "/draft-image-prompt\nA moody forest");
        assert_eq!(
            turns[4].content,
            "/web should not be rewritten in assistant replies"
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }
}

/// Rewrites a leading legacy/renamed slash command to its canonical Phase 1.4 name when followed
/// by end-of-string or whitespace (never colliding with longer commands like `/edit-image`).
fn rewrite_legacy_slash_command_prefix(raw: &str) -> Option<String> {
    const LEGACY_RENAMES: &[(&str, &str)] = &[
        ("/web", "/search-web"),
        ("/find-picture", "/search-picture"),
        ("/pic", "/search-picture"),
        ("/edit", "/edit-file"),
        ("/new", "/new-file"),
        ("/open", "/open-file"),
        ("/save", "/save-file"),
        ("/write", "/write-file"),
        ("/comfy", "/create-image"),
        ("/draw", "/render-image-prompt"),
        ("/draw-image", "/render-image-prompt"),
        ("/draft", "/draft-image-prompt"),
        ("/draft-prompt", "/draft-image-prompt"),
        ("/prompt", "/draft-image-prompt"),
        ("/pose", "/pose-image"),
        ("/upscale", "/upscale-image"),
        ("/mood", "/storyboard"),
        ("/board", "/moodboard"),
    ];
    let trimmed = raw.trim_start();
    let lead_len = raw.len() - trimmed.len();
    if !trimmed.starts_with('/') {
        return None;
    }
    let tok_end = trimmed
        .find(char::is_whitespace)
        .unwrap_or(trimmed.len());
    let head = &trimmed[..tok_end];
    let head_low = head.to_ascii_lowercase();
    for &(old_cmd, new_cmd) in LEGACY_RENAMES {
        if head_low == old_cmd {
            let mut out = String::with_capacity(raw.len() + new_cmd.len());
            out.push_str(&raw[..lead_len]);
            out.push_str(new_cmd);
            out.push_str(&trimmed[tok_end..]);
            return Some(out);
        }
    }
    None
}
