use anyhow::{Context, Result, anyhow};
use chrono::Utc;
use regex::Regex;
use serde::{Deserialize, Serialize};
use similar::{ChangeTag, TextDiff};
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

pub const ALLOWED_EXTENSIONS: &[&str] = &[
    "md", "markdown", "txt", "rst", "org", "log", "json", "yaml", "yml", "toml", "csv", "tsv",
    "xlsx", "xls", "ods", "ini", "conf", "xml", "pdf", "html", "htm", "pptx", "odp", "docx",
    "odt",
];

pub const MAX_WORKSPACE_FILE_BYTES: u64 = 1_048_576; // 1 MiB for text docs
pub const MAX_PDF_FILE_BYTES: u64 = 50 * 1024 * 1024; // 50 MiB for read-only PDFs
pub const BACKUP_DIR_NAME: &str = ".jinrai-backups";
pub const WORKSPACE_TRASH_DIR_NAME: &str = ".jinrai-trash";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkspaceMode {
    Approval,
    Yolo,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceFileEntry {
    pub rel: String,
    pub size_bytes: u64,
    pub est_tokens: usize,
}

#[derive(Debug, Clone)]
pub struct DiffSummary {
    pub unified: String,
    pub added: usize,
    pub removed: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposedFileWrite {
    pub rel_path: String,
    pub new_content: String,
}

/// Creates a new subfolder safely inside `root` (blocks `..`, absolute paths, hidden folders, symlinks).
pub fn create_workspace_folder(root: &Path, rel_folder: &str) -> Result<(PathBuf, String)> {
    let canon_root = root
        .canonicalize()
        .with_context(|| format!("workspace root does not exist: {}", root.display()))?;
    let trimmed = rel_folder.trim().trim_matches('/');
    if trimmed.is_empty() {
        return Err(anyhow!("folder name cannot be empty"));
    }
    let rel = Path::new(trimmed);
    if rel.is_absolute()
        || rel
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::RootDir | Component::Prefix(_)))
    {
        return Err(anyhow!("path traversal outside workspace is blocked: {trimmed}"));
    }
    if has_hidden_component(rel) {
        return Err(anyhow!("hidden folders are blocked in workspace: {trimmed}"));
    }
    let target = canon_root.join(rel);
    std::fs::create_dir_all(&target)
        .with_context(|| format!("failed to create folder {trimmed}"))?;
    let canon = target.canonicalize()?;
    if !canon.starts_with(&canon_root) {
        return Err(anyhow!("folder escapes workspace root: {trimmed}"));
    }
    let rel_posix = canon
        .strip_prefix(&canon_root)?
        .to_string_lossy()
        .replace('\\', "/");
    Ok((canon, rel_posix))
}

/// Creates a new empty file safely inside `root` (defaults to `.md` if no extension provided).
/// Fails if the file already exists so existing documents are never silently clobbered.
pub fn create_empty_workspace_file(root: &Path, rel_path: &str) -> Result<(PathBuf, String)> {
    let mut name = rel_path.trim().trim_start_matches('/').to_string();
    if name.is_empty() {
        return Err(anyhow!("file name cannot be empty"));
    }
    if Path::new(&name).extension().is_none() {
        name.push_str(".md");
    }
    let (target, rel_posix) = resolve_workspace_path(root, &name, false)?;
    if target.exists() {
        return Err(anyhow!("workspace file already exists: {rel_posix}"));
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if crate::tables::TableFileKind::from_path(&target) == Some(crate::tables::TableFileKind::Xlsx) {
        let blank_wb = crate::tables::LoadedWorkbook {
            rel_path: rel_posix.clone(),
            kind: crate::tables::TableFileKind::Xlsx,
            delimited: None,
            sheets: vec![crate::tables::TableSheet::from_raw_rows(
                "Sheet1".to_string(),
                Vec::new(),
                true,
            )],
            total_bytes: 0,
            parse_ms: 0.0,
        };
        let bytes = crate::tables::write_workbook_xlsx_bytes(&blank_wb)?;
        std::fs::write(&target, bytes)?;
    } else {
        std::fs::write(&target, "")?;
    }
    Ok((target, rel_posix))
}

/// Returns the OS-appropriate default parent folder for Jinr.ai session workspaces:
/// - macOS: `~/Documents/jinrai`
/// - Linux: `$XDG_DOCUMENTS_DIR/jinrai` (typically `~/Documents/jinrai`)
/// - Windows: `%USERPROFILE%\Documents\jinrai` (via Windows Known Folders API)
pub fn default_workspaces_root() -> PathBuf {
    if let Some(user_dirs) = directories::UserDirs::new() {
        if let Some(docs) = user_dirs.document_dir() {
            return docs.join("jinrai");
        }
        return user_dirs.home_dir().join("Documents").join("jinrai");
    }
    if let Some(base_dirs) = directories::BaseDirs::new() {
        return base_dirs.data_local_dir().join("jinrai").join("workspaces");
    }
    std::env::temp_dir().join("jinrai")
}

/// Converts a session name into a clean, cross-platform folder slug safe on Linux, macOS, and Windows.
pub fn sanitize_workspace_session_slug(session_name: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = false;
    for ch in session_name.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if ch == '_' {
            slug.push('_');
            prev_dash = false;
        } else if !slug.is_empty() && !prev_dash {
            slug.push('-');
            prev_dash = true;
        }
    }
    let trimmed = slug.trim_matches(['-', '_', '.']).to_string();
    let base = if trimmed.is_empty() {
        "session".to_string()
    } else {
        trimmed.chars().take(64).collect()
    };
    let upper = base.to_ascii_uppercase();
    let is_win_reserved = matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    );
    if is_win_reserved {
        format!("ws-{base}")
    } else {
        base
    }
}

/// Migrates a session's default workspace subfolder (`<root>/<old_slug>/` -> `<root>/<new_slug>/`)
/// when a session is renamed, ONLY if `current_workspace_dir` is the session's default subfolder
/// inside `workspaces_root`. Custom user-attached folders outside `workspaces_root` are never moved.
/// Returns `Ok(Some(new_canonical_dir))` when migrated, or `Ok(None)` when unchanged.
pub fn rename_session_workspace_folder(
    workspaces_root: &Path,
    current_workspace_dir: &Path,
    old_session_name: &str,
    new_session_name: &str,
) -> Result<Option<PathBuf>> {
    let old_slug = sanitize_workspace_session_slug(old_session_name);
    let new_slug = sanitize_workspace_session_slug(new_session_name);
    if old_slug == new_slug {
        return Ok(None);
    }
    let expected_old = workspaces_root.join(&old_slug);
    let cur_canon = std::fs::canonicalize(current_workspace_dir)
        .unwrap_or_else(|_| current_workspace_dir.to_path_buf());
    let expected_old_canon =
        std::fs::canonicalize(&expected_old).unwrap_or_else(|_| expected_old.clone());
    if cur_canon != expected_old_canon {
        return Ok(None);
    }
    let new_dir = workspaces_root.join(&new_slug);
    if cur_canon.is_dir() {
        if !new_dir.exists() {
            if let Some(parent) = new_dir.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::rename(&cur_canon, &new_dir).with_context(|| {
                format!(
                    "failed to rename session workspace {} -> {}",
                    cur_canon.display(),
                    new_dir.display()
                )
            })?;
        } else {
            // Merge non-destructively if destination already exists; if old is now empty, remove it.
            for entry in std::fs::read_dir(&cur_canon)?.flatten() {
                let src = entry.path();
                if let Some(name) = src.file_name() {
                    let dst = new_dir.join(name);
                    if !dst.exists() {
                        let _ = std::fs::rename(&src, &dst);
                    }
                }
            }
            let _ = std::fs::remove_dir(&cur_canon);
        }
    } else {
        std::fs::create_dir_all(&new_dir)?;
    }
    let canon_new = std::fs::canonicalize(&new_dir).unwrap_or(new_dir);
    Ok(Some(canon_new))
}

/// Returns the default OS-native workspace folder path for a given session name.
pub fn default_session_workspace_dir(session_name: &str) -> PathBuf {
    default_workspaces_root().join(sanitize_workspace_session_slug(session_name))
}

/// Returns the default session workspace folder under a custom `workspaces_root`.
pub fn default_session_workspace_dir_in(workspaces_root: &Path, session_name: &str) -> PathBuf {
    workspaces_root.join(sanitize_workspace_session_slug(session_name))
}

/// Starter `example.md` seeded when creating a fresh session workspace.
pub fn build_starter_example_markdown(session_name: &str) -> String {
    let title = if session_name.trim().is_empty() {
        "Jinr.ai Workspace"
    } else {
        session_name.trim()
    };
    let (edit_k, yank_k, doc_cycle_k, deck_cycle_k, nav_k, insert_k, ai_k, approve_k, reject_k, send_k, zen_k) =
        if cfg!(target_os = "macos") {
            (
                "⌘⌥E",
                "⌘⌥⇧E",
                "⌘⌥[ / ]",
                "⌘⌥⇧[ / ]",
                "⌘⌥←/→/↑/↓",
                "⌘⌥.",
                "⌘⌥I",
                "⌘⌥Y",
                "⌘⌥N",
                "⌘Enter",
                "⌘⌥Z",
            )
        } else {
            (
                "Alt+E",
                "Alt+Shift+E",
                "Alt+[ / ]",
                "Alt+Shift+[ / ]",
                "Alt+←/→/↑/↓",
                "Alt+.",
                "Alt+I",
                "Alt+Y",
                "Alt+N",
                "Ctrl+Enter",
                "Ctrl+Alt+Z",
            )
        };
    format!(
        "# {title}\n\n\
Welcome to your Jinr.ai session workspace. Everything in this folder is live-indexed for quick navigation, surgical edits, and AI collaboration.\n\n\
## Quick Shortcuts\n\n\
- **Switch workspace files:** `{doc_cycle_k}` cycles through documents (`{deck_cycle_k}` cycles Deck views).\n\
- **Edit this file in Prompt:** `{edit_k}` (or `/edit example.md`) — press `{send_k}` to save back to disk.\n\
- **Yank just this section:** `{yank_k}` (or `/yank example.md::section[quick-shortcuts]`) — edits only this heading and splices cleanly back.\n\
- **Navigate structure:** `{nav_k}` steps across files, headings, table sheets/rows/cells, or JSON/YAML/XML keys; `{insert_k}` inserts the focused path into the Prompt.\n\
- **Open AI Drawer / Companion:** `{ai_k}` to run `/proofread`, `/grammar`, `/radar`, or rewrites (`tighten this`) on your Selection, Prompt draft, or open Document — review diffs with `{approve_k}` / `{reject_k}` without cluttering chat.\n\
- **Focus / Zen Mode:** `{zen_k}` for distraction-free writing with side-by-side reference docs and word-level redline diffs.\n\n\
## Working with AI & Files\n\n\
- **Ask AI to edit a file:** Start with `/write` (e.g. `/write expand the next steps below`). In Approval mode, review the inline diff and press `{approve_k}` to approve or `{reject_k}` to reject.\n\
- **Create new files:** Run `/new notes.md`, `/new budget.xlsx`, or `/scaffold story|business|novel`.\n\
- **Export anytime:** Run `/export pdf`, `/export docx`, or `/export html`, or click the Export icon in the Document header.\n\
- **Need all shortcuts?** Press `F1` or `Ctrl+/` (`⌘/` on macOS), or run `/guide <question>`.\n"
    )
}

/// Creates `<base_root>/<slug>` and seeds `example.md` if it does not already exist.
/// Returns `(canonical_workspace_dir, "example.md")`.
pub fn create_session_starter_workspace_in(
    base_root: &Path,
    session_name: &str,
) -> Result<(PathBuf, String)> {
    let slug = sanitize_workspace_session_slug(session_name);
    let ws_dir = base_root.join(&slug);
    std::fs::create_dir_all(&ws_dir)
        .with_context(|| format!("failed to create workspace folder {}", ws_dir.display()))?;
    let canon = ws_dir
        .canonicalize()
        .with_context(|| format!("failed to canonicalize {}", ws_dir.display()))?;
    let example_path = canon.join("example.md");
    if !example_path.exists() {
        let content = build_starter_example_markdown(session_name);
        std::fs::write(&example_path, content)
            .with_context(|| format!("failed to write starter {}", example_path.display()))?;
    }
    Ok((canon, "example.md".to_string()))
}

/// Creates `<Documents>/jinrai/<session_slug>` with a starter `example.md`.
pub fn create_session_starter_workspace(session_name: &str) -> Result<(PathBuf, String)> {
    create_session_starter_workspace_in(&default_workspaces_root(), session_name)
}

/// Conflict-free detection of whether a user prompt is asking the LLM to write/edit a Workspace document.
/// - Immune to image-prompt / ComfyUI crafting chats.
/// - Implicit section edits ("update the roadmap", "add a bullet") ONLY arm when Column 2 is open with an active doc.
pub fn detect_workspace_write_intent(
    prompt: &str,
    doc_col_open: bool,
    active_doc: Option<&str>,
) -> bool {
    static IMAGE_PROMPT_RE: OnceLock<Regex> = OnceLock::new();
    static EXPLICIT_RE: OnceLock<Regex> = OnceLock::new();
    static IMPLICIT_RE: OnceLock<Regex> = OnceLock::new();

    let img_re = IMAGE_PROMPT_RE.get_or_init(|| {
        Regex::new(r"(?i)\b(image\s+prompt|comfyui|prompt\s+card|render\s+this|aspect\s+ratio|same\s+seed|lora|cfg\s+scale|photorealistic|cinematic\s+lighting)\b").unwrap()
    });
    if img_re.is_match(prompt) {
        return false;
    }

    let explicit_re = EXPLICIT_RE.get_or_init(|| {
        Regex::new(
            r#"(?i)(?:^|\b)(?:save\s+(?:this|it|that|the\s+\w+|to|as|into|in)|save\s+(?:[^\n.?!]{0,80}\b)?(?:files?|docs?|documents?|notes?|spreadsheets?|workbooks?|workspace)\b|(?:write|export|dump|put|store)\s+(?:[^\n.?!]{0,80}\b)?(?:in|into|to)\s+(?:the\s+|my\s+|this\s+)?workspace\b|write\s+(?:this|it|that|a\s+|an\s+|the\s+|to|into|out)|(?:create|generate|make|build|scaffold|produce)\s+(?:(?:a|an|the|some|several|multiple|many|few|bunch|set|handful|couple|lot|lots|of|all|\d+|two|three|four|five|six|seven|eight|nine|ten|new|empty|blank|sample|example|test|dummy|starter|different|separate|markdown|json|ya?ml|toml|csv|tsv|xml|xlsx|text|data|and)\b[\s,]*)*(?:files?|documents?|spreadsheets?|workbooks?)\b|(?:create|generate|make|build|scaffold|write)\s+(?:[^\n.?!]{0,80}\b)?(?:in|into|to)\s+(?:the\s+|my\s+|this\s+)?workspace\b|create\s+(?:a\s+|an\s+|the\s+)?(?:new\s+|empty\s+|blank\s+)*(?:file|doc|document|note|notes|plan|roadmap|spec|outline|summary|markdown|[\w./-]+\.(?:md|txt|json|ya?ml|toml|xml|csv|tsv|xlsx))|(?:update|edit|change|rename|replace|rewrite|reword|revise|modify|fix|remove|delete|insert|add)\s+(?:the\s+|this\s+|that\s+)?(?:file|doc|document|[\w./-]+\.(?:md|txt|json|ya?ml|toml|xml|csv|tsv|xlsx))|(?:update|edit|change|rename|replace|rewrite|reword|revise|modify|fix|remove|delete|insert|add)\s+.*?\b(?:in|into|of|to)\s+[@`'"<]?[\w./-]+\.(?:md|txt|json|ya?ml|toml|xml|csv|tsv|xlsx)\b|append\s+.*\b(?:file|doc|document|\.(?:md|txt|json|ya?ml|toml|xml|csv|tsv|xlsx)))"#
        ).unwrap()
    });
    if explicit_re.is_match(prompt) {
        return true;
    }

    // Address-first workspace mutations (produced by clicking breadcrumbs or `Commit & Ask…`),
    // e.g. `business_plan_budget.xlsx::Projections.cell[B8]  add 1`,
    // `budget.xlsx::Sheet1.col[revenue] increase by 10%`, `notes.md::section[intro] tighten`.
    if prompt.contains("::") && !prompt.trim_end().ends_with('?') {
        static ADDR_ACTION_RE: OnceLock<Regex> = OnceLock::new();
        let addr_action_re = ADDR_ACTION_RE.get_or_init(|| {
            Regex::new(
                r"(?i)\b(?:add|subtract|minus|plus|multiply|divide|bump|increase|decrease|double|halve|set|change|update|edit|replace|fix|remove|delete|clear|zero|round|rewrite|reword|revise|modify|tighten|shorten|expand|polish|format|sort|append|prepend|insert|rename|make|put|fill)\b",
            )
            .unwrap()
        });
        if !crate::dataspace::extract_dataspace_addresses(prompt).is_empty()
            && addr_action_re.is_match(prompt)
        {
            return true;
        }
    }

    if doc_col_open && active_doc.is_some() {
        let implicit_re = IMPLICIT_RE.get_or_init(|| {
            Regex::new(
                r"(?i)(?:^|\b)(?:(?:update|edit|change|rename|replace|rewrite|reword|revise|modify|fix|correct|remove|delete|insert|set|increase|decrease|adjust|bump|append|prepend|clear|sort)\s+[^.!?\n]{0,100}\b(?:note|notes|plan|roadmap|spec|outline|title|heading|header|section|summary|intro|paragraph|line|lines|bullet|bullets|table|row|rows|column|columns|cell|cells|formula|sheet|spreadsheet|item|wording|typo|typos|doc|document|file|key|keys|value|values|field|fields|tag|tags|attribute|id|name|email|price|cost|rate|margin|revenue|budget|tier|status|chapter|scene|prose|text|content)\b|add\s+(?:a\s+|an\s+|the\s+|this\s+|\d+\s+to\s+)?(?:section|heading|title|bullet|bullets|item|line|paragraph|note|table|row|column|entry|field|key|value|tag)\b|(?:update|change|set|edit|fix|remove|delete)\s+(?:<[A-Za-z0-9_:-]+>|[A-Za-z_][A-Za-z0-9_-]*\.[A-Za-z0-9_.\[\]-]+|[A-Z]{1,3}\d{1,5})\b)|(?i)(?:^|(?:[.,;!\n]|(?:\b(?:and|then|please)))\s+)(?:update|change|replace|rename|rewrite|reword|set|adjust|bump|fix|edit)\s+[^\n]{1,100}?\s+(?:to|with|into|by|=)\s+\S"
            ).unwrap()
        });
        return implicit_re.is_match(prompt);
    }
    false
}

/// Detects explicit, unambiguous natural-language requests to roll back / undo / revert a
/// workspace document edit using Jinrai's `.jinrai-backups/` snapshots (zero-LLM Rust fast path).
///
/// Strict by design:
/// - Rejects questions (`?`, leading `how`/`what`/`why`/`can`/`could`/`should`/`do`/`did`),
///   slash commands (`/`), and multi-line prose.
/// - Requires either an explicit workspace filename/address paired with a rollback verb
///   (`"roll back business_plan_budget.xlsx"`, `"budget.xlsx undo"`, `"revert notes.md"`), OR
///   an explicit edit/document rollback phrase (`"undo the last edit"`, `"roll back the last
///   change"`, `"restore the previous version"`, `"revert this file"`) when an active doc exists.
///
/// Returns `Some(target_rel_opt)` when matched (`None` inner means use `active_doc`).
pub fn detect_natural_rollback_intent(
    prompt: &str,
    workspace_files: &[WorkspaceFileEntry],
    active_doc: Option<&str>,
) -> Option<Option<String>> {
    static QUESTION_START_RE: OnceLock<Regex> = OnceLock::new();
    static ROLLBACK_VERB_RE: OnceLock<Regex> = OnceLock::new();
    static EDIT_TARGET_RE: OnceLock<Regex> = OnceLock::new();

    let trimmed = prompt.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('/')
        || trimmed.contains('\n')
        || trimmed.ends_with('?')
        || trimmed.len() > 180
    {
        return None;
    }

    let q_re = QUESTION_START_RE.get_or_init(|| {
        Regex::new(
            r"(?i)^(?:how|what|why|when|where|who|which|can|could|would|should|is|are|do|does|did|will)\b",
        )
        .unwrap()
    });
    if q_re.is_match(trimmed) {
        return None;
    }

    let verb_re = ROLLBACK_VERB_RE.get_or_init(|| {
        Regex::new(r"(?i)\b(?:roll\s*back|rollback|revert|undo|restore)\b").unwrap()
    });
    if !verb_re.is_match(trimmed) {
        return None;
    }

    // Resolve explicit workspace target file if mentioned (via `file::...` or filename)
    let mentioned = crate::dataspace::extract_dataspace_addresses(trimmed)
        .into_iter()
        .find_map(|a| a.file)
        .or_else(|| find_mentioned_workspace_file(trimmed, workspace_files));

    if let Some(rel) = mentioned {
        return Some(Some(rel));
    }

    // Without an explicit filename, require an active doc AND clear edit/version/file wording
    // so creative prose like "undo the knot in the rope" never triggers a file restore.
    let _ = active_doc?;
    let target_re = EDIT_TARGET_RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b(?:last\s+(?:edit|change|save|write|update|modification)|previous\s+(?:version|backup|snapshot|state)|backup|snapshot|(?:this|the|that|my|active)\s+(?:file|doc|document|sheet|spreadsheet|workbook|table|change|edit))\b|^(?:please\s+)?(?:roll\s*back|rollback|undo|revert)(?:\s+(?:it|this|that|now))?[.!]?$",
        )
        .unwrap()
    });
    if target_re.is_match(trimmed) {
        return Some(None);
    }
    None
}

/// Finds a specific workspace file mentioned in `prompt` (by relative path or filename), e.g.
/// `Update the title in notes.md to new title.` -> `Some("notes.md")`.
pub fn find_mentioned_workspace_file(
    prompt: &str,
    files: &[WorkspaceFileEntry],
) -> Option<String> {
    if files.is_empty() || prompt.trim().is_empty() {
        return None;
    }
    let prompt_low = prompt.to_lowercase();
    // Prefer exact relative path match (longest first to avoid partial collisions)
    let mut by_len: Vec<&WorkspaceFileEntry> = files.iter().collect();
    by_len.sort_by(|a, b| b.rel.len().cmp(&a.rel.len()));
    for entry in &by_len {
        let rel_low = entry.rel.to_lowercase();
        if prompt_low.contains(&rel_low) {
            return Some(entry.rel.clone());
        }
    }
    // Fall back to unique basename match
    for entry in &by_len {
        if let Some(fname) = Path::new(&entry.rel).file_name().and_then(|n| n.to_str()) {
            let fn_low = fname.to_lowercase();
            if fn_low.len() >= 3 && prompt_low.contains(&fn_low) {
                return Some(entry.rel.clone());
            }
        }
    }
    // Tier 3: Unambiguous file stem / humanized name match at word boundaries
    // (e.g. "business plan budget" or "assumptions" -> `business_plan_budget.xlsx` / `assumptions.yaml`).
    // Only matches when length >= 4 and strictly 1 workspace file shares that stem so generic words never collide.
    let mut stem_candidates: Vec<(String, String)> = Vec::new();
    let mut stem_counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for entry in &by_len {
        if let Some(stem) = Path::new(&entry.rel).file_stem().and_then(|s| s.to_str()) {
            let raw_low = stem.to_lowercase();
            let human_low: String = raw_low
                .chars()
                .map(|c| if c == '_' || c == '-' { ' ' } else { c })
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            if raw_low.len() >= 4 {
                *stem_counts.entry(raw_low.clone()).or_insert(0) += 1;
                stem_candidates.push((raw_low.clone(), entry.rel.clone()));
            }
            if human_low.len() >= 4 && human_low != raw_low {
                *stem_counts.entry(human_low.clone()).or_insert(0) += 1;
                stem_candidates.push((human_low, entry.rel.clone()));
            }
        }
    }
    stem_candidates.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.0.cmp(&b.0)));
    let is_word_char = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let p_bytes = prompt_low.as_bytes();
    for (needle, rel) in stem_candidates {
        if stem_counts.get(&needle).copied().unwrap_or(0) != 1 {
            continue;
        }
        let mut search_from = 0usize;
        while let Some(pos) = prompt_low[search_from..].find(&needle) {
            let start = search_from + pos;
            let end = start + needle.len();
            let left_ok = start == 0 || !is_word_char(p_bytes[start - 1]);
            let right_ok = end == p_bytes.len() || !is_word_char(p_bytes[end]);
            if left_ok && right_ok {
                return Some(rel);
            }
            search_from = start + 1;
            while search_from < prompt_low.len() && !prompt_low.is_char_boundary(search_from) {
                search_from += 1;
            }
        }
    }
    None
}

/// Builds a concise system context message with preloaded active document contents so local Ollama models
/// respond in a single fast streaming pass without slow multi-turn tool discovery.
pub fn build_workspace_system_prompt(
    workspace_dir: Option<&Path>,
    active_doc_rel: Option<&str>,
    active_doc_content: Option<&str>,
    files: &[WorkspaceFileEntry],
    write_armed: bool,
) -> String {
    let mut sys = if let Some(dir) = workspace_dir {
        format!(
            "You are collaborating with the user inside their local Jinr.ai session workspace folder `{}` (Markdown, text, and data files). All relative paths in `jinrai-file` blocks resolve directly inside `{}` — never invent fictional directory names (such as `PlanningWorkspace/`) and never claim files were saved unless you emit `jinrai-file` blocks.\n",
            dir.display(),
            dir.display()
        )
    } else {
        String::from(
            "You are collaborating with the user inside their local Jinr.ai session workspace (Markdown, text, and data files). All relative paths in `jinrai-file` blocks resolve directly inside the attached workspace folder — never invent fictional directory names (such as `PlanningWorkspace/`) and never claim files were saved unless you emit `jinrai-file` blocks.\n",
        )
    };
    if !files.is_empty() {
        let listing = files
            .iter()
            .take(30)
            .map(|f| f.rel.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        sys.push_str(&format!("Workspace files: {listing}\n"));
    }
    if let (Some(rel), Some(content)) = (active_doc_rel, active_doc_content) {
        let capped = if content.len() > 24_000 {
            let mut end = 24_000;
            while !content.is_char_boundary(end) && end > 0 {
                end -= 1;
            }
            format!("{}…\n[truncated]", &content[..end])
        } else {
            content.to_string()
        };
        sys.push_str(&format!(
            "\nActive document `{rel}` (already preloaded — do not ask to read it):\n```markdown\n{capped}\n```\n"
        ));
    }
    let safe_hint = active_doc_rel
        .filter(|rel| !is_binary_workspace_path(Path::new(rel)));
    if write_armed {
        let target_hint = safe_hint.unwrap_or("notes.md");
        sys.push_str(&format!(
            "\nThe user requested a file update or new file(s). Do NOT pretend to call a tool (there is no `edit_workspace_file` tool). Instead, reply briefly explaining the change, then output EACH created or updated text file inside its own fenced block formatted EXACTLY like:\n````jinrai-file path=\"{target_hint}\"\n<full file content>\n````\nUse a 4-backtick outer fence (` ```` `) (or `~~~`) whenever the file itself contains triple-backtick (` ``` `) code blocks. You may output multiple `jinrai-file` blocks in one reply when creating or editing multiple files at once. Always include complete file contents (not partial diffs), only use relative paths inside the workspace, and NEVER emit `jinrai-file` for binary files (`.xlsx`, `.pdf`, `.docx`, `.pptx`—use `jinrai-table` JSON patches for `.xlsx`).\n"
        ));
    } else {
        let target_hint = safe_hint.unwrap_or("notes.md");
        sys.push_str(&format!(
            "\nIf the user asks you to create or edit text workspace files (such as `{target_hint}`), never claim you edited or saved them via a tool—output EACH complete text file inside its own fenced block formatted ` ````jinrai-file path=\"<relative_path>\" ` (using 4 backticks if the file contains ` ``` ` code blocks) so Jinrai can show the Approval/Diff queue and update the workspace. Never emit `jinrai-file` for binary files (`.xlsx`, `.pdf`, `.docx`, `.pptx`).\n"
        ));
    }
    sys.push_str(
        "Optional app actions: when the user explicitly asks to plot a chart, filter a table, jump to a location, pin a file, switch deck view, or export a document, you may include a compact fenced block ` ```jinrai-action ` containing one valid slash command per line (e.g. `/chart bar Product Revenue`, `/filter region=US`, `/go plan.md::section[goals]`, `/export pdf business`).\n",
    );
    sys
}

/// Creates one or more empty workspace files from a whitespace/comma-separated list (e.g. `a.md b.csv c.yaml`).
pub fn create_empty_workspace_files(workspace_dir: &Path, spec: &str) -> Result<Vec<String>> {
    let mut created = Vec::new();
    for raw_tok in spec.split(|c: char| c.is_whitespace() || c == ',') {
        let tok = raw_tok.trim().trim_matches('"').trim_matches('\'');
        if tok.is_empty() {
            continue;
        }
        let (_, norm) = create_empty_workspace_file(workspace_dir, tok)?;
        if !created.iter().any(|existing| existing == &norm) {
            created.push(norm);
        }
    }
    if created.is_empty() {
        return Err(anyhow!("specify one or more file names (e.g. /new plan.md financials.csv)"));
    }
    Ok(created)
}

/// Extracts ALL proposed file writes from an LLM reply (deduping repeated paths by keeping the latest block).
/// Supports ` ```jinrai-file path="..." `, ` ```jinrai-file:foo.md `, ` ```jinrai-file foo.md `,
/// and ` ```<lang> path="..." `.
pub fn extract_file_proposals(
    reply: &str,
    fallback_active_doc: Option<&str>,
) -> Vec<ProposedFileWrite> {
    extract_file_proposals_inner(reply, fallback_active_doc, false)
}

/// Like [`extract_file_proposals`], and when `allow_lang_fallback` is `true` (and no explicit
/// `jinrai-file` / `path=` blocks were found) also accepts a single full-document fenced block
/// matching the active document's language.
pub fn extract_file_proposals_with_fallback(
    reply: &str,
    fallback_active_doc: Option<&str>,
    allow_lang_fallback: bool,
) -> Vec<ProposedFileWrite> {
    extract_file_proposals_inner(reply, fallback_active_doc, allow_lang_fallback)
}

/// Strips extracted file-proposal blocks (`jinrai-file`, `path=`, legacy `<<<JINRAI_WRITE_FILE>>>`,
/// and — when `allow_lang_fallback` is true and no explicit proposal blocks exist — the matching
/// full-document fenced block) so concise AI commentary can be displayed cleanly beside a diff.
pub fn strip_file_proposal_blocks(
    reply: &str,
    fallback_active_doc: Option<&str>,
    allow_lang_fallback: bool,
) -> String {
    static PATH_RE: OnceLock<Regex> = OnceLock::new();
    let path_re = PATH_RE
        .get_or_init(|| Regex::new(r#"(?:path|file)\s*=\s*(?:"([^"]+)"|'([^']+)'|([^\s`]+))"#).unwrap());
    static MARKER_RE: OnceLock<Regex> = OnceLock::new();
    let marker_re = MARKER_RE.get_or_init(|| {
        Regex::new(r#"(?s)<<<JINRAI_WRITE_FILE\s+([^\n>]+)>>>\r?\n([\s\S]*?)<<<END_JINRAI_WRITE_FILE>>>"#)
            .unwrap()
    });

    let has_explicit = !extract_file_proposals_inner(reply, fallback_active_doc, false).is_empty();
    let strip_fallback = allow_lang_fallback && !has_explicit;
    let active_ext = fallback_active_doc
        .and_then(|rel| Path::new(rel).extension().and_then(|e| e.to_str()))
        .map(|e| e.to_ascii_lowercase());

    let mut out_lines: Vec<&str> = Vec::new();
    let mut lines = reply.lines().peekable();
    let mut stripped_one_fallback = false;

    while let Some(line) = lines.next() {
        let lead = line.bytes().take_while(|&b| b == b' ').count();
        let rest = if lead <= 3 { &line[lead..] } else { "" };
        let first = rest.chars().next();
        if let Some(ch @ ('`' | '~')) = first {
            let fence_len = rest.chars().take_while(|&c| c == ch).count();
            if fence_len >= 3 {
                let info = rest[fence_len..].trim();
                let is_table_or_splice =
                    info.starts_with("jinrai-table") || info.starts_with("jinrai-splice");
                let is_explicit = !is_table_or_splice
                    && (path_re.is_match(info) || info.starts_with("jinrai-file"));
                let is_lang_fallback = !is_table_or_splice
                    && !is_explicit
                    && strip_fallback
                    && !stripped_one_fallback
                    && active_ext.as_deref().is_some_and(|ext| {
                        let lang = info
                            .split_whitespace()
                            .next()
                            .unwrap_or("")
                            .to_ascii_lowercase();
                        matches!(
                            (ext, lang.as_str()),
                            ("md" | "markdown", "" | "md" | "markdown")
                                | ("txt", "" | "txt" | "text")
                                | ("json", "json")
                                | ("yaml" | "yml", "yaml" | "yml")
                                | ("toml", "toml")
                                | ("csv" | "tsv", "csv" | "tsv")
                                | ("xml", "xml")
                        )
                    });

                let mut block_lines = vec![line];
                let track_nested = fence_len == 3 && is_explicit;
                let mut inner_depth = 0usize;
                let mut closed = false;
                for inner in lines.by_ref() {
                    block_lines.push(inner);
                    let i_lead = inner.bytes().take_while(|&b| b == b' ').count();
                    let i_rest = if i_lead <= 3 { &inner[i_lead..] } else { "" };
                    let i_run = if i_rest.starts_with(ch) {
                        i_rest.chars().take_while(|&c| c == ch).count()
                    } else {
                        0
                    };
                    let i_after = if i_run > 0 { i_rest[i_run..].trim() } else { "" };
                    if i_run >= fence_len && i_after.is_empty() {
                        if inner_depth > 0 {
                            inner_depth -= 1;
                            continue;
                        }
                        closed = true;
                        break;
                    }
                    if track_nested && i_run >= 3 && !i_after.is_empty() {
                        inner_depth += 1;
                    }
                }
                if closed && (is_explicit || is_lang_fallback) {
                    if is_lang_fallback {
                        stripped_one_fallback = true;
                    }
                    continue;
                }
                out_lines.extend(block_lines);
                continue;
            }
        }
        out_lines.push(line);
    }

    let joined = out_lines.join("\n");
    let cleaned = marker_re.replace_all(&joined, "");
    // Collapse excess blank lines left behind by removed blocks
    let mut final_lines: Vec<&str> = Vec::new();
    let mut blank_run = 0usize;
    for l in cleaned.lines() {
        if l.trim().is_empty() {
            blank_run += 1;
            if blank_run <= 1 {
                final_lines.push("");
            }
        } else {
            blank_run = 0;
            final_lines.push(l);
        }
    }
    final_lines.join("\n").trim().to_string()
}

/// Extracts the first proposed file write from an LLM reply.
pub fn extract_file_proposal(
    reply: &str,
    fallback_active_doc: Option<&str>,
) -> Option<ProposedFileWrite> {
    extract_file_proposals_inner(reply, fallback_active_doc, false)
        .into_iter()
        .next()
}

/// Like [`extract_file_proposal`], allowing a single language-matched fallback block when armed.
pub fn extract_file_proposal_with_fallback(
    reply: &str,
    fallback_active_doc: Option<&str>,
    allow_lang_fallback: bool,
) -> Option<ProposedFileWrite> {
    extract_file_proposals_inner(reply, fallback_active_doc, allow_lang_fallback)
        .into_iter()
        .next()
}

/// CommonMark-aware fenced code block scanner used across Workspace, Structured, and Table extractors.
/// Supports 3+ backticks or `~~~`, up to 3 leading spaces, and nested inner fenced blocks inside `jinrai-file`.
pub(crate) fn scan_fenced_blocks(reply: &str) -> Vec<(String, String)> {
    scan_fenced_blocks_with_preceding(reply)
        .into_iter()
        .map(|(info, body, _)| (info, body))
        .collect()
}

/// Scans fenced code blocks along with up to 3 immediately preceding non-empty header/label lines
/// (used by multi-file fallback salvage when a model writes `### 1. \`stats.json\`\n\`\`\`json ...`).
fn scan_fenced_blocks_with_preceding(reply: &str) -> Vec<(String, String, Vec<String>)> {
    let mut blocks = Vec::new();
    let mut lines = reply.lines().peekable();
    let mut recent_non_empty: Vec<String> = Vec::new();
    let mut blank_streak = 0usize;

    while let Some(line) = lines.next() {
        let lead_spaces = line.bytes().take_while(|&b| b == b' ').count();
        let rest = if lead_spaces <= 3 {
            &line[lead_spaces..]
        } else {
            ""
        };
        let first = rest.chars().next();
        if let Some(ch @ ('`' | '~')) = first {
            let fence_len = rest.chars().take_while(|&c| c == ch).count();
            if fence_len >= 3 {
                let info = rest[fence_len..].trim().to_string();
                let track_nested = fence_len == 3
                    && (info.starts_with("jinrai-file")
                        || info.contains("path=")
                        || info.contains("file="));
                let mut inner_depth = 0usize;
                let mut body = String::new();
                let mut closed = false;

                for inner in lines.by_ref() {
                    let i_lead = inner.bytes().take_while(|&b| b == b' ').count();
                    let i_rest = if i_lead <= 3 { &inner[i_lead..] } else { "" };
                    let i_run = if i_rest.starts_with(ch) {
                        i_rest.chars().take_while(|&c| c == ch).count()
                    } else {
                        0
                    };
                    let i_after = if i_run > 0 { i_rest[i_run..].trim() } else { "" };

                    if i_run >= fence_len && i_after.is_empty() {
                        if inner_depth > 0 {
                            inner_depth -= 1;
                            body.push_str(inner.trim_end_matches('\r'));
                            body.push('\n');
                            continue;
                        }
                        closed = true;
                        break;
                    }
                    if track_nested && i_run >= 3 && !i_after.is_empty() {
                        inner_depth += 1;
                    }
                    body.push_str(inner.trim_end_matches('\r'));
                    body.push('\n');
                }
                if closed {
                    blocks.push((info, body, std::mem::take(&mut recent_non_empty)));
                } else {
                    recent_non_empty.clear();
                }
                blank_streak = 0;
                continue;
            }
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            blank_streak += 1;
            if blank_streak >= 3 {
                recent_non_empty.clear();
            }
        } else {
            blank_streak = 0;
            recent_non_empty.push(trimmed.to_string());
            if recent_non_empty.len() > 3 {
                recent_non_empty.remove(0);
            }
        }
    }
    blocks
}

/// Extracts a safe relative text/data workspace filename from a heading/label line directly above
/// a fenced code block (e.g. `### 1. \`body_massive_stats.json\``, `**notes.md**`, `File: plan.csv`).
/// Only matches writable text/data extensions (never binary `.xlsx`/`.pdf`/`.docx` or code files).
fn extract_heading_filename_for_fence(preceding: &[String], fence_lang: &str) -> Option<String> {
    static HEADING_FILE_RE: OnceLock<Regex> = OnceLock::new();
    let file_re = HEADING_FILE_RE.get_or_init(|| {
        Regex::new(r#"(?:^|[\s`"'(\[*#:-])([A-Za-z0-9][A-Za-z0-9_./-]{0,120}\.(?:md|markdown|txt|json|ya?ml|toml|csv|tsv|xml))(?:$|[\s`"')\]*:,.!?])"#)
            .unwrap()
    });
    let lang = fence_lang.to_ascii_lowercase();
    for line in preceding.iter().rev() {
        // Require the line to look like a heading, bold/numbered/bullet label, or `File:` label
        let looks_like_label = line.starts_with('#')
            || line.starts_with("**")
            || line.starts_with('`')
            || line.starts_with("- ")
            || line.starts_with("* ")
            || line.to_ascii_lowercase().starts_with("file:")
            || line.to_ascii_lowercase().starts_with("filename:")
            || line.to_ascii_lowercase().starts_with("path:")
            || line
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit());
        if !looks_like_label {
            continue;
        }
        if let Some(cap) = file_re.captures(line) {
            let cand = cap[1].trim().trim_start_matches("./").trim_start_matches('/');
            let p = Path::new(cand);
            if cand.is_empty()
                || cand.contains("..")
                || p.is_absolute()
                || has_hidden_component(p)
                || is_binary_workspace_path(p)
            {
                continue;
            }
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase())
                .unwrap_or_default();
            let lang_ok = matches!(
                (ext.as_str(), lang.as_str()),
                ("md" | "markdown", "" | "md" | "markdown" | "text" | "txt")
                    | ("txt", "" | "txt" | "text")
                    | ("json", "" | "json" | "jsonc")
                    | ("yaml" | "yml", "" | "yaml" | "yml")
                    | ("toml", "" | "toml")
                    | ("csv" | "tsv", "" | "csv" | "tsv" | "text" | "txt")
                    | ("xml", "" | "xml")
            );
            if lang_ok {
                return Some(cand.to_string());
            }
        }
    }
    None
}

fn extract_file_proposals_inner(
    reply: &str,
    fallback_active_doc: Option<&str>,
    allow_lang_fallback: bool,
) -> Vec<ProposedFileWrite> {
    static PATH_RE: OnceLock<Regex> = OnceLock::new();
    let path_re = PATH_RE
        .get_or_init(|| Regex::new(r#"(?:path|file)\s*=\s*(?:"([^"]+)"|'([^']+)'|([^\s`]+))"#).unwrap());
    static MARKER_RE: OnceLock<Regex> = OnceLock::new();
    let marker_re = MARKER_RE.get_or_init(|| {
        Regex::new(r#"(?s)<<<JINRAI_WRITE_FILE\s+([^\n>]+)>>>\r?\n([\s\S]*?)<<<END_JINRAI_WRITE_FILE>>>"#)
            .unwrap()
    });

    let mut out: Vec<ProposedFileWrite> = Vec::new();
    let mut heading_fallbacks: Vec<ProposedFileWrite> = Vec::new();
    let mut fallback_cand: Option<ProposedFileWrite> = None;

    let push_or_replace = |list: &mut Vec<ProposedFileWrite>, rel: String, body: String| {
        if let Some(existing) = list.iter_mut().find(|p| p.rel_path == rel) {
            existing.new_content = body;
        } else {
            list.push(ProposedFileWrite {
                rel_path: rel,
                new_content: body,
            });
        }
    };

    for (info, body, preceding) in scan_fenced_blocks_with_preceding(reply) {
        let info = info.trim();
        let info_low = info.to_ascii_lowercase();
        if info_low.starts_with("jinrai-table")
            || info_low.starts_with("jinrai_table")
            || info_low.starts_with("jinrai-splice")
            || info_low.starts_with("jinrai_splice")
            || info_low.starts_with("jinrai-action")
            || info_low.starts_with("jinrai_action")
        {
            continue;
        }
        if let Some(pm) = path_re.captures(info) {
            let rel = pm
                .get(1)
                .or_else(|| pm.get(2))
                .or_else(|| pm.get(3))
                .map(|m| m.as_str().trim())
                .unwrap_or("");
            if !rel.is_empty() {
                push_or_replace(&mut out, rel.to_string(), body);
            }
        } else if info_low.starts_with("jinrai-file") || info_low.starts_with("jinrai_file") {
            let rest = &info["jinrai-file".len().min(info.len())..];
            let rest_trimmed = rest
                .trim()
                .trim_start_matches(':')
                .trim()
                .trim_matches('"')
                .trim_matches('\'');
            let rel = if !rest_trimmed.is_empty() {
                Some(rest_trimmed)
            } else {
                fallback_active_doc
            };
            if let Some(rel) = rel {
                push_or_replace(&mut out, rel.to_string(), body);
            }
        } else if allow_lang_fallback && out.is_empty() && !body.trim().is_empty() {
            let lang = info
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            // Tier 1 fallback: heading/label right above fence names a valid writable text/data file
            // (salvages multi-file LLM replies like `### 1. \`stats.json\`\n\`\`\`json ...`).
            if let Some(heading_rel) = extract_heading_filename_for_fence(&preceding, &lang) {
                push_or_replace(&mut heading_fallbacks, heading_rel, body);
            } else if fallback_cand.is_none()
                && let Some(active_rel) = fallback_active_doc
            {
                let ext = Path::new(active_rel)
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.to_ascii_lowercase())
                    .unwrap_or_default();
                let matches_ext = matches!(
                    (ext.as_str(), lang.as_str()),
                    ("md" | "markdown", "" | "md" | "markdown")
                        | ("txt", "" | "txt" | "text")
                        | ("json", "json")
                        | ("yaml" | "yml", "yaml" | "yml")
                        | ("toml", "toml")
                        | ("csv" | "tsv", "csv" | "tsv")
                        | ("xml", "xml")
                );
                if matches_ext {
                    fallback_cand = Some(ProposedFileWrite {
                        rel_path: active_rel.to_string(),
                        new_content: body,
                    });
                }
            }
        }
    }

    // Also accept legacy <<<JINRAI_WRITE_FILE path="...">>> ... <<<END_JINRAI_WRITE_FILE>>> markers
    for cap in marker_re.captures_iter(reply) {
        let meta = cap[1].trim();
        let body = cap[2].replace('\r', "");
        let rel = path_re
            .captures(meta)
            .and_then(|pm| pm.get(1).or_else(|| pm.get(2)).or_else(|| pm.get(3)))
            .map(|m| m.as_str().trim())
            .or(fallback_active_doc);
        if let Some(rel) = rel
            && !rel.is_empty()
        {
            push_or_replace(&mut out, rel.to_string(), body);
        }
    }

    if !out.is_empty() {
        out
    } else if !heading_fallbacks.is_empty() {
        heading_fallbacks
    } else {
        fallback_cand.into_iter().collect()
    }
}

fn is_allowed_extension(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    ALLOWED_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str())
}

fn has_hidden_component(rel: &Path) -> bool {
    rel.components().any(|c| match c {
        Component::Normal(os) => os.to_string_lossy().starts_with('.'),
        _ => false,
    })
}

/// Strictly validates and resolves `rel_path` inside `root` for allowed Markdown/text/data files.
/// Blocks `..`, absolute escapes, symlinks leaving `root`, hidden dotfiles/dotdirs, and code files.
pub fn resolve_workspace_path(
    root: &Path,
    rel_path: &str,
    must_exist: bool,
) -> Result<(PathBuf, String)> {
    let canon_root = root
        .canonicalize()
        .with_context(|| format!("workspace root does not exist: {}", root.display()))?;
    let trimmed = rel_path.trim().trim_start_matches('/');
    if trimmed.is_empty() {
        return Err(anyhow!("empty workspace file path"));
    }
    let rel = Path::new(trimmed);
    if rel.is_absolute()
        || rel
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::RootDir | Component::Prefix(_)))
    {
        return Err(anyhow!("path traversal outside workspace is blocked: {trimmed}"));
    }
    if has_hidden_component(rel) {
        return Err(anyhow!("hidden files/folders are blocked in workspace: {trimmed}"));
    }
    if !is_allowed_extension(rel) {
        return Err(anyhow!(
            "unsupported file type (allowed: Markdown, text, and data files): {trimmed}"
        ));
    }

    let joined = canon_root.join(rel);
    if joined.exists() || joined.symlink_metadata().is_ok() {
        let canon_target = joined
            .canonicalize()
            .with_context(|| format!("failed to canonicalize {trimmed}"))?;
        if !canon_target.starts_with(&canon_root) {
            return Err(anyhow!("symlink escape outside workspace is blocked: {trimmed}"));
        }
        if canon_target.is_dir() {
            return Err(anyhow!("target is a directory, not a file: {trimmed}"));
        }
        let rel_posix = canon_target
            .strip_prefix(&canon_root)?
            .to_string_lossy()
            .replace('\\', "/");
        return Ok((canon_target, rel_posix));
    }

    if must_exist {
        return Err(anyhow!("workspace file not found: {trimmed}"));
    }

    // Walk nearest existing ancestor to ensure no symlinked directory points outside root
    let mut ancestor = joined.parent();
    while let Some(anc) = ancestor {
        if anc.exists() {
            let canon_anc = anc.canonicalize()?;
            if !canon_anc.starts_with(&canon_root) {
                return Err(anyhow!("ancestor symlink escapes workspace: {trimmed}"));
            }
            break;
        }
        ancestor = anc.parent();
    }

    let rel_posix = rel.to_string_lossy().replace('\\', "/");
    Ok((joined, rel_posix))
}

pub fn list_workspace_files(root: &Path, max_files: usize) -> Result<Vec<WorkspaceFileEntry>> {
    let canon_root = root.canonicalize()?;
    let mut entries = Vec::new();
    collect_files(&canon_root, &canon_root, max_files, &mut entries)?;
    entries.sort_by(|a, b| a.rel.to_lowercase().cmp(&b.rel.to_lowercase()));
    Ok(entries)
}

fn collect_files(
    root: &Path,
    dir: &Path,
    max_files: usize,
    out: &mut Vec<WorkspaceFileEntry>,
) -> Result<()> {
    if out.len() >= max_files {
        return Ok(());
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Ok(());
    };
    for item in rd.flatten() {
        if out.len() >= max_files {
            break;
        }
        let path = item.path();
        let name = item.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            collect_files(root, &path, max_files, out)?;
        } else if meta.is_file() && is_allowed_extension(&path) {
            if let Ok(rel) = path.strip_prefix(root) {
                let size_bytes = meta.len();
                out.push(WorkspaceFileEntry {
                    rel: rel.to_string_lossy().replace('\\', "/"),
                    size_bytes,
                    est_tokens: (size_bytes as usize) / 4,
                });
            }
        }
    }
    Ok(())
}

pub fn read_workspace_file(root: &Path, rel_path: &str) -> Result<(String, String)> {
    let (canon, rel_posix) = resolve_workspace_path(root, rel_path, true)?;
    let meta = std::fs::metadata(&canon)?;
    if meta.len() > MAX_WORKSPACE_FILE_BYTES {
        return Err(anyhow!(
            "file exceeds 1 MiB workspace limit ({} bytes): {rel_posix}",
            meta.len()
        ));
    }
    let content = std::fs::read_to_string(&canon)
        .with_context(|| format!("failed to read UTF-8 file {rel_posix}"))?;
    Ok((rel_posix, content))
}

/// Maximum rolling snapshots retained per file inside `.jinrai-backups/`.
pub const MAX_BACKUPS_PER_FILE: usize = 30;

/// Provenance tag embedded into `.jinrai-backups/` snapshot filenames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackupSource {
    AiEdit,
    AiYolo,
    ManualEdit,
    TableEdit,
    Restore,
    Snapshot,
}

impl BackupSource {
    pub fn tag(self) -> &'static str {
        match self {
            Self::AiEdit => "ai",
            Self::AiYolo => "yolo",
            Self::ManualEdit => "edit",
            Self::TableEdit => "table",
            Self::Restore => "restore",
            Self::Snapshot => "snap",
        }
    }

    pub fn from_tag(tag: &str) -> Option<Self> {
        match tag.trim().to_ascii_lowercase().as_str() {
            "ai" => Some(Self::AiEdit),
            "yolo" => Some(Self::AiYolo),
            "edit" | "manual" => Some(Self::ManualEdit),
            "table" => Some(Self::TableEdit),
            "restore" => Some(Self::Restore),
            "snap" | "snapshot" => Some(Self::Snapshot),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::AiEdit => "AI Edit",
            Self::AiYolo => "AI YOLO",
            Self::ManualEdit => "Manual",
            Self::TableEdit => "Table Edit",
            Self::Restore => "Pre-Restore",
            Self::Snapshot => "Snapshot",
        }
    }
}

#[derive(Debug, Clone)]
pub struct FileBackupEntry {
    pub file_name: String,
    pub path: PathBuf,
    pub sort_key: String,
    pub timestamp_display: String,
    pub source: BackupSource,
    pub size_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct BackupDiffPreview {
    pub rel_path: String,
    pub backup_name: String,
    pub diff: DiffSummary,
    pub is_binary_table: bool,
}

#[derive(Debug, Clone)]
pub struct RestoreOutcome {
    pub rel_path: String,
    pub restored_from: String,
    pub pre_restore_backup: Option<PathBuf>,
}

/// Copies `target` into `<root>/.jinrai-backups/<ts>__<source>__<safe_rel>` and prunes older
/// snapshots for that file beyond `MAX_BACKUPS_PER_FILE`.
pub fn create_file_backup_snapshot(
    root: &Path,
    target: &Path,
    rel_posix: &str,
    source: BackupSource,
) -> Result<PathBuf> {
    let backup_root = root.canonicalize()?.join(BACKUP_DIR_NAME);
    std::fs::create_dir_all(&backup_root)?;
    let safe_name = rel_posix.replace('/', "__");
    let ts = Utc::now().format("%Y%m%d_%H%M%S_%3f");
    let backup_path = backup_root.join(format!("{ts}__{}__{safe_name}", source.tag()));
    std::fs::copy(target, &backup_path)?;
    prune_old_file_backups(root, rel_posix, MAX_BACKUPS_PER_FILE);
    Ok(backup_path)
}

fn parse_backup_filename_for_file(file_name: &str, safe_name: &str) -> Option<(String, BackupSource)> {
    // 1. New provenance format: `<YYYYMMDD_HHMMSS_fff>__<tag>__<safe_name>`
    let suffix_tagged = format!("__{safe_name}");
    if let Some(prefix) = file_name.strip_suffix(&suffix_tagged) {
        if let Some((ts_part, tag_part)) = prefix.rsplit_once("__")
            && let Some(src) = BackupSource::from_tag(tag_part)
            && is_backup_ts_prefix(ts_part)
        {
            return Some((ts_part.to_string(), src));
        }
        // 2. Legacy table format: `<YYYYMMDD_HHMMSS_fff>__<safe_name>`
        if is_backup_ts_prefix(prefix) {
            return Some((prefix.to_string(), BackupSource::TableEdit));
        }
    }
    // 3. Legacy text format: `<YYYYMMDD_HHMMSS>_<safe_name>`
    let suffix_legacy = format!("_{safe_name}");
    if let Some(prefix) = file_name.strip_suffix(&suffix_legacy)
        && is_backup_ts_prefix(prefix)
    {
        return Some((prefix.to_string(), BackupSource::Snapshot));
    }
    None
}

fn is_backup_ts_prefix(s: &str) -> bool {
    let b = s.as_bytes();
    (b.len() == 15 || b.len() == 19)
        && b[..8].iter().all(u8::is_ascii_digit)
        && b[8] == b'_'
        && b[9..15].iter().all(u8::is_ascii_digit)
        && (b.len() == 15 || (b[15] == b'_' && b[16..19].iter().all(u8::is_ascii_digit)))
}

fn format_backup_ts_display(ts: &str) -> String {
    if ts.len() >= 15 {
        let y = &ts[0..4];
        let mo = &ts[4..6];
        let d = &ts[6..8];
        let h = &ts[9..11];
        let mi = &ts[11..13];
        let s = &ts[13..15];
        format!("{y}-{mo}-{d} {h}:{mi}:{s}")
    } else {
        ts.to_string()
    }
}

/// Lists all rolling `.jinrai-backups/` snapshots for `rel_path`, sorted newest-first.
pub fn list_file_backups(root: &Path, rel_path: &str) -> Result<Vec<FileBackupEntry>> {
    let (_, rel_posix) = resolve_workspace_path(root, rel_path, false)?;
    let backup_root = root.canonicalize()?.join(BACKUP_DIR_NAME);
    if !backup_root.is_dir() {
        return Ok(Vec::new());
    }
    let safe_name = rel_posix.replace('/', "__");
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(&backup_root)? {
        let Ok(entry) = entry else { continue };
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some((ts_part, source)) = parse_backup_filename_for_file(name, &safe_name) else {
            continue;
        };
        let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
        let sort_key = if ts_part.len() == 15 {
            format!("{ts_part}_000")
        } else {
            ts_part.clone()
        };
        entries.push(FileBackupEntry {
            file_name: name.to_string(),
            path,
            sort_key,
            timestamp_display: format_backup_ts_display(&ts_part),
            source,
            size_bytes,
        });
    }
    entries.sort_by(|a, b| b.sort_key.cmp(&a.sort_key).then_with(|| b.file_name.cmp(&a.file_name)));
    Ok(entries)
}

fn prune_old_file_backups(root: &Path, rel_posix: &str, keep: usize) {
    if let Ok(entries) = list_file_backups(root, rel_posix) {
        for stale in entries.into_iter().skip(keep) {
            let _ = std::fs::remove_file(&stale.path);
        }
    }
}

/// Computes the exact diff that restoring `backup_path` onto the current `rel_path` would apply
/// (`current -> snapshot`). Handles both UTF-8 text files and binary Excel workbooks (`.xlsx`).
pub fn diff_file_against_backup(
    root: &Path,
    rel_path: &str,
    backup_path: &Path,
) -> Result<BackupDiffPreview> {
    let (target, rel_posix) = resolve_workspace_path(root, rel_path, false)?;
    let backup_root = root.canonicalize()?.join(BACKUP_DIR_NAME).canonicalize()?;
    let canon_bak = backup_path
        .canonicalize()
        .with_context(|| format!("backup not found: {}", backup_path.display()))?;
    if !canon_bak.starts_with(&backup_root) {
        anyhow::bail!("backup path escapes {BACKUP_DIR_NAME}");
    }
    let backup_name = canon_bak
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("backup")
        .to_string();

    if crate::tables::is_excel_path(Path::new(&rel_posix)) {
        let cur_repr = if target.is_file() {
            crate::tables::load_workbook_file(&target, &rel_posix, None)
                .map(|wb| crate::tables::workbook_diff_representation(&wb))
                .unwrap_or_default()
        } else {
            String::new()
        };
        let bak_repr = crate::tables::load_workbook_file(&canon_bak, &rel_posix, None)
            .map(|wb| crate::tables::workbook_diff_representation(&wb))
            .with_context(|| format!("failed to inspect workbook snapshot {backup_name}"))?;
        let diff = unified_diff(&cur_repr, &bak_repr, &rel_posix);
        return Ok(BackupDiffPreview {
            rel_path: rel_posix,
            backup_name,
            diff,
            is_binary_table: true,
        });
    }

    let cur_text = if target.is_file() {
        std::fs::read_to_string(&target).unwrap_or_default()
    } else {
        String::new()
    };
    let bak_text = std::fs::read_to_string(&canon_bak)
        .with_context(|| format!("failed to read snapshot {backup_name}"))?;
    let diff = unified_diff(&cur_text, &bak_text, &rel_posix);
    Ok(BackupDiffPreview {
        rel_path: rel_posix,
        backup_name,
        diff,
        is_binary_table: false,
    })
}

/// Verifies a backup snapshot file has intact container magic bytes for binary formats
/// (ZIP `PK\x03\x04` for `.xlsx`/`.ods`/`.docx`/`.odt`/`.pptx`/`.odp`, `%PDF` for `.pdf`)
/// so rollback never restores a corrupted snapshot and `Pre-Restore` never pollutes history
/// with corrupt binary garbage.
pub fn is_valid_backup_snapshot(path: &Path, rel_path: &str) -> bool {
    if !path.is_file() {
        return false;
    }
    let Some(ext) = Path::new(rel_path).extension().and_then(|e| e.to_str()) else {
        return true;
    };
    let ext_low = ext.to_ascii_lowercase();
    if matches!(
        ext_low.as_str(),
        "xlsx" | "xlsm" | "ods" | "docx" | "odt" | "pptx" | "odp" | "zip"
    ) {
        let Ok(mut f) = std::fs::File::open(path) else {
            return false;
        };
        let mut magic = [0u8; 4];
        use std::io::Read as _;
        return f.read_exact(&mut magic).is_ok() && magic == [0x50, 0x4B, 0x03, 0x04];
    }
    if ext_low == "pdf" {
        let Ok(mut f) = std::fs::File::open(path) else {
            return false;
        };
        let mut magic = [0u8; 4];
        use std::io::Read as _;
        return f.read_exact(&mut magic).is_ok() && &magic == b"%PDF";
    }
    true
}

/// Restores `rel_path` from `backup_path` (path-jailed inside `.jinrai-backups/`).
/// Always snapshots the current file first with `BackupSource::Restore` (when valid) so the
/// restore itself is undoable without polluting `.jinrai-backups/` with corrupt binary files.
pub fn restore_file_from_backup(
    root: &Path,
    rel_path: &str,
    backup_path: &Path,
) -> Result<RestoreOutcome> {
    let (target, rel_posix) = resolve_workspace_path(root, rel_path, false)?;
    let backup_root = root.canonicalize()?.join(BACKUP_DIR_NAME).canonicalize()?;
    let canon_bak = backup_path
        .canonicalize()
        .with_context(|| format!("backup not found: {}", backup_path.display()))?;
    if !canon_bak.starts_with(&backup_root) {
        anyhow::bail!("backup path escapes {BACKUP_DIR_NAME}");
    }
    let bytes = std::fs::read(&canon_bak)
        .with_context(|| format!("failed to read snapshot {}", canon_bak.display()))?;
    let pre_restore_backup = if target.is_file() && is_valid_backup_snapshot(&target, &rel_posix) {
        let cur_bytes = std::fs::read(&target).unwrap_or_default();
        if cur_bytes != bytes {
            create_file_backup_snapshot(root, &target, &rel_posix, BackupSource::Restore).ok()
        } else {
            None
        }
    } else {
        None
    };
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&target, &bytes)
        .with_context(|| format!("failed to restore {rel_posix}"))?;
    let restored_from = canon_bak
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("backup")
        .to_string();
    Ok(RestoreOutcome {
        rel_path: rel_posix,
        restored_from,
        pre_restore_backup,
    })
}

/// A recoverable Workspace file currently sitting in `<workspace>/.jinrai-trash/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashedWorkspaceFile {
    pub trash_name: String,
    pub orig_rel: String,
    pub trash_path: PathBuf,
    pub size_bytes: u64,
    pub est_tokens: usize,
    pub trashed_unix_secs: u64,
}

const TRASH_SLASH_ENC: &str = "__SLASH__";

fn encode_trash_rel(rel_posix: &str) -> String {
    rel_posix.replace('/', TRASH_SLASH_ENC)
}

fn decode_trash_rel(encoded: &str) -> String {
    encoded.replace(TRASH_SLASH_ENC, "/")
}

/// Moves a workspace file safely into `<workspace>/.jinrai-trash/<unix_secs>__<encoded_rel>`
/// (recoverable!). Enforces workspace path jail so files outside `root` can never be touched.
pub fn trash_workspace_file(root: &Path, rel_path: &str) -> Result<TrashedWorkspaceFile> {
    let (canon_target, rel_posix) = resolve_workspace_path(root, rel_path, true)?;
    let canon_root = root.canonicalize()?;
    let size_bytes = std::fs::metadata(&canon_target).map(|m| m.len()).unwrap_or(0);
    let trash_dir = canon_root.join(WORKSPACE_TRASH_DIR_NAME);
    std::fs::create_dir_all(&trash_dir)?;

    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let encoded = encode_trash_rel(&rel_posix);
    let mut trash_name = format!("{ts}__{encoded}");
    let mut dest = trash_dir.join(&trash_name);
    let mut suffix = 2usize;
    while dest.exists() {
        trash_name = format!("{ts}_{suffix}__{encoded}");
        dest = trash_dir.join(&trash_name);
        suffix += 1;
    }

    std::fs::rename(&canon_target, &dest)
        .or_else(|_| {
            std::fs::copy(&canon_target, &dest)?;
            std::fs::remove_file(&canon_target)
        })
        .with_context(|| format!("failed to move {rel_posix} to Workspace Trash"))?;

    Ok(TrashedWorkspaceFile {
        trash_name,
        orig_rel: rel_posix,
        trash_path: dest,
        size_bytes,
        est_tokens: (size_bytes as usize) / 4,
        trashed_unix_secs: ts,
    })
}

/// Lists all recoverable files in `<workspace>/.jinrai-trash/`, sorted newest-first.
pub fn list_workspace_trash(root: &Path) -> Vec<TrashedWorkspaceFile> {
    let trash_dir = root.join(WORKSPACE_TRASH_DIR_NAME);
    let Ok(rd) = std::fs::read_dir(&trash_dir) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for entry in rd.flatten() {
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_file() {
            continue;
        }
        let trash_name = entry.file_name().to_string_lossy().to_string();
        let (ts, orig_rel) = match trash_name.split_once("__") {
            Some((ts_part, enc_rel)) => {
                let ts_num = ts_part
                    .split('_')
                    .next()
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(0);
                (ts_num, decode_trash_rel(enc_rel))
            }
            None => (0, trash_name.clone()),
        };
        let size_bytes = meta.len();
        items.push(TrashedWorkspaceFile {
            trash_name,
            orig_rel,
            trash_path: path,
            size_bytes,
            est_tokens: (size_bytes as usize) / 4,
            trashed_unix_secs: ts,
        });
    }
    items.sort_by(|a, b| {
        b.trashed_unix_secs
            .cmp(&a.trashed_unix_secs)
            .then_with(|| a.orig_rel.to_lowercase().cmp(&b.orig_rel.to_lowercase()))
    });
    items
}

/// Counts recoverable files currently sitting in `<workspace>/.jinrai-trash/`.
pub fn count_workspace_trash(root: &Path) -> usize {
    list_workspace_trash(root).len()
}

/// Restores a trashed file from `<workspace>/.jinrai-trash/` back to its original relative path
/// (creating parent folders as needed and deduping with `_restored` if a file already exists there).
pub fn restore_trashed_workspace_file(root: &Path, trash_path: &Path) -> Result<String> {
    let canon_root = root.canonicalize()?;
    let trash_dir = canon_root.join(WORKSPACE_TRASH_DIR_NAME).canonicalize()?;
    let canon_src = trash_path.canonicalize()?;
    if !canon_src.starts_with(&trash_dir) || !canon_src.is_file() {
        return Err(anyhow!("file is not inside Workspace Trash"));
    }
    let fname = canon_src
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| anyhow!("invalid trashed filename"))?;
    let orig_rel = fname
        .split_once("__")
        .map(|(_, enc)| decode_trash_rel(enc))
        .unwrap_or_else(|| fname.to_string());

    let (mut dest, mut final_rel) = resolve_workspace_path(&canon_root, &orig_rel, false)?;
    if dest.exists() {
        let p = Path::new(&orig_rel);
        let parent = p.parent().and_then(|pp| pp.to_str()).unwrap_or("");
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
        let mut n = 1usize;
        loop {
            let cand_name = if ext.is_empty() {
                if n == 1 {
                    format!("{stem}_restored")
                } else {
                    format!("{stem}_restored_{n}")
                }
            } else if n == 1 {
                format!("{stem}_restored.{ext}")
            } else {
                format!("{stem}_restored_{n}.{ext}")
            };
            let cand_rel = if parent.is_empty() {
                cand_name
            } else {
                format!("{parent}/{cand_name}")
            };
            let (cand_dest, cand_posix) = resolve_workspace_path(&canon_root, &cand_rel, false)?;
            if !cand_dest.exists() {
                dest = cand_dest;
                final_rel = cand_posix;
                break;
            }
            n += 1;
        }
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::rename(&canon_src, &dest)
        .or_else(|_| {
            std::fs::copy(&canon_src, &dest)?;
            std::fs::remove_file(&canon_src)
        })
        .with_context(|| format!("failed to restore {final_rel} from Workspace Trash"))?;
    Ok(final_rel)
}

/// Permanently deletes a single file inside `<workspace>/.jinrai-trash/`.
pub fn delete_trashed_workspace_file(root: &Path, trash_path: &Path) -> Result<()> {
    let canon_root = root.canonicalize()?;
    let trash_dir = canon_root.join(WORKSPACE_TRASH_DIR_NAME).canonicalize()?;
    let canon_src = trash_path.canonicalize()?;
    if !canon_src.starts_with(&trash_dir) || !canon_src.is_file() {
        return Err(anyhow!("refusing to delete file outside Workspace Trash"));
    }
    std::fs::remove_file(&canon_src)?;
    Ok(())
}

/// Permanently deletes all files inside `<workspace>/.jinrai-trash/`. Returns count deleted.
pub fn empty_workspace_trash(root: &Path) -> Result<usize> {
    let items = list_workspace_trash(root);
    let mut deleted = 0usize;
    for item in items {
        if delete_trashed_workspace_file(root, &item.trash_path).is_ok() {
            deleted += 1;
        }
    }
    Ok(deleted)
}

pub fn write_workspace_file(
    root: &Path,
    rel_path: &str,
    new_content: &str,
    create_backup: bool,
) -> Result<(String, DiffSummary)> {
    write_workspace_file_with_source(
        root,
        rel_path,
        new_content,
        create_backup,
        BackupSource::Snapshot,
    )
}

/// Returns `true` for binary document/archive/image workspace formats that MUST NEVER be
/// overwritten with plain UTF-8 text via `jinrai-file` or `write_workspace_file*`
/// (e.g., `.xlsx` must only be modified via `jinrai-table` surgical patches and `umya-spreadsheet`).
pub fn is_binary_workspace_path(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "xlsx"
            | "xlsm"
            | "xls"
            | "xlsb"
            | "ods"
            | "pdf"
            | "docx"
            | "odt"
            | "pptx"
            | "odp"
            | "png"
            | "jpg"
            | "jpeg"
            | "webp"
            | "gif"
            | "zip"
    )
}

pub fn write_workspace_file_with_source(
    root: &Path,
    rel_path: &str,
    new_content: &str,
    create_backup: bool,
    source: BackupSource,
) -> Result<(String, DiffSummary)> {
    let (target, rel_posix) = resolve_workspace_path(root, rel_path, false)?;
    if is_binary_workspace_path(&target) {
        return Err(anyhow!(
            "refusing plain-text write to binary file `{rel_posix}` (use `jinrai-table` surgical patches for Excel workbooks)"
        ));
    }
    let old_content = if target.is_file() {
        std::fs::read_to_string(&target).unwrap_or_default()
    } else {
        String::new()
    };

    if create_backup && target.is_file() && old_content != new_content {
        create_file_backup_snapshot(root, &target, &rel_posix, source)?;
    }

    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&target, new_content)
        .with_context(|| format!("failed to write {rel_posix}"))?;
    let diff = unified_diff(&old_content, new_content, &rel_posix);
    Ok((rel_posix, diff))
}

/// Resolution status for a single word-level editorial suggestion inside Zen Mode's
/// in-place Redline Sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedlineDecision {
    Pending,
    Accepted,
    Rejected,
}

/// One segment of an [`EditorialRedline`]: either unchanged prose or an atomic word/phrase
/// suggestion (`old` struck through inline -> `new` highlighted replacement).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RedlineSegment {
    Equal(String),
    Change {
        id: usize,
        old: String,
        new: String,
        decision: RedlineDecision,
    },
}

/// Word-level track-changes / editorial redline model for Zen Mode prose review.
/// Lossless by construction: rejecting all changes reproduces `old` verbatim, and accepting
/// all changes reproduces `new` verbatim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorialRedline {
    pub rel_path: Option<String>,
    pub segments: Vec<RedlineSegment>,
    pub change_count: usize,
}

impl EditorialRedline {
    /// Builds a clean, human-readable word-level editorial redline between `old` and `new`.
    /// Merges adjacent word replacements and short single-line whitespace bridges so phrase
    /// rewrites appear as one calm suggestion rather than noisy fragmented tokens.
    pub fn build(rel_path: Option<String>, old: &str, new: &str) -> Self {
        if old == new {
            return Self {
                rel_path,
                segments: if old.is_empty() {
                    Vec::new()
                } else {
                    vec![RedlineSegment::Equal(old.to_string())]
                },
                change_count: 0,
            };
        }

        enum RawSeg {
            Eq(String),
            Ch { old: String, new: String },
        }

        let diff = TextDiff::from_words(old, new);
        let mut raw: Vec<RawSeg> = Vec::new();
        for ch in diff.iter_all_changes() {
            let v = ch.value();
            match ch.tag() {
                ChangeTag::Equal => {
                    if let Some(RawSeg::Eq(prev)) = raw.last_mut() {
                        prev.push_str(v);
                    } else {
                        raw.push(RawSeg::Eq(v.to_string()));
                    }
                }
                ChangeTag::Delete => {
                    if let Some(RawSeg::Ch { old: prev_o, .. }) = raw.last_mut() {
                        prev_o.push_str(v);
                    } else {
                        raw.push(RawSeg::Ch {
                            old: v.to_string(),
                            new: String::new(),
                        });
                    }
                }
                ChangeTag::Insert => {
                    if let Some(RawSeg::Ch { new: prev_n, .. }) = raw.last_mut() {
                        prev_n.push_str(v);
                    } else {
                        raw.push(RawSeg::Ch {
                            old: String::new(),
                            new: v.to_string(),
                        });
                    }
                }
            }
        }

        // Coalesce `Ch + Eq(spaces-only, no newline) + Ch` into one natural phrase suggestion
        let mut merged: Vec<RawSeg> = Vec::with_capacity(raw.len());
        let mut i = 0;
        while i < raw.len() {
            if i + 2 < raw.len()
                && matches!(raw[i], RawSeg::Ch { .. })
                && let RawSeg::Eq(ref bridge) = raw[i + 1]
                && !bridge.contains('\n')
                && bridge.chars().all(|c| c.is_whitespace())
                && matches!(raw[i + 2], RawSeg::Ch { .. })
            {
                let (mut o, mut n) = match &raw[i] {
                    RawSeg::Ch { old, new } => (old.clone(), new.clone()),
                    _ => unreachable!(),
                };
                o.push_str(bridge);
                n.push_str(bridge);
                if let RawSeg::Ch { old: o2, new: n2 } = &raw[i + 2] {
                    o.push_str(o2);
                    n.push_str(n2);
                }
                if let Some(RawSeg::Ch { old: po, new: pn }) = merged.last_mut() {
                    po.push_str(&o);
                    pn.push_str(&n);
                } else {
                    merged.push(RawSeg::Ch { old: o, new: n });
                }
                i += 3;
                continue;
            }
            match &raw[i] {
                RawSeg::Eq(s) => {
                    if let Some(RawSeg::Eq(prev)) = merged.last_mut() {
                        prev.push_str(s);
                    } else {
                        merged.push(RawSeg::Eq(s.clone()));
                    }
                }
                RawSeg::Ch { old: o, new: n } => {
                    if let Some(RawSeg::Ch { old: po, new: pn }) = merged.last_mut() {
                        po.push_str(o);
                        pn.push_str(n);
                    } else {
                        merged.push(RawSeg::Ch {
                            old: o.clone(),
                            new: n.clone(),
                        });
                    }
                }
            }
            i += 1;
        }

        // Trim common leading/trailing whitespace out of changes back into Equal segments
        // so strikethrough hugs only the edited words themselves.
        let mut segments: Vec<RedlineSegment> = Vec::with_capacity(merged.len());
        let mut next_id = 0usize;
        let push_eq = |segs: &mut Vec<RedlineSegment>, s: &str| {
            if s.is_empty() {
                return;
            }
            if let Some(RedlineSegment::Equal(prev)) = segs.last_mut() {
                prev.push_str(s);
            } else {
                segs.push(RedlineSegment::Equal(s.to_string()));
            }
        };

        for seg in merged {
            match seg {
                RawSeg::Eq(s) => push_eq(&mut segments, &s),
                RawSeg::Ch { old: o, new: n } => {
                    if o == n {
                        push_eq(&mut segments, &o);
                        continue;
                    }
                    let lead_common: usize = o
                        .chars()
                        .zip(n.chars())
                        .take_while(|&(a, b)| a == b && !a.is_alphanumeric())
                        .map(|(a, _)| a.len_utf8())
                        .sum();
                    let o_rem = &o[lead_common..];
                    let n_rem = &n[lead_common..];
                    let trail_common: usize = o_rem
                        .chars()
                        .rev()
                        .zip(n_rem.chars().rev())
                        .take_while(|&(a, b)| a == b && !a.is_alphanumeric())
                        .map(|(a, _)| a.len_utf8())
                        .sum();
                    let o_core = &o_rem[..o_rem.len() - trail_common];
                    let n_core = &n_rem[..n_rem.len() - trail_common];
                    let lead = &o[..lead_common];
                    let trail = &o_rem[o_rem.len() - trail_common..];

                    push_eq(&mut segments, lead);
                    if o_core == n_core {
                        push_eq(&mut segments, o_core);
                    } else {
                        segments.push(RedlineSegment::Change {
                            id: next_id,
                            old: o_core.to_string(),
                            new: n_core.to_string(),
                            decision: RedlineDecision::Pending,
                        });
                        next_id += 1;
                    }
                    push_eq(&mut segments, trail);
                }
            }
        }

        Self {
            rel_path,
            segments,
            change_count: next_id,
        }
    }

    pub fn pending_ids(&self) -> Vec<usize> {
        self.segments
            .iter()
            .filter_map(|s| match s {
                RedlineSegment::Change {
                    id,
                    decision: RedlineDecision::Pending,
                    ..
                } => Some(*id),
                _ => None,
            })
            .collect()
    }

    pub fn pending_count(&self) -> usize {
        self.segments
            .iter()
            .filter(|s| {
                matches!(
                    s,
                    RedlineSegment::Change {
                        decision: RedlineDecision::Pending,
                        ..
                    }
                )
            })
            .count()
    }

    pub fn accepted_count(&self) -> usize {
        self.segments
            .iter()
            .filter(|s| {
                matches!(
                    s,
                    RedlineSegment::Change {
                        decision: RedlineDecision::Accepted,
                        ..
                    }
                )
            })
            .count()
    }

    pub fn get_change(&self, change_id: usize) -> Option<(&str, &str, RedlineDecision)> {
        self.segments.iter().find_map(|s| match s {
            RedlineSegment::Change {
                id,
                old,
                new,
                decision,
            } if *id == change_id => Some((old.as_str(), new.as_str(), *decision)),
            _ => None,
        })
    }

    pub fn set_decision(&mut self, change_id: usize, next: RedlineDecision) -> bool {
        for seg in &mut self.segments {
            if let RedlineSegment::Change { id, decision, .. } = seg
                && *id == change_id
            {
                *decision = next;
                return true;
            }
        }
        false
    }

    pub fn accept_all_pending(&mut self) {
        for seg in &mut self.segments {
            if let RedlineSegment::Change { decision, .. } = seg
                && *decision == RedlineDecision::Pending
            {
                *decision = RedlineDecision::Accepted;
            }
        }
    }

    pub fn reject_all_pending(&mut self) {
        for seg in &mut self.segments {
            if let RedlineSegment::Change { decision, .. } = seg
                && *decision == RedlineDecision::Pending
            {
                *decision = RedlineDecision::Rejected;
            }
        }
    }

    /// Materializes the current prose buffer: `Accepted` changes use `new`, while `Rejected`
    /// and still-`Pending` changes safely preserve `old`.
    pub fn materialize(&self) -> String {
        let mut out = String::new();
        for seg in &self.segments {
            match seg {
                RedlineSegment::Equal(s) => out.push_str(s),
                RedlineSegment::Change {
                    old,
                    new,
                    decision,
                    ..
                } => match decision {
                    RedlineDecision::Accepted => out.push_str(new),
                    RedlineDecision::Pending | RedlineDecision::Rejected => out.push_str(old),
                },
            }
        }
        out
    }
}

pub fn unified_diff(old: &str, new: &str, rel_label: &str) -> DiffSummary {
    let diff = TextDiff::from_lines(old, new);
    let mut added = 0usize;
    let mut removed = 0usize;
    for change in diff.iter_all_changes() {
        match change.tag() {
            ChangeTag::Insert => added += 1,
            ChangeTag::Delete => removed += 1,
            ChangeTag::Equal => {}
        }
    }
    let unified = diff
        .unified_diff()
        .context_radius(3)
        .header(&format!("a/{rel_label}"), &format!("b/{rel_label}"))
        .to_string();
    DiffSummary {
        unified,
        added,
        removed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn jail_blocks_traversal_hidden_and_code_files() {
        let dir = TempDir::new().unwrap();
        assert!(resolve_workspace_path(dir.path(), "../escape.md", false).is_err());
        assert!(resolve_workspace_path(dir.path(), ".secret.md", false).is_err());
        assert!(resolve_workspace_path(dir.path(), ".git/config.md", false).is_err());
        assert!(resolve_workspace_path(dir.path(), "script.py", false).is_err());
        assert!(resolve_workspace_path(dir.path(), "main.rs", false).is_err());
        assert!(resolve_workspace_path(dir.path(), "notes/plan.md", false).is_ok());
    }

    #[test]
    fn write_backup_list_and_diff_roundtrip() {
        let dir = TempDir::new().unwrap();
        let (rel, diff1) =
            write_workspace_file(dir.path(), "roadmap.md", "# Roadmap\n- Phase 0\n", true).unwrap();
        assert_eq!(rel, "roadmap.md");
        assert_eq!(diff1.added, 2);

        let (_, diff2) = write_workspace_file(
            dir.path(),
            "roadmap.md",
            "# Roadmap\n- Phase 0\n- Phase 1\n",
            true,
        )
        .unwrap();
        assert_eq!(diff2.added, 1);
        assert_eq!(diff2.removed, 0);
        assert!(diff2.unified.contains("+- Phase 1"));

        let files = list_workspace_files(dir.path(), 100).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].rel, "roadmap.md");

        let backups: Vec<_> = std::fs::read_dir(dir.path().join(BACKUP_DIR_NAME))
            .unwrap()
            .flatten()
            .collect();
        assert_eq!(backups.len(), 1);
    }

    #[test]
    fn folder_empty_file_intent_and_proposal_extraction() {
        let dir = TempDir::new().unwrap();
        let (_, folder_rel) = create_workspace_folder(dir.path(), "plans/q4").unwrap();
        assert_eq!(folder_rel, "plans/q4");
        assert!(create_workspace_folder(dir.path(), "../bad").is_err());

        let (_, file_rel) = create_empty_workspace_file(dir.path(), "plans/q4/launch").unwrap();
        assert_eq!(file_rel, "plans/q4/launch.md");
        // Refuses to overwrite existing file
        assert!(create_empty_workspace_file(dir.path(), "plans/q4/launch.md").is_err());

        // Write intent routing & ComfyUI conflict immunity
        assert!(detect_workspace_write_intent("Save this summary to notes.md", false, None));
        assert!(detect_workspace_write_intent("Update the roadmap section", true, Some("roadmap.md")));
        assert!(detect_workspace_write_intent(
            "Update Super Main Heading to Main Heading",
            true,
            Some("test.md")
        ));
        assert!(detect_workspace_write_intent(
            "Update the Main Heading title to Project Overview",
            true,
            Some("test.md")
        ));
        assert!(detect_workspace_write_intent(
            "Change Alpha to Beta",
            true,
            Some("test.md")
        ));
        assert!(!detect_workspace_write_intent("Update the roadmap section", false, Some("roadmap.md")));
        assert!(!detect_workspace_write_intent(
            "Update the image prompt lighting for comfyui with 16:9 aspect ratio",
            true,
            Some("roadmap.md")
        ));

        let reply = "Updated the roadmap!\n\n```jinrai-file path=\"plans/q4/launch.md\"\n# Launch\n- Done\n```\n";
        let prop = extract_file_proposal(reply, None).unwrap();
        assert_eq!(prop.rel_path, "plans/q4/launch.md");
        assert_eq!(prop.new_content, "# Launch\n- Done\n");

        // Also supports colon shorthand & armed markdown fallback when model omits `jinrai-file`
        let colon_reply = "```jinrai-file:test.md\n# Main Heading\n```\n";
        let prop2 = extract_file_proposal(colon_reply, None).unwrap();
        assert_eq!(prop2.rel_path, "test.md");

        // Stripping proposal blocks preserves concise editorial notes without dumping full file content
        let mixed = "Tightened two sentences and fixed the typo.\n\n````jinrai-file path=\"notes.md\"\n# Notes\nClean text.\n````\n\nOptional: consider a stronger closing line.";
        let notes = strip_file_proposal_blocks(mixed, Some("notes.md"), true);
        assert!(notes.contains("Tightened two sentences"));
        assert!(notes.contains("stronger closing line"));
        assert!(!notes.contains("Clean text."));
        assert!(!notes.contains("jinrai-file"));

        let fallback_md = "Fixed one typo.\n\n```markdown\n# Notes\nClean fallback.\n```\n";
        let fallback_notes = strip_file_proposal_blocks(fallback_md, Some("notes.md"), true);
        assert_eq!(fallback_notes, "Fixed one typo.");
        assert_eq!(prop2.new_content, "# Main Heading\n");

        let md_fallback = "Updated the heading:\n\n```markdown\n# Main Heading\nBody\n```\n";
        assert!(extract_file_proposal(md_fallback, Some("test.md")).is_none());
        let prop3 = extract_file_proposal_with_fallback(md_fallback, Some("test.md"), true).unwrap();
        assert_eq!(prop3.rel_path, "test.md");
        assert_eq!(prop3.new_content, "# Main Heading\nBody\n");

        // Multi-file proposals & deduplication + batch file creation
        let multi_reply = concat!(
            "Created your business plan starter:\n\n",
            "```jinrai-file path=\"01-executive-summary.md\"\n# Summary\nV1\n```\n\n",
            "```jinrai-file path=\"05-financials.csv\"\nmonth,revenue\n1,5000\n```\n\n",
            "```jinrai-file path=\"01-executive-summary.md\"\n# Summary\nV2\n```\n"
        );
        let props = extract_file_proposals(multi_reply, None);
        assert_eq!(props.len(), 2);
        assert_eq!(props[0].rel_path, "01-executive-summary.md");
        assert_eq!(props[0].new_content, "# Summary\nV2\n");
        assert_eq!(props[1].rel_path, "05-financials.csv");

        let batch = create_empty_workspace_files(dir.path(), "pitch.md pricing.csv, risks.yaml").unwrap();
        assert_eq!(batch, vec!["pitch.md", "pricing.csv", "risks.yaml"]);
        assert!(dir.path().join("pricing.csv").is_file());
        assert!(dir.path().join("risks.yaml").is_file());

        // Write-intent covers structured/table/natural phrasing (`set`, `increase`, `<tag>`, `A1`, `field`)
        assert!(detect_workspace_write_intent(
            "Set customer id to CUST-99",
            true,
            Some("fulfillment_order.xml")
        ));
        assert!(detect_workspace_write_intent(
            "Increase revenue by 10%",
            true,
            Some("revenue.csv")
        ));
        assert!(detect_workspace_write_intent(
            "Fix the email address",
            true,
            Some("fulfillment_order.xml")
        ));
        assert!(detect_workspace_write_intent(
            "Change <shipping> cost to 19.99",
            true,
            Some("fulfillment_order.xml")
        ));

        // Nested Markdown code fences inside `jinrai-file`, 4-backtick outer fences, and legacy markers
        let nested_md = "Updated doc:\n\n```jinrai-file path=\"guide.md\"\n# Guide\n\n```bash\necho hi\n```\n\nDone!\n```\n";
        let nested_prop = extract_file_proposal(nested_md, None).unwrap();
        assert_eq!(nested_prop.rel_path, "guide.md");
        assert!(nested_prop.new_content.contains("echo hi"));
        assert!(nested_prop.new_content.contains("Done!"));

        let four_tick = "````jinrai-file path=\"guide2.md\"\n# Guide 2\n```rust\nfn main() {}\n```\n````\n";
        let four_prop = extract_file_proposal(four_tick, None).unwrap();
        assert_eq!(four_prop.rel_path, "guide2.md");
        assert!(four_prop.new_content.contains("fn main()"));

        let legacy_marker = "<<<JINRAI_WRITE_FILE path=\"legacy.md\">>>\n# Legacy\nBody\n<<<END_JINRAI_WRITE_FILE>>>\n";
        let leg_prop = extract_file_proposal(legacy_marker, None).unwrap();
        assert_eq!(leg_prop.rel_path, "legacy.md");
        assert_eq!(leg_prop.new_content, "# Legacy\nBody\n");
    }

    #[test]
    fn backup_history_lists_diffs_and_restores_text_and_xlsx_with_provenance() {
        let dir = TempDir::new().unwrap();
        write_workspace_file_with_source(
            dir.path(),
            "notes/plan.md",
            "# Plan\nVersion 1\n",
            false,
            BackupSource::ManualEdit,
        )
        .unwrap();
        write_workspace_file_with_source(
            dir.path(),
            "notes/plan.md",
            "# Plan\nVersion 2 (AI)\n",
            true,
            BackupSource::AiEdit,
        )
        .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(12));
        write_workspace_file_with_source(
            dir.path(),
            "notes/plan.md",
            "# Plan\nVersion 3 (Manual)\n",
            true,
            BackupSource::ManualEdit,
        )
        .unwrap();

        let list = list_file_backups(dir.path(), "notes/plan.md").unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].source, BackupSource::ManualEdit);
        assert_eq!(list[1].source, BackupSource::AiEdit);

        let preview = diff_file_against_backup(dir.path(), "notes/plan.md", &list[1].path).unwrap();
        assert!(!preview.is_binary_table);
        assert!(preview.diff.unified.contains("-Version 3 (Manual)"));
        assert!(preview.diff.unified.contains("+Version 1"));

        let outcome = restore_file_from_backup(dir.path(), "notes/plan.md", &list[1].path).unwrap();
        assert!(outcome.pre_restore_backup.is_some());
        let (_, restored) = read_workspace_file(dir.path(), "notes/plan.md").unwrap();
        assert_eq!(restored, "# Plan\nVersion 1\n");

        // Pre-restore snapshot is now newest so restore itself is undoable!
        let list_after = list_file_backups(dir.path(), "notes/plan.md").unwrap();
        assert_eq!(list_after.len(), 3);
        assert_eq!(list_after[0].source, BackupSource::Restore);
    }

    #[test]
    fn editorial_redline_word_level_coalescing_and_lossless_cherry_pick() {
        let old = "The storm rolled in very quickly, turning an old harbor dark.\n\nKeep this second line.";
        let new = "The storm rolled in fast, turning the old harbor dark.\n\nKeep this second line.";
        let mut rl = EditorialRedline::build(Some("chapter1.md".into()), old, new);

        assert_eq!(rl.change_count, 2);
        assert_eq!(rl.pending_count(), 2);
        assert_eq!(rl.materialize(), old);

        // Coalesced phrase replacement ("very quickly" -> "fast") and clean word swap ("an" -> "the")
        let (o0, n0, d0) = rl.get_change(0).unwrap();
        assert_eq!(o0, "very quickly");
        assert_eq!(n0, "fast");
        assert_eq!(d0, RedlineDecision::Pending);

        let (o1, n1, _) = rl.get_change(1).unwrap();
        assert_eq!(o1, "an");
        assert_eq!(n1, "the");

        // Cherry-pick change #1 ("an" -> "the") while rejecting change #0 ("very quickly")
        assert!(rl.set_decision(0, RedlineDecision::Rejected));
        assert!(rl.set_decision(1, RedlineDecision::Accepted));
        assert_eq!(rl.pending_count(), 0);
        assert_eq!(rl.accepted_count(), 1);
        assert_eq!(
            rl.materialize(),
            "The storm rolled in very quickly, turning the old harbor dark.\n\nKeep this second line."
        );

        // Accepting all reproduces `new` losslessly
        let mut rl_all = EditorialRedline::build(None, old, new);
        rl_all.accept_all_pending();
        assert_eq!(rl_all.materialize(), new);

        // Identical inputs yield 0 changes
        let rl_same = EditorialRedline::build(None, old, old);
        assert_eq!(rl_same.change_count, 0);
        assert_eq!(rl_same.materialize(), old);
    }

    #[test]
    fn starter_workspace_sanitizes_slugs_and_seeds_example_without_clobber() {
        assert_eq!(sanitize_workspace_session_slug("Session 1"), "session-1");
        assert_eq!(
            sanitize_workspace_session_slug("Q1: Budget / Notes? *2026*"),
            "q1-budget-notes-2026"
        );
        assert_eq!(sanitize_workspace_session_slug("CON"), "ws-con");
        assert_eq!(sanitize_workspace_session_slug("   ...   "), "session");

        let root = default_workspaces_root();
        assert_eq!(
            root.file_name().and_then(|s| s.to_str()),
            Some("jinrai"),
            "default workspace root should end with jinrai: {}",
            root.display()
        );

        let dir = TempDir::new().unwrap();
        let (ws, starter) =
            create_session_starter_workspace_in(dir.path(), "My Novel Draft").unwrap();
        assert_eq!(starter, "example.md");
        assert!(ws.ends_with("my-novel-draft"));
        let ex_path = ws.join("example.md");
        let body = std::fs::read_to_string(&ex_path).unwrap();
        assert!(body.contains("# My Novel Draft"));
        assert!(body.contains("## Quick Shortcuts"));
        assert!(body.contains("/proofread"));

        // Re-running on an existing folder must never overwrite user edits in example.md
        std::fs::write(&ex_path, "# My Custom Notes\nKeep me!\n").unwrap();
        let (ws2, _) =
            create_session_starter_workspace_in(dir.path(), "My Novel Draft").unwrap();
        assert_eq!(ws2, ws);
        assert_eq!(
            std::fs::read_to_string(&ex_path).unwrap(),
            "# My Custom Notes\nKeep me!\n"
        );
    }

    #[test]
    fn plain_text_write_blocks_binary_xlsx_and_preserves_file_bytes() {
        assert!(is_binary_workspace_path(Path::new("budget.xlsx")));
        assert!(is_binary_workspace_path(Path::new("nested/deck.PPTX")));
        assert!(is_binary_workspace_path(Path::new("report.pdf")));
        assert!(!is_binary_workspace_path(Path::new("budget.csv")));
        assert!(!is_binary_workspace_path(Path::new("notes.md")));

        let dir = TempDir::new().unwrap();
        let xlsx_path = dir.path().join("budget.xlsx");
        let original_bytes: &[u8] = b"PK\x03\x04FAKE_ZIP_BYTES";
        std::fs::write(&xlsx_path, original_bytes).unwrap();

        let err = write_workspace_file_with_source(
            dir.path(),
            "budget.xlsx",
            "<?xml version=\"1.0\"?><Workbook/>",
            true,
            BackupSource::ManualEdit,
        )
        .expect_err("plain-text write to binary .xlsx MUST fail");
        assert!(err.to_string().contains("binary file"));
        assert_eq!(
            std::fs::read(&xlsx_path).unwrap(),
            original_bytes,
            "refused plain-text write must leave original binary .xlsx bytes intact"
        );

        // Address-first mutations (from breadcrumb clicks / `Commit & Ask…`) arm write intent,
        // while address-first questions stay read-only!
        assert!(detect_workspace_write_intent(
            "business_plan_budget.xlsx::Projections.cell[B8]  add 1",
            true,
            Some("business_plan_budget.xlsx"),
        ));
        assert!(detect_workspace_write_intent(
            "budget.xlsx::Sheet1.column[revenue] increase by 10%",
            true,
            Some("budget.xlsx"),
        ));
        assert!(!detect_workspace_write_intent(
            "business_plan_budget.xlsx::Projections.cell[B8] what is this value?",
            true,
            Some("business_plan_budget.xlsx"),
        ));
        // Generic workspace prompt must never emit `jinrai-file path="...xlsx"`
        let ws_sys = build_workspace_system_prompt(
            Some(Path::new("/tmp/jinrai/demo")),
            Some("budget.xlsx"),
            None,
            &[],
            true,
        );
        assert!(ws_sys.contains("/tmp/jinrai/demo"));
        assert!(!ws_sys.contains("inside a local Planning Workspace"));
        assert!(!ws_sys.contains("path=\"budget.xlsx\""));
        assert!(ws_sys.contains("NEVER emit `jinrai-file` for binary files"));

        // Natural-language rollback detector: explicit rollbacks match, questions & prose do not
        let ws_files = vec![
            WorkspaceFileEntry {
                rel: "business_plan_budget.xlsx".into(),
                size_bytes: 8151,
                est_tokens: 0,
            },
            WorkspaceFileEntry {
                rel: "notes.md".into(),
                size_bytes: 512,
                est_tokens: 128,
            },
        ];
        assert_eq!(
            detect_natural_rollback_intent(
                "roll back business_plan_budget.xlsx",
                &ws_files,
                Some("notes.md"),
            ),
            Some(Some("business_plan_budget.xlsx".to_string()))
        );
        assert_eq!(
            detect_natural_rollback_intent("undo the last edit", &ws_files, Some("notes.md")),
            Some(None)
        );
        assert_eq!(
            detect_natural_rollback_intent("revert notes.md", &ws_files, None),
            Some(Some("notes.md".to_string()))
        );
        assert_eq!(
            detect_natural_rollback_intent(
                "how do I roll back business_plan_budget.xlsx?",
                &ws_files,
                Some("business_plan_budget.xlsx"),
            ),
            None
        );
        assert_eq!(
            detect_natural_rollback_intent(
                "can you undo the last edit",
                &ws_files,
                Some("notes.md"),
            ),
            None
        );
        assert_eq!(
            detect_natural_rollback_intent(
                "undo the knot in the pirate rope",
                &ws_files,
                Some("notes.md"),
            ),
            None
        );
    }

    #[test]
    fn find_mentioned_workspace_file_resolves_exact_and_unambiguous_stems() {
        let ws_files = vec![
            WorkspaceFileEntry {
                rel: "business_plan_budget.xlsx".into(),
                size_bytes: 512,
                est_tokens: 128,
            },
            WorkspaceFileEntry {
                rel: "assumptions.yaml".into(),
                size_bytes: 256,
                est_tokens: 64,
            },
            WorkspaceFileEntry {
                rel: "notes.md".into(),
                size_bytes: 120,
                est_tokens: 30,
            },
            WorkspaceFileEntry {
                rel: "notes.txt".into(),
                size_bytes: 120,
                est_tokens: 30,
            },
        ];

        assert_eq!(
            find_mentioned_workspace_file("Let's review the business plan budget for Q2", &ws_files),
            Some("business_plan_budget.xlsx".to_string())
        );
        assert_eq!(
            find_mentioned_workspace_file("What do our assumptions say about margin?", &ws_files),
            Some("assumptions.yaml".to_string())
        );
        // Ambiguous stem (`notes.md` vs `notes.txt`) must NOT guess randomly
        assert_eq!(
            find_mentioned_workspace_file("Check the notes from yesterday", &ws_files),
            None
        );
        // Exact filename still resolves even when stems collide
        assert_eq!(
            find_mentioned_workspace_file("Open notes.md please", &ws_files),
            Some("notes.md".to_string())
        );
    }

    #[test]
    fn detect_workspace_write_intent_handles_plural_sample_files_and_workspace_saves() {
        assert!(detect_workspace_write_intent(
            "create a bunch of sample files xlsx, markdown, json, etc with topics of excessive and bodybuilding",
            false,
            None,
        ));
        assert!(detect_workspace_write_intent(
            "save all the files above to the workspace",
            false,
            None,
        ));
        assert!(detect_workspace_write_intent(
            "generate 5 sample files for our project",
            false,
            None,
        ));
        assert!(detect_workspace_write_intent(
            "export these notes into the workspace",
            false,
            None,
        ));
        // Negative guards must stay intact
        assert!(!detect_workspace_write_intent(
            "create a cinematic lighting photorealistic portrait",
            false,
            None,
        ));
        assert!(!detect_workspace_write_intent(
            "This change poses a risk to our timeline",
            false,
            None,
        ));
        assert!(!detect_workspace_write_intent(
            "Explain the difference between JSON and YAML",
            false,
            None,
        ));
        assert!(!detect_workspace_write_intent(
            "Create five JSON schema examples for our API docs.",
            false,
            Some("notes.md"),
        ));
    }

    #[test]
    fn extract_file_proposals_salvages_multi_file_heading_fences_and_skips_binary() {
        let reply = r#"Here are your sample files:

### 1. `body_massive_stats.json`
```json
{"bench_lbs": 315}
```

### 2. `workout_plan.md`
```markdown
# Push Day
- Bench Press 5x5
```

### 3. `tracker.xlsx`
```csv
Day,Weight
Mon,210
```

**`macros.csv`**
```csv
Macro,Grams
Protein,220
```
"#;
        // Without fallback, plain fences are ignored
        assert!(extract_file_proposals(reply, None).is_empty());

        // With ws_write_armed fallback, all writable text/data files are salvaged and binary .xlsx is skipped
        let salvaged = extract_file_proposals_with_fallback(reply, None, true);
        let paths: Vec<&str> = salvaged.iter().map(|p| p.rel_path.as_str()).collect();
        assert_eq!(
            paths,
            vec!["body_massive_stats.json", "workout_plan.md", "macros.csv"]
        );
        assert!(salvaged[0].new_content.contains("315"));
        assert!(salvaged[1].new_content.contains("# Push Day"));
        assert!(salvaged[2].new_content.contains("Protein,220"));
    }

    #[test]
    fn rename_session_workspace_folder_migrates_default_only_and_keeps_custom() {
        let root = std::env::temp_dir().join(format!(
            "jinrai_ws_rename_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let ws_root = root.join("workspaces");
        let old_dir = default_session_workspace_dir_in(&ws_root, "Session 2");
        std::fs::create_dir_all(&old_dir).unwrap();
        std::fs::write(old_dir.join("notes.md"), "hello").unwrap();

        let renamed = rename_session_workspace_folder(&ws_root, &old_dir, "Session 2", "Fitness Plan")
            .unwrap()
            .expect("default session folder must rename");
        assert!(renamed.ends_with("fitness-plan"));
        assert!(renamed.join("notes.md").is_file());
        assert!(!old_dir.exists());

        // Custom folder outside ws_root must NEVER be moved
        let custom_dir = root.join("my_custom_project");
        std::fs::create_dir_all(&custom_dir).unwrap();
        assert!(
            rename_session_workspace_folder(&ws_root, &custom_dir, "Fitness Plan", "Other")
                .unwrap()
                .is_none()
        );
        assert!(custom_dir.is_dir());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn workspace_trash_move_restore_dedupe_and_empty_roundtrip() {
        let root = std::env::temp_dir().join(format!(
            "jinrai_ws_trash_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("chapters")).unwrap();
        std::fs::write(root.join("notes.md"), "alpha").unwrap();
        std::fs::write(root.join("chapters/ch1.md"), "chapter one").unwrap();

        // Trash nested file — hidden from normal list, visible in Trash
        let trashed = trash_workspace_file(&root, "chapters/ch1.md").unwrap();
        assert_eq!(trashed.orig_rel, "chapters/ch1.md");
        assert!(!root.join("chapters/ch1.md").exists());
        assert_eq!(count_workspace_trash(&root), 1);
        let live_files = list_workspace_files(&root, 50).unwrap();
        assert_eq!(live_files.len(), 1);
        assert_eq!(live_files[0].rel, "notes.md");

        // Restore nested file back to exact original path
        let restored_rel = restore_trashed_workspace_file(&root, &trashed.trash_path).unwrap();
        assert_eq!(restored_rel, "chapters/ch1.md");
        assert_eq!(
            std::fs::read_to_string(root.join("chapters/ch1.md")).unwrap(),
            "chapter one"
        );
        assert_eq!(count_workspace_trash(&root), 0);

        // Collision dedupe on restore when a new file already exists at original path
        let trashed2 = trash_workspace_file(&root, "notes.md").unwrap();
        std::fs::write(root.join("notes.md"), "new notes").unwrap();
        let restored2 = restore_trashed_workspace_file(&root, &trashed2.trash_path).unwrap();
        assert_eq!(restored2, "notes_restored.md");
        assert_eq!(std::fs::read_to_string(root.join("notes_restored.md")).unwrap(), "alpha");

        // Permanent delete & empty trash
        let t_a = trash_workspace_file(&root, "notes.md").unwrap();
        let _t_b = trash_workspace_file(&root, "notes_restored.md").unwrap();
        assert_eq!(count_workspace_trash(&root), 2);
        delete_trashed_workspace_file(&root, &t_a.trash_path).unwrap();
        assert_eq!(count_workspace_trash(&root), 1);
        // Jail refuses deleting live files outside .jinrai-trash/
        assert!(delete_trashed_workspace_file(&root, &root.join("chapters/ch1.md")).is_err());
        let emptied = empty_workspace_trash(&root).unwrap();
        assert_eq!(emptied, 1);
        assert_eq!(count_workspace_trash(&root), 0);

        let _ = std::fs::remove_dir_all(&root);
    }
}
