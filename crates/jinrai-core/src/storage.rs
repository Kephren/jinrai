use anyhow::{Context, Result, anyhow};
use chrono::Utc;
use directories::ProjectDirs;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use uuid::Uuid;

use crate::ollama::DEFAULT_OLLAMA_URL;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionRecord {
    pub id: String,
    pub name: String,
    pub sort_order: i64,
    pub api_base: String,
    pub model: String,
    pub thinking: bool,
    pub online: bool,
    pub images: bool,
    pub comfy_enabled: bool,
    pub workspace_dir: Option<String>,
    pub workspace_mode: String,
    pub workspace_pane_open: bool,
    pub workspace_active_doc: Option<String>,
    pub updated_at: String,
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
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub struct SearchHit {
    pub session_id: String,
    pub session_name: String,
    pub turn_id: String,
    pub role: String,
    pub snippet: String,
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
                comfy_enabled INTEGER NOT NULL DEFAULT 0,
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
            "#,
        )?;
        Ok(())
    }

    pub fn list_sessions(&self) -> Result<Vec<SessionRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, sort_order, api_base, model, thinking, online, images, comfy_enabled,
                    workspace_dir, workspace_mode, workspace_pane_open, workspace_active_doc, updated_at
             FROM sessions
             ORDER BY sort_order ASC, name COLLATE NOCASE ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(SessionRecord {
                id: row.get(0)?,
                name: row.get(1)?,
                sort_order: row.get(2)?,
                api_base: row.get(3)?,
                model: row.get(4)?,
                thinking: row.get::<_, i64>(5)? != 0,
                online: row.get::<_, i64>(6)? != 0,
                images: row.get::<_, i64>(7)? != 0,
                comfy_enabled: row.get::<_, i64>(8)? != 0,
                workspace_dir: row.get(9)?,
                workspace_mode: row.get(10)?,
                workspace_pane_open: row.get::<_, i64>(11)? != 0,
                workspace_active_doc: row.get(12)?,
                updated_at: row.get(13)?,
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
            api_base: api_base.to_string(),
            model: model.to_string(),
            thinking: true,
            online: false,
            images: true,
            comfy_enabled: false,
            workspace_dir: None,
            workspace_mode: "approval".to_string(),
            workspace_pane_open: false,
            workspace_active_doc: None,
            updated_at: Utc::now().to_rfc3339(),
        };
        self.conn.execute(
            "INSERT INTO sessions
             (id, name, sort_order, api_base, model, thinking, online, images, comfy_enabled,
              workspace_dir, workspace_mode, workspace_pane_open, workspace_active_doc, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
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
                rec.updated_at,
            ],
        )?;
        Ok(rec)
    }

    pub fn update_session_model(&self, session_id: &str, model: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET model = ?1, updated_at = ?2 WHERE id = ?3",
            params![model, Utc::now().to_rfc3339(), session_id],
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

    pub fn duplicate_session(&self, session_id: &str) -> Result<SessionRecord> {
        let sessions = self.list_sessions()?;
        let src = sessions
            .iter()
            .find(|s| s.id == session_id)
            .ok_or_else(|| anyhow!("session not found"))?
            .clone();
        let mut suffix = 2usize;
        let new_name = loop {
            let cand = format!("{} ({suffix})", src.name);
            if !sessions.iter().any(|s| s.name.eq_ignore_ascii_case(&cand)) {
                break cand;
            }
            suffix += 1;
        };
        let dup = self.create_session(&new_name, &src.api_base, &src.model)?;
        self.update_session_toggles(
            &dup.id,
            src.thinking,
            src.online,
            src.images,
            src.comfy_enabled,
        )?;
        self.update_session_workspace(
            &dup.id,
            src.workspace_dir.as_deref(),
            src.workspace_pane_open,
            src.workspace_active_doc.as_deref(),
        )?;
        for t in self.list_turns(&src.id)? {
            self.append_turn(&dup.id, &t.role, &t.content, &t.thinking, &t.model)?;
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

    pub fn list_turns(&self, session_id: &str) -> Result<Vec<TurnRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, session_id, seq, role, content, thinking, model, created_at
             FROM turns
             WHERE session_id = ?1
             ORDER BY seq ASC",
        )?;
        let rows = stmt.query_map(params![session_id], |row| {
            Ok(TurnRecord {
                id: row.get(0)?,
                session_id: row.get(1)?,
                seq: row.get(2)?,
                role: row.get(3)?,
                content: row.get(4)?,
                thinking: row.get(5)?,
                model: row.get(6)?,
                created_at: row.get(7)?,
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
            created_at: Utc::now().to_rfc3339(),
        };
        self.conn.execute(
            "INSERT INTO turns (id, session_id, seq, role, content, thinking, model, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                rec.id,
                rec.session_id,
                rec.seq,
                rec.role,
                rec.content,
                rec.thinking,
                rec.model,
                rec.created_at,
            ],
        )?;
        self.conn.execute(
            "INSERT INTO turns_fts (turn_id, session_id, content, thinking) VALUES (?1, ?2, ?3, ?4)",
            params![rec.id, rec.session_id, rec.content, rec.thinking],
        )?;
        self.conn.execute(
            "UPDATE sessions SET updated_at = ?1 WHERE id = ?2",
            params![rec.created_at, session_id],
        )?;
        Ok(rec)
    }

    pub fn search_global(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>> {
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
        let mut stmt = self.conn.prepare(
            "SELECT s.id, s.name, t.id, t.role,
                    snippet(turns_fts, 2, '[', ']', '…', 14)
             FROM turns_fts
             JOIN turns t ON t.id = turns_fts.turn_id
             JOIN sessions s ON s.id = turns_fts.session_id
             WHERE turns_fts MATCH ?1
             ORDER BY rank
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![fts_query, limit as i64], |r| {
            Ok(SearchHit {
                session_id: r.get(0)?,
                session_name: r.get(1)?,
                turn_id: r.get(2)?,
                role: r.get(3)?,
                snippet: r.get(4)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Non-destructively imports sessions & messages from a legacy `~/.ollama_gui.json` file.
    /// Existing sessions with the same name are skipped so re-importing is idempotent.
    pub fn import_ollama_gui_json(&self, path: &Path) -> Result<usize> {
        let raw = std::fs::read_to_string(path)
            .with_context(|| format!("could not read {}", path.display()))?;
        let parsed: LegacyOllamaGuiConfig =
            serde_json::from_str(&raw).context("invalid legacy ollama_gui.json structure")?;
        let default_api = parsed
            .api_base
            .unwrap_or_else(|| DEFAULT_OLLAMA_URL.to_string());

        let mut names: Vec<String> = if !parsed.session_order.is_empty() {
            parsed.session_order.clone()
        } else {
            parsed.sessions.keys().cloned().collect()
        };
        for k in parsed.sessions.keys() {
            if !names.contains(k) {
                names.push(k.clone());
            }
        }

        let mut imported = 0usize;
        for name in names {
            let exists: Option<String> = self
                .conn
                .query_row("SELECT id FROM sessions WHERE name = ?1", params![name], |r| r.get(0))
                .optional()?;
            if exists.is_some() {
                continue;
            }
            let api = parsed
                .session_apis
                .get(&name)
                .cloned()
                .unwrap_or_else(|| default_api.clone());
            let model = parsed
                .session_models
                .get(&name)
                .cloned()
                .unwrap_or_default();
            let sess = self.create_session(&name, &api, &model)?;
            if let Some(ws) = parsed.session_workspaces.get(&name)
                && let Some(dir) = ws.get("dir").and_then(|v| v.as_str())
                && !dir.is_empty()
            {
                let pane_open = ws.get("pane_open").and_then(|v| v.as_bool()).unwrap_or(false);
                let active_doc = ws.get("active_doc").and_then(|v| v.as_str());
                self.update_session_workspace(&sess.id, Some(dir), pane_open, active_doc)?;
            }
            if let Some(msgs) = parsed.session_messages.get(&name) {
                for m in msgs {
                    if !m.content.trim().is_empty() {
                        self.append_turn(&sess.id, &m.role, &m.content, "", &model)?;
                    }
                }
            } else if let Some(transcript) = parsed.sessions.get(&name)
                && !transcript.trim().is_empty()
            {
                self.append_turn(&sess.id, "assistant", transcript, "", &model)?;
            }
            imported += 1;
        }
        Ok(imported)
    }
}

#[derive(Debug, Deserialize)]
struct LegacyOllamaGuiConfig {
    #[serde(default)]
    api_base: Option<String>,
    #[serde(default)]
    sessions: HashMap<String, String>,
    #[serde(default)]
    session_order: Vec<String>,
    #[serde(default)]
    session_apis: HashMap<String, String>,
    #[serde(default)]
    session_models: HashMap<String, String>,
    #[serde(default)]
    session_messages: HashMap<String, Vec<LegacyMsg>>,
    #[serde(default)]
    session_workspaces: HashMap<String, serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct LegacyMsg {
    #[serde(default)]
    role: String,
    #[serde(default)]
    content: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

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

        store.rename_session(&s.id, "Roadmap").unwrap();
        let reloaded = store.list_sessions().unwrap();
        assert_eq!(reloaded[0].name, "Roadmap");
        assert!(!reloaded[0].thinking);
        assert!(reloaded[0].online);
        assert!(!reloaded[0].images);
        assert!(reloaded[0].comfy_enabled);

        store
            .update_session_api_base(&s.id, "http://192.168.1.50:11434/")
            .unwrap();
        let dup = store.duplicate_session(&s.id).unwrap();
        assert_eq!(dup.name, "Roadmap (2)");
        assert_eq!(dup.api_base, "http://192.168.1.50:11434");
        assert_eq!(store.list_turns(&dup.id).unwrap().len(), 2);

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
    fn imports_legacy_ollama_gui_json_idempotently() {
        let dir = TempDir::new().unwrap();
        let legacy_path = dir.path().join("ollama_gui.json");
        std::fs::write(
            &legacy_path,
            r#"{
                "api_base": "http://localhost:11434",
                "session_order": ["Alpha", "Beta"],
                "sessions": {"Alpha": "raw transcript", "Beta": "fallback text"},
                "session_models": {"Alpha": "gemma4:e4b"},
                "session_messages": {
                    "Alpha": [
                        {"role": "user", "content": "Hello Jinrai"},
                        {"role": "assistant", "content": "Ready at lightning speed"}
                    ]
                }
            }"#,
        )
        .unwrap();

        let store = JinraiStore::open(&dir.path().join("jinrai.db")).unwrap();
        let count1 = store.import_ollama_gui_json(&legacy_path).unwrap();
        assert_eq!(count1, 2);
        let count2 = store.import_ollama_gui_json(&legacy_path).unwrap();
        assert_eq!(count2, 0);

        let sessions = store.list_sessions().unwrap();
        assert_eq!(sessions.len(), 2);
        assert_eq!(sessions[0].name, "Alpha");
        assert_eq!(sessions[0].model, "gemma4:e4b");
        assert_eq!(store.list_turns(&sessions[0].id).unwrap().len(), 2);
    }
}
