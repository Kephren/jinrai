use anyhow::{Context, Result, anyhow};
use chrono::Utc;
use regex::Regex;
use serde::{Deserialize, Serialize};
use similar::{ChangeTag, TextDiff};
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

pub const ALLOWED_EXTENSIONS: &[&str] = &[
    "md", "markdown", "txt", "rst", "org", "log", "json", "yaml", "yml", "toml", "csv", "tsv",
    "xlsx", "xls", "ods", "ini", "conf", "xml", "pdf", "html", "htm", "pptx", "odp",
];

pub const MAX_WORKSPACE_FILE_BYTES: u64 = 1_048_576; // 1 MiB for text docs
pub const MAX_PDF_FILE_BYTES: u64 = 50 * 1024 * 1024; // 50 MiB for read-only PDFs
pub const BACKUP_DIR_NAME: &str = ".jinrai-backups";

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
            r#"(?i)(?:^|\b)(?:save\s+(?:this|it|that|the\s+\w+|to|as|into|in)|write\s+(?:this|it|that|a\s+|an\s+|the\s+|to|into|out)|create\s+(?:a\s+|an\s+|the\s+)?(?:new\s+|empty\s+|blank\s+)*(?:file|doc|document|note|notes|plan|roadmap|spec|outline|summary|markdown|[\w./-]+\.(?:md|txt|json|ya?ml|toml|xml|csv|tsv|xlsx))|(?:update|edit|change|rename|replace|rewrite|reword|revise|modify|fix|remove|delete|insert|add)\s+(?:the\s+|this\s+|that\s+)?(?:file|doc|document|[\w./-]+\.(?:md|txt|json|ya?ml|toml|xml|csv|tsv|xlsx))|(?:update|edit|change|rename|replace|rewrite|reword|revise|modify|fix|remove|delete|insert|add)\s+.*?\b(?:in|into|of|to)\s+[@`'"<]?[\w./-]+\.(?:md|txt|json|ya?ml|toml|xml|csv|tsv|xlsx)\b|append\s+.*\b(?:file|doc|document|\.(?:md|txt|json|ya?ml|toml|xml|csv|tsv|xlsx)))"#
        ).unwrap()
    });
    if explicit_re.is_match(prompt) {
        return true;
    }

    if doc_col_open && active_doc.is_some() {
        let implicit_re = IMPLICIT_RE.get_or_init(|| {
            Regex::new(
                r"(?i)(?:^|\b)(?:(?:update|edit|change|rename|replace|rewrite|reword|revise|modify|fix|correct|remove|delete|insert|set|increase|decrease|adjust|bump|append|prepend|clear|sort)\s+[^.!?\n]{0,100}\b(?:note|notes|plan|roadmap|spec|outline|title|heading|header|section|summary|intro|paragraph|line|lines|bullet|bullets|table|row|rows|column|columns|cell|cells|formula|sheet|spreadsheet|item|wording|typo|typos|doc|document|file|key|keys|value|values|field|fields|tag|tags|attribute|id|name|email|price|cost|rate|margin|revenue|budget|tier|status|chapter|scene|prose|text|content)\b|add\s+(?:a\s+|an\s+|the\s+|this\s+|\d+\s+to\s+)?(?:section|heading|title|bullet|bullets|item|line|paragraph|note|table|row|column|entry|field|key|value|tag)\b|(?:update|change|replace|rename|rewrite|reword|set|adjust|bump|fix|edit)\s+[^\n]{1,100}?\s+(?:to|with|into|by|=)\s+\S|(?:update|change|set|edit|fix|remove|delete)\s+(?:<[A-Za-z0-9_:-]+>|[A-Za-z_][A-Za-z0-9_-]*\.[A-Za-z0-9_.\[\]-]+|[A-Z]{1,3}\d{1,5})\b)"
            ).unwrap()
        });
        return implicit_re.is_match(prompt);
    }
    false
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
    None
}

/// Builds a concise system context message with preloaded active document contents so local Ollama models
/// respond in a single fast streaming pass without slow multi-turn tool discovery.
pub fn build_workspace_system_prompt(
    active_doc_rel: Option<&str>,
    active_doc_content: Option<&str>,
    files: &[WorkspaceFileEntry],
    write_armed: bool,
) -> String {
    let mut sys = String::from("You are collaborating with the user inside a local Planning Workspace (Markdown, text, and data files).\n");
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
    if write_armed {
        let target_hint = active_doc_rel.unwrap_or("notes.md");
        sys.push_str(&format!(
            "\nThe user requested a file update or new file(s). Do NOT pretend to call a tool (there is no `edit_workspace_file` tool). Instead, reply briefly explaining the change, then output EACH created or updated file inside its own fenced block formatted EXACTLY like:\n````jinrai-file path=\"{target_hint}\"\n<full file content>\n````\nUse a 4-backtick outer fence (` ```` `) (or `~~~`) whenever the file itself contains triple-backtick (` ``` `) code blocks. You may output multiple `jinrai-file` blocks in one reply when creating or editing multiple files at once. Always include complete file contents (not partial diffs), and only use relative paths inside the workspace.\n"
        ));
    } else if let Some(target_hint) = active_doc_rel {
        sys.push_str(&format!(
            "\nIf the user asks you to create or edit workspace files (such as `{target_hint}`), never claim you edited them via a tool—output EACH complete file inside its own fenced block formatted ` ````jinrai-file path=\"<relative_path>\" ` (using 4 backticks if the file contains ` ``` ` code blocks) so Jinrai can show the Approval/Diff queue and update the workspace.\n"
        ));
    }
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
    let mut blocks = Vec::new();
    let mut lines = reply.lines().peekable();
    while let Some(line) = lines.next() {
        let lead_spaces = line.bytes().take_while(|&b| b == b' ').count();
        if lead_spaces > 3 {
            continue;
        }
        let rest = &line[lead_spaces..];
        let Some(first) = rest.chars().next() else {
            continue;
        };
        if first != '`' && first != '~' {
            continue;
        }
        let fence_len = rest.chars().take_while(|&c| c == first).count();
        if fence_len < 3 {
            continue;
        }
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
            let i_run = if i_rest.starts_with(first) {
                i_rest.chars().take_while(|&c| c == first).count()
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
            blocks.push((info, body));
        }
    }
    blocks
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

    for (info, body) in scan_fenced_blocks(reply) {
        let info = info.trim();
        if info.starts_with("jinrai-table") || info.starts_with("jinrai-splice") {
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
        } else if let Some(rest) = info.strip_prefix("jinrai-file") {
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
        } else if allow_lang_fallback
            && out.is_empty()
            && fallback_cand.is_none()
            && !body.trim().is_empty()
            && let Some(active_rel) = fallback_active_doc
        {
            let lang = info
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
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

/// Restores `rel_path` from `backup_path` (path-jailed inside `.jinrai-backups/`).
/// Always snapshots the current file first with `BackupSource::Restore` so the restore itself is undoable.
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
    let pre_restore_backup = if target.is_file() {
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

pub fn write_workspace_file_with_source(
    root: &Path,
    rel_path: &str,
    new_content: &str,
    create_backup: bool,
    source: BackupSource,
) -> Result<(String, DiffSummary)> {
    let (target, rel_posix) = resolve_workspace_path(root, rel_path, false)?;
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
}
