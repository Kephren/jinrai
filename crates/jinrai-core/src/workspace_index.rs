//! Phase 19: Multi-file workspace FTS5 chunk extraction, disk stat diffing,
//! and per-session Context Pin Tray resolution.

use std::collections::HashMap;
use std::path::Path;
use std::time::UNIX_EPOCH;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::reader::{
    is_deck_path, is_html_path, is_pdf_path, is_word_doc_path, load_deck_file, load_html_file,
    load_pdf_file, load_word_doc_file,
};
use crate::structured::{StructuredFormat, analyze_structured_doc, index_markdown_sections, is_structured_path};
use crate::tables::{
    build_table_context_for_llm, extract_table_snippet, is_table_path, load_workbook_file,
    parse_table_snippet_target,
};
use crate::workspace::{list_workspace_files, read_workspace_file, resolve_workspace_path};

/// Maximum number of simultaneous pinned context slices per session.
pub const MAX_WORKSPACE_PINS: usize = 8;

/// Maximum UTF-8 bytes included per individual resolved pin so one huge file
/// cannot accidentally overwhelm a small local model's context window.
pub const MAX_PIN_BYTES: usize = 16_000;

/// Soft warning threshold ratio: warn in amber if total pinned tokens exceed 40%
/// of the active model's effective context window.
pub const PIN_BUDGET_WARN_RATIO: f32 = 0.40;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WorkspacePin {
    pub rel_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_addr: Option<String>,
}

impl WorkspacePin {
    pub fn new(rel_path: impl Into<String>, node_addr: Option<String>) -> Self {
        let rel = rel_path.into().trim().replace('\\', "/");
        let node = node_addr
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        Self {
            rel_path: rel,
            node_addr: node,
        }
    }

    /// Parses canonical `file::node` or bare `file` into a [`WorkspacePin`].
    pub fn parse(spec: &str) -> Option<Self> {
        let trimmed = spec
            .trim()
            .trim_matches('`')
            .trim_matches('"')
            .trim_matches('\'')
            .trim_start_matches('@');
        if trimmed.is_empty() {
            return None;
        }
        if let Some((file, node)) = trimmed.split_once("::") {
            let f = file.trim();
            if f.is_empty() {
                return None;
            }
            Some(Self::new(f, Some(node.trim().to_string())))
        } else {
            Some(Self::new(trimmed, None))
        }
    }

    pub fn canonical_address(&self) -> String {
        match &self.node_addr {
            Some(node) if !node.is_empty() => format!("{}::{node}", self.rel_path),
            _ => self.rel_path.clone(),
        }
    }

    /// Compact label for the 1-line Pin Tray chip (basename + optional `::node`).
    pub fn short_label(&self) -> String {
        let base = Path::new(&self.rel_path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&self.rel_path);
        match &self.node_addr {
            Some(node) if !node.is_empty() => {
                let short_node = truncate_chars(node, 26);
                format!("{base}::{short_node}")
            }
            _ => base.to_string(),
        }
    }

    pub fn same_target(&self, other: &Self) -> bool {
        self.rel_path.eq_ignore_ascii_case(&other.rel_path)
            && self
                .node_addr
                .as_deref()
                .unwrap_or("")
                .eq_ignore_ascii_case(other.node_addr.as_deref().unwrap_or(""))
    }
}

#[derive(Debug, Clone)]
pub struct ResolvedPin {
    pub pin: WorkspacePin,
    pub content: String,
    pub est_tokens: usize,
    pub missing: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceChunk {
    pub rel_path: String,
    pub node_addr: String,
    pub title: String,
    pub body: String,
    pub est_tokens: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceSearchHit {
    pub rel_path: String,
    pub node_addr: String,
    pub title: String,
    pub snippet: String,
    pub est_tokens: usize,
    pub mtime_ns: u64,
}

impl WorkspaceSearchHit {
    pub fn canonical_address(&self) -> String {
        if self.node_addr.trim().is_empty() {
            self.rel_path.clone()
        } else {
            format!("{}::{}", self.rel_path, self.node_addr)
        }
    }

    pub fn to_pin(&self) -> WorkspacePin {
        WorkspacePin::new(
            self.rel_path.clone(),
            (!self.node_addr.trim().is_empty()).then(|| self.node_addr.clone()),
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FileStatStamp {
    pub mtime_ns: i64,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WorkspaceIndexReport {
    pub scanned: usize,
    pub reindexed: usize,
    pub removed: usize,
    pub chunks_written: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkspaceDiskDiff {
    pub added: Vec<String>,
    pub modified: Vec<String>,
    pub removed: Vec<String>,
}

impl WorkspaceDiskDiff {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.modified.is_empty() && self.removed.is_empty()
    }
}

pub fn estimate_tokens(text: &str) -> usize {
    if text.is_empty() {
        0
    } else {
        text.len().div_ceil(4)
    }
}

pub fn format_compact_tokens(tokens: usize) -> String {
    if tokens >= 1_000 {
        format!("{:.1}k", tokens as f64 / 1000.0)
    } else {
        format!("{tokens}")
    }
}

fn truncate_utf8_bytes(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…\n[truncated]", &s[..end])
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

/// Scans all allowed files inside `root` and captures lightweight `(mtime_ns, size_bytes)` stamps
/// in `<1 ms` for typical workspaces (used by both the incremental FTS5 indexer and the 1.5s disk watcher).
pub fn scan_workspace_file_stamps(
    root: &Path,
    max_files: usize,
) -> HashMap<String, FileStatStamp> {
    let mut out = HashMap::new();
    let Ok(entries) = list_workspace_files(root, max_files) else {
        return out;
    };
    for entry in entries {
        let Ok((abs, rel)) = resolve_workspace_path(root, &entry.rel, true) else {
            continue;
        };
        if let Ok(meta) = std::fs::metadata(&abs) {
            let mtime_ns = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_nanos().min(i64::MAX as u128) as i64)
                .unwrap_or(0);
            out.insert(
                rel,
                FileStatStamp {
                    mtime_ns,
                    size_bytes: meta.len(),
                },
            );
        }
    }
    out
}

/// Computes added, modified, and removed relative paths between two workspace stat snapshots.
pub fn diff_workspace_stamps(
    prev: &HashMap<String, FileStatStamp>,
    curr: &HashMap<String, FileStatStamp>,
) -> WorkspaceDiskDiff {
    let mut diff = WorkspaceDiskDiff::default();
    for (rel, stamp) in curr {
        match prev.get(rel) {
            None => diff.added.push(rel.clone()),
            Some(old) if old != stamp => diff.modified.push(rel.clone()),
            Some(_) => {}
        }
    }
    for rel in prev.keys() {
        if !curr.contains_key(rel) {
            diff.removed.push(rel.clone());
        }
    }
    diff.added.sort();
    diff.modified.sort();
    diff.removed.sort();
    diff
}

/// Extracts Dataspace-addressed FTS5 chunks from any supported workspace file
/// (`.md`, `.csv`, `.xlsx`, `.ods`, `.json`, `.yaml`, `.toml`, `.xml`, `.pdf`, `.html`, `.pptx`, `.odp`, `.docx`, `.odt`, `.txt`).
pub fn extract_file_chunks(root: &Path, rel: &str) -> Result<Vec<WorkspaceChunk>> {
    let (abs, norm_rel) = resolve_workspace_path(root, rel, true)?;
    let path = Path::new(&norm_rel);

    if is_table_path(path) {
        let wb = load_workbook_file(&abs, &norm_rel, None)?;
        let multi_sheet = wb.sheets.len() > 1;
        let mut chunks = Vec::new();
        for sheet in &wb.sheets {
            let header_line = sheet
                .columns
                .iter()
                .map(|c| c.header.as_str())
                .collect::<Vec<_>>()
                .join(" | ");
            let row_cap = sheet.rows.len().min(2_500);
            if row_cap == 0 {
                let addr = if multi_sheet {
                    sheet.name.clone()
                } else {
                    String::new()
                };
                chunks.push(WorkspaceChunk {
                    rel_path: norm_rel.clone(),
                    node_addr: addr,
                    title: sheet.name.clone(),
                    est_tokens: estimate_tokens(&header_line),
                    body: header_line,
                });
                continue;
            }
            let block_size = 25usize;
            for start in (0..row_cap).step_by(block_size) {
                let end = (start + block_size).min(row_cap);
                let mut body = String::new();
                if !header_line.is_empty() {
                    body.push_str(&header_line);
                    body.push('\n');
                }
                for (offset, row) in sheet.rows[start..end].iter().enumerate() {
                    let r1 = start + offset + 1;
                    let vals = row
                        .iter()
                        .map(|c| c.display())
                        .collect::<Vec<_>>()
                        .join(" | ");
                    body.push_str(&format!("row[{r1}]: {vals}\n"));
                }
                let r_start = start + 1;
                let node_addr = if multi_sheet {
                    format!("{}!row[{r_start}]", sheet.name)
                } else {
                    format!("row[{r_start}]")
                };
                let title = if multi_sheet {
                    format!("{} rows {r_start}–{end}", sheet.name)
                } else {
                    format!("Rows {r_start}–{end}")
                };
                chunks.push(WorkspaceChunk {
                    rel_path: norm_rel.clone(),
                    node_addr,
                    title,
                    est_tokens: estimate_tokens(&body),
                    body,
                });
            }
        }
        return Ok(chunks);
    }

    if is_pdf_path(path) {
        let pdf = load_pdf_file(&abs, &norm_rel)?;
        let mut chunks = Vec::with_capacity(pdf.pages.len());
        for p in &pdf.pages {
            let body = p.text.trim().to_string();
            if body.is_empty() {
                continue;
            }
            let title = if p.title_hint.trim().is_empty() {
                format!("Page {}", p.page_num)
            } else {
                format!("Page {} — {}", p.page_num, truncate_chars(&p.title_hint, 48))
            };
            chunks.push(WorkspaceChunk {
                rel_path: norm_rel.clone(),
                node_addr: format!("page[{}]", p.page_num),
                title,
                est_tokens: estimate_tokens(&body),
                body,
            });
        }
        return Ok(chunks);
    }

    if is_deck_path(path) {
        let deck = load_deck_file(&abs, &norm_rel)?;
        let mut chunks = Vec::with_capacity(deck.slides.len());
        for (idx, s) in deck.slides.iter().enumerate() {
            let body = deck.slide_plain_text(idx, true);
            if body.trim().is_empty() {
                continue;
            }
            let title = if s.title.trim().is_empty() {
                format!("Slide {}", s.slide_num)
            } else {
                format!("Slide {} — {}", s.slide_num, truncate_chars(&s.title, 48))
            };
            chunks.push(WorkspaceChunk {
                rel_path: norm_rel.clone(),
                node_addr: format!("slide[{}]", s.slide_num),
                title,
                est_tokens: estimate_tokens(&body),
                body,
            });
        }
        return Ok(chunks);
    }

    if is_html_path(path) {
        let html = load_html_file(&abs, &norm_rel)?;
        if !html.sections.is_empty() {
            let mut chunks = Vec::with_capacity(html.sections.len());
            for sec in &html.sections {
                let body = sec.markdown.trim().to_string();
                if body.is_empty() {
                    continue;
                }
                chunks.push(WorkspaceChunk {
                    rel_path: norm_rel.clone(),
                    node_addr: sec.title.clone(),
                    title: sec.title.clone(),
                    est_tokens: estimate_tokens(&body),
                    body,
                });
            }
            if !chunks.is_empty() {
                return Ok(chunks);
            }
        }
        let body = html.full_markdown.trim().to_string();
        return Ok(vec![WorkspaceChunk {
            rel_path: norm_rel.clone(),
            node_addr: String::new(),
            title: html.title,
            est_tokens: estimate_tokens(&body),
            body,
        }]);
    }

    if is_word_doc_path(path) {
        let doc = load_word_doc_file(&abs, &norm_rel)?;
        let mut chunks = Vec::new();
        if !doc.sections.is_empty() {
            for sec in &doc.sections {
                let body = sec.markdown.trim().to_string();
                if body.is_empty() {
                    continue;
                }
                chunks.push(WorkspaceChunk {
                    rel_path: norm_rel.clone(),
                    node_addr: sec.title.clone(),
                    title: sec.title.clone(),
                    est_tokens: estimate_tokens(&body),
                    body,
                });
            }
        }
        if chunks.is_empty() {
            let body = doc.full_markdown.trim().to_string();
            if !body.is_empty() {
                chunks.push(WorkspaceChunk {
                    rel_path: norm_rel.clone(),
                    node_addr: String::new(),
                    title: doc.title.clone(),
                    est_tokens: estimate_tokens(&body),
                    body,
                });
            }
        }
        let comments_md = doc.comments_markdown();
        if !comments_md.trim().is_empty() {
            chunks.push(WorkspaceChunk {
                rel_path: norm_rel.clone(),
                node_addr: "comments".to_string(),
                title: format!("Comments ({})", doc.comments.len()),
                est_tokens: estimate_tokens(&comments_md),
                body: comments_md,
            });
        }
        return Ok(chunks);
    }

    // Text-based files (Markdown, Structured JSON/YAML/TOML/XML, plain text)
    let (_, raw) = read_workspace_file(root, &norm_rel)?;

    if is_structured_path(path)
        && let Some(fmt) = StructuredFormat::from_path(path)
    {
        let doc = analyze_structured_doc(&norm_rel, &raw, fmt);
        let mut chunks = Vec::new();
        for node in doc.nodes.iter().filter(|n| n.depth >= 1 && n.depth <= 3).take(120) {
            let start = node.entry_start.min(raw.len());
            let end = node.byte_end.min(raw.len()).max(start);
            let slice = raw[start..end].trim();
            if slice.is_empty() {
                continue;
            }
            let body = truncate_utf8_bytes(slice, 4_000);
            chunks.push(WorkspaceChunk {
                rel_path: norm_rel.clone(),
                node_addr: node.path.clone(),
                title: node.path.clone(),
                est_tokens: estimate_tokens(&body),
                body,
            });
        }
        if !chunks.is_empty() {
            return Ok(chunks);
        }
    }

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if matches!(ext.as_str(), "md" | "markdown") {
        let sections = index_markdown_sections(&raw);
        if !sections.is_empty() {
            let mut chunks = Vec::with_capacity(sections.len() + 1);
            // Capture intro text before the first heading (if any)
            let first_start = sections[0].byte_start.min(raw.len());
            let intro = raw[..first_start].trim();
            if !intro.is_empty() {
                chunks.push(WorkspaceChunk {
                    rel_path: norm_rel.clone(),
                    node_addr: String::new(),
                    title: "Intro".to_string(),
                    est_tokens: estimate_tokens(intro),
                    body: intro.to_string(),
                });
            }
            for (i, sec) in sections.iter().enumerate() {
                // Index each heading's own direct body up to the next heading of any level so
                // FTS5 search hits the exact pinpoint subsection instead of duplicating child text
                // under every ancestor heading.
                let start = sec.byte_start.min(raw.len());
                let own_end = sections
                    .get(i + 1)
                    .map(|next| next.byte_start.min(sec.byte_end))
                    .unwrap_or(sec.byte_end)
                    .min(raw.len())
                    .max(start);
                let body = raw[start..own_end].trim().to_string();
                if body.is_empty() {
                    continue;
                }
                let addr = if sec.title.trim().is_empty() {
                    format!("section[{}]", sec.index + 1)
                } else {
                    sec.title.clone()
                };
                chunks.push(WorkspaceChunk {
                    rel_path: norm_rel.clone(),
                    node_addr: addr,
                    title: sec.title.clone(),
                    est_tokens: estimate_tokens(&body),
                    body,
                });
            }
            if !chunks.is_empty() {
                return Ok(chunks);
            }
        }
    }

    // Plain text / fallback: chunk in ~40-line blocks if long, or single chunk if short
    let lines: Vec<&str> = raw.lines().collect();
    if lines.len() <= 60 {
        let body = raw.trim().to_string();
        if body.is_empty() {
            return Ok(Vec::new());
        }
        return Ok(vec![WorkspaceChunk {
            rel_path: norm_rel.clone(),
            node_addr: String::new(),
            title: norm_rel,
            est_tokens: estimate_tokens(&body),
            body,
        }]);
    }
    let mut chunks = Vec::new();
    for start in (0..lines.len()).step_by(40) {
        let end = (start + 40).min(lines.len());
        let body = lines[start..end].join("\n");
        if body.trim().is_empty() {
            continue;
        }
        let l1 = start + 1;
        chunks.push(WorkspaceChunk {
            rel_path: norm_rel.clone(),
            node_addr: format!("line[{l1}]"),
            title: format!("Lines {l1}–{end}"),
            est_tokens: estimate_tokens(&body),
            body,
        });
    }
    Ok(chunks)
}

/// Resolves a [`WorkspacePin`] fresh from disk into bounded text ready for LLM context injection
/// and token-meter display. Returns `missing = true` if the file or node no longer exists.
pub fn resolve_workspace_pin(root: &Path, pin: &WorkspacePin) -> ResolvedPin {
    let missing_err = |msg: String| ResolvedPin {
        pin: pin.clone(),
        content: String::new(),
        est_tokens: 0,
        missing: true,
        error: Some(msg),
    };

    let (abs, norm_rel) = match resolve_workspace_path(root, &pin.rel_path, true) {
        Ok(pair) => pair,
        Err(e) => return missing_err(format!("File unavailable: {e}")),
    };
    let path = Path::new(&norm_rel);
    let node_opt = pin
        .node_addr
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    // 1. Tables (.csv/.tsv/.xlsx/.xls/.ods)
    if is_table_path(path) {
        let wb = match load_workbook_file(&abs, &norm_rel, None) {
            Ok(w) => w,
            Err(e) => return missing_err(format!("Table load failed: {e}")),
        };
        let raw_text = if let Some(node) = node_opt {
            if let Some(target) = parse_table_snippet_target(&wb, 0, node)
                && let Ok((_, snippet)) = extract_table_snippet(&wb, &target)
            {
                snippet
            } else if let Some((s_idx, _)) = wb
                .sheets
                .iter()
                .enumerate()
                .find(|(_, s)| s.name.eq_ignore_ascii_case(node))
            {
                build_table_context_for_llm(&wb, s_idx, "", 60, false)
            } else {
                // Sheet!row[N] pattern
                if let Some((sheet_part, sub)) = node.split_once('!')
                    && let Some((s_idx, _)) = wb
                        .sheets
                        .iter()
                        .enumerate()
                        .find(|(_, s)| s.name.eq_ignore_ascii_case(sheet_part.trim()))
                {
                    if let Some(target) = parse_table_snippet_target(&wb, s_idx, sub.trim())
                        && let Ok((_, snippet)) = extract_table_snippet(&wb, &target)
                    {
                        snippet
                    } else {
                        build_table_context_for_llm(&wb, s_idx, "", 60, false)
                    }
                } else {
                    return missing_err(format!("Table target `{node}` not found in {norm_rel}"));
                }
            }
        } else {
            build_table_context_for_llm(&wb, 0, "", 60, false)
        };
        let content = truncate_utf8_bytes(&raw_text, MAX_PIN_BYTES);
        return ResolvedPin {
            pin: pin.clone(),
            est_tokens: estimate_tokens(&content),
            content,
            missing: false,
            error: None,
        };
    }

    // 2. PDF
    if is_pdf_path(path) {
        let pdf = match load_pdf_file(&abs, &norm_rel) {
            Ok(p) => p,
            Err(e) => return missing_err(format!("PDF load failed: {e}")),
        };
        let raw_text = if let Some(node) = node_opt {
            let num = extract_bracket_or_trailing_index(node);
            if let Some(p1) = num
                && p1 >= 1
                && p1 <= pdf.pages.len()
            {
                pdf.page_markdown(p1 - 1)
            } else {
                return missing_err(format!("PDF page `{node}` not found in {norm_rel}"));
            }
        } else {
            pdf.pages
                .iter()
                .take(8)
                .enumerate()
                .map(|(i, _)| pdf.page_markdown(i))
                .collect::<Vec<_>>()
                .join("\n\n---\n\n")
        };
        let content = truncate_utf8_bytes(&raw_text, MAX_PIN_BYTES);
        return ResolvedPin {
            pin: pin.clone(),
            est_tokens: estimate_tokens(&content),
            content,
            missing: false,
            error: None,
        };
    }

    // 3. Slide decks (.pptx/.odp)
    if is_deck_path(path) {
        let deck = match load_deck_file(&abs, &norm_rel) {
            Ok(d) => d,
            Err(e) => return missing_err(format!("Deck load failed: {e}")),
        };
        let raw_text = if let Some(node) = node_opt {
            let num = extract_bracket_or_trailing_index(node);
            if let Some(s1) = num
                && s1 >= 1
                && s1 <= deck.slides.len()
            {
                deck.slides[s1 - 1].to_markdown(deck.slides.len(), true)
            } else {
                return missing_err(format!("Slide `{node}` not found in {norm_rel}"));
            }
        } else {
            deck.slides
                .iter()
                .take(12)
                .map(|s| s.to_markdown(deck.slides.len(), true))
                .collect::<Vec<_>>()
                .join("\n\n---\n\n")
        };
        let content = truncate_utf8_bytes(&raw_text, MAX_PIN_BYTES);
        return ResolvedPin {
            pin: pin.clone(),
            est_tokens: estimate_tokens(&content),
            content,
            missing: false,
            error: None,
        };
    }

    // 4. HTML
    if is_html_path(path) {
        let html = match load_html_file(&abs, &norm_rel) {
            Ok(h) => h,
            Err(e) => return missing_err(format!("HTML load failed: {e}")),
        };
        let raw_text = if let Some(node) = node_opt {
            if let Some(idx) = html.find_section_by_query(node) {
                html.view_markdown(Some(idx))
            } else {
                return missing_err(format!("HTML section `{node}` not found in {norm_rel}"));
            }
        } else {
            html.full_markdown
        };
        let content = truncate_utf8_bytes(&raw_text, MAX_PIN_BYTES);
        return ResolvedPin {
            pin: pin.clone(),
            est_tokens: estimate_tokens(&content),
            content,
            missing: false,
            error: None,
        };
    }

    // 4b. Word / OpenDocument (.docx/.odt)
    if is_word_doc_path(path) {
        let doc = match load_word_doc_file(&abs, &norm_rel) {
            Ok(d) => d,
            Err(e) => return missing_err(format!("Document load failed: {e}")),
        };
        let raw_text = if let Some(node) = node_opt {
            if node.eq_ignore_ascii_case("comments") {
                let cm = doc.comments_markdown();
                if cm.trim().is_empty() {
                    "No comments in document.".to_string()
                } else {
                    cm
                }
            } else if let Some(idx) = doc.find_section_by_query(node) {
                doc.view_markdown(Some(idx), false)
            } else {
                return missing_err(format!("Document section `{node}` not found in {norm_rel}"));
            }
        } else {
            doc.view_markdown(None, true)
        };
        let content = truncate_utf8_bytes(&raw_text, MAX_PIN_BYTES);
        return ResolvedPin {
            pin: pin.clone(),
            est_tokens: estimate_tokens(&content),
            content,
            missing: false,
            error: None,
        };
    }

    // 5. Text / Markdown / Structured
    let (_, raw) = match read_workspace_file(root, &norm_rel) {
        Ok(pair) => pair,
        Err(e) => return missing_err(format!("Read failed: {e}")),
    };

    if let Some(node) = node_opt {
        if is_structured_path(path)
            && let Some(fmt) = StructuredFormat::from_path(path)
        {
            let doc = analyze_structured_doc(&norm_rel, &raw, fmt);
            let node_low = node.to_ascii_lowercase();
            if let Some(found) = doc.nodes.iter().find(|n| {
                n.path.eq_ignore_ascii_case(node)
                    || n.alt_path
                        .as_deref()
                        .is_some_and(|a| a.eq_ignore_ascii_case(node))
                    || n.path.to_ascii_lowercase().ends_with(&format!(".{node_low}"))
            }) {
                let start = found.entry_start.min(raw.len());
                let end = found.byte_end.min(raw.len()).max(start);
                let content = truncate_utf8_bytes(raw[start..end].trim(), MAX_PIN_BYTES);
                return ResolvedPin {
                    pin: pin.clone(),
                    est_tokens: estimate_tokens(&content),
                    content,
                    missing: false,
                    error: None,
                };
            }
            return missing_err(format!("Node `{node}` not found in {norm_rel}"));
        }

        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if matches!(ext.as_str(), "md" | "markdown") {
            let sections = index_markdown_sections(&raw);
            let q = node.trim_start_matches('#').trim().to_ascii_lowercase();
            let found = if let Some(n1) = extract_bracket_or_trailing_index(node)
                && node.to_ascii_lowercase().starts_with("section")
                && n1 >= 1
                && n1 <= sections.len()
            {
                Some(&sections[n1 - 1])
            } else {
                sections
                    .iter()
                    .find(|s| s.title.eq_ignore_ascii_case(&q) || s.slug == q)
                    .or_else(|| {
                        sections.iter().find(|s| {
                            s.title.to_ascii_lowercase().contains(&q) || s.slug.contains(&q)
                        })
                    })
            };
            if let Some(sec) = found {
                let content = truncate_utf8_bytes(sec.snippet(&raw), MAX_PIN_BYTES);
                return ResolvedPin {
                    pin: pin.clone(),
                    est_tokens: estimate_tokens(&content),
                    content,
                    missing: false,
                    error: None,
                };
            }
            return missing_err(format!("Section `{node}` not found in {norm_rel}"));
        }

        // Plain-text line[N] slice
        if node.to_ascii_lowercase().starts_with("line")
            && let Some(l1) = extract_bracket_or_trailing_index(node)
            && l1 >= 1
        {
            let lines: Vec<&str> = raw.lines().collect();
            let start = (l1 - 1).min(lines.len());
            let end = (start + 50).min(lines.len());
            let slice = lines[start..end].join("\n");
            let content = truncate_utf8_bytes(&slice, MAX_PIN_BYTES);
            return ResolvedPin {
                pin: pin.clone(),
                est_tokens: estimate_tokens(&content),
                content,
                missing: false,
                error: None,
            };
        }
    }

    let content = truncate_utf8_bytes(&raw, MAX_PIN_BYTES);
    ResolvedPin {
        pin: pin.clone(),
        est_tokens: estimate_tokens(&content),
        content,
        missing: false,
        error: None,
    }
}

fn extract_bracket_or_trailing_index(s: &str) -> Option<usize> {
    if let Some(open) = s.find('[')
        && let Some(close) = s[open + 1..].find(']')
        && let Ok(n) = s[open + 1..open + 1 + close].trim().parse::<usize>()
    {
        return Some(n);
    }
    let digits: String = s
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse::<usize>().ok()
    }
}

/// Builds a KV-cache-ordered system context block for all resolved pins.
/// Returns `(system_message, total_tokens, active_doc_covered_by_whole_pin)`.
/// If a whole-file pin matches `active_doc_rel`, `active_doc_covered_by_whole_pin` is `true`
/// so the caller can avoid injecting the same whole file a second time!
pub fn build_pinned_context_system_message(
    resolved: &[ResolvedPin],
    active_doc_rel: Option<&str>,
) -> Option<(String, usize, bool)> {
    let valid: Vec<&ResolvedPin> = resolved
        .iter()
        .filter(|r| !r.missing && !r.content.trim().is_empty())
        .collect();
    if valid.is_empty() {
        return None;
    }
    let mut out = String::from(
        "Pinned Workspace Context (explicitly pinned by the user for cross-reference — already preloaded):\n",
    );
    let mut total_tokens = 0usize;
    let mut covers_active = false;
    for r in &valid {
        let addr = r.pin.canonical_address();
        if let Some(act) = active_doc_rel
            && r.pin.node_addr.is_none()
            && r.pin.rel_path.eq_ignore_ascii_case(act)
        {
            covers_active = true;
        }
        total_tokens += r.est_tokens;
        out.push_str(&format!("\n### Pinned: `{addr}`\n```\n{}\n```\n", r.content));
    }
    Some((out, total_tokens, covers_active))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn extracts_chunks_and_resolves_pins_across_formats() {
        let dir = TempDir::new().unwrap();
        let root = dir.path();

        std::fs::write(
            root.join("spec.md"),
            "# Architecture\nOverview text.\n\n## Security\nZero-trust sandbox policy.\n",
        )
        .unwrap();
        std::fs::write(
            root.join("budget.csv"),
            "Category,Amount\nCompute,1200\nStorage,350\n",
        )
        .unwrap();
        std::fs::write(
            root.join("config.json"),
            r#"{"service":{"name":"jinrai","port":8080},"limits":{"max_tokens":16384}}"#,
        )
        .unwrap();
        std::fs::write(
            root.join("report.html"),
            "<html><body><h1>Quarterly</h1><p>Revenue up 24%.</p><h2>Risks</h2><p>Supply chain.</p></body></html>",
        )
        .unwrap();

        let md_chunks = extract_file_chunks(root, "spec.md").unwrap();
        assert!(md_chunks.iter().any(|c| c.node_addr == "Security" && c.body.contains("Zero-trust")));

        let csv_chunks = extract_file_chunks(root, "budget.csv").unwrap();
        assert_eq!(csv_chunks.len(), 1);
        assert_eq!(csv_chunks[0].node_addr, "row[1]");
        assert!(csv_chunks[0].body.contains("Compute"));

        let json_chunks = extract_file_chunks(root, "config.json").unwrap();
        assert!(json_chunks.iter().any(|c| c.node_addr == "service.name" || c.node_addr == "service"));

        let html_chunks = extract_file_chunks(root, "report.html").unwrap();
        assert!(html_chunks.iter().any(|c| c.body.contains("Supply chain")));

        // Surgical pin resolution
        let pin_sec = WorkspacePin::parse("spec.md::Security").unwrap();
        let res_sec = resolve_workspace_pin(root, &pin_sec);
        assert!(!res_sec.missing);
        assert!(res_sec.content.contains("Zero-trust sandbox policy"));
        assert!(!res_sec.content.contains("Overview text"));

        // Missing file pin reports missing cleanly
        let pin_gone = WorkspacePin::parse("deleted.md").unwrap();
        let res_gone = resolve_workspace_pin(root, &pin_gone);
        assert!(res_gone.missing);
        assert!(res_gone.error.is_some());

        // Deduplication check when active_doc matches a whole-file pin
        let pin_whole = WorkspacePin::parse("spec.md").unwrap();
        let res_whole = resolve_workspace_pin(root, &pin_whole);
        let (msg, tok, covers) =
            build_pinned_context_system_message(&[res_whole, res_gone], Some("spec.md")).unwrap();
        assert!(covers);
        assert!(tok > 0);
        assert!(msg.contains("Pinned: `spec.md`"));
        assert!(!msg.contains("deleted.md"));
    }

    #[test]
    fn scan_and_diff_workspace_stamps_detects_add_modify_delete() {
        let dir = TempDir::new().unwrap();
        let root = dir.path();
        std::fs::write(root.join("a.md"), "hello").unwrap();
        std::fs::write(root.join("b.md"), "world").unwrap();

        let s1 = scan_workspace_file_stamps(root, 100);
        assert_eq!(s1.len(), 2);

        std::fs::write(root.join("a.md"), "hello updated content").unwrap();
        std::fs::remove_file(root.join("b.md")).unwrap();
        std::fs::write(root.join("c.txt"), "new file").unwrap();

        let s2 = scan_workspace_file_stamps(root, 100);
        let diff = diff_workspace_stamps(&s1, &s2);
        assert_eq!(diff.added, vec!["c.txt"]);
        assert_eq!(diff.modified, vec!["a.md"]);
        assert_eq!(diff.removed, vec!["b.md"]);
    }
}
