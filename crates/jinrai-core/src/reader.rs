use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::{Instant, UNIX_EPOCH};

use anyhow::{Result, anyhow};
use lopdf::Document as LopdfDocument;
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::workspace::MAX_PDF_FILE_BYTES;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReadOnlyDocKind {
    Pdf,
    Html,
}

impl ReadOnlyDocKind {
    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "pdf" => Some(Self::Pdf),
            "html" | "htm" => Some(Self::Html),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Pdf => "PDF",
            Self::Html => "HTML",
        }
    }
}

pub fn is_pdf_path(path: &Path) -> bool {
    ReadOnlyDocKind::from_path(path) == Some(ReadOnlyDocKind::Pdf)
}

pub fn is_html_path(path: &Path) -> bool {
    ReadOnlyDocKind::from_path(path) == Some(ReadOnlyDocKind::Html)
}

pub fn is_readonly_doc_path(path: &Path) -> bool {
    ReadOnlyDocKind::from_path(path).is_some()
}

// ---------------------------------------------------------------------------
// PDF Engine (Pure-Rust lopdf + optional pdftotext fallback + pdftoppm raster)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfPage {
    /// 1-based page number.
    pub page_num: usize,
    /// First non-empty line or short heading preview for Dataspace Breadcrumb / outline.
    pub title_hint: String,
    pub text: String,
    pub word_count: usize,
}

impl PdfPage {
    pub fn breadcrumb_label(&self, total_pages: usize) -> String {
        if self.title_hint.is_empty() {
            format!("Page {} / {}", self.page_num, total_pages)
        } else {
            format!(
                "Page {} / {} — {}",
                self.page_num,
                total_pages,
                truncate_chars(&self.title_hint, 36)
            )
        }
    }
}

#[derive(Debug, Clone)]
pub struct LoadedPdfDoc {
    pub rel_path: String,
    pub canonical_path: PathBuf,
    pub title: String,
    pub author: Option<String>,
    pub pages: Vec<PdfPage>,
    pub total_words: usize,
    pub total_bytes: u64,
    pub parse_ms: f32,
}

impl LoadedPdfDoc {
    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    pub fn page(&self, idx_0based: usize) -> Option<&PdfPage> {
        self.pages.get(idx_0based)
    }

    /// Formats a clean Markdown representation of a single page for text-view fallback or copy.
    pub fn page_markdown(&self, idx_0based: usize) -> String {
        let Some(p) = self.pages.get(idx_0based) else {
            return String::new();
        };
        let header = format!(
            "### {} — Page {} of {}\n\n",
            if self.title.is_empty() {
                &self.rel_path
            } else {
                &self.title
            },
            p.page_num,
            self.pages.len()
        );
        if p.text.trim().is_empty() {
            format!(
                "{header}*No extractable text on this page (scanned or image-only PDF page).*"
            )
        } else {
            format!("{header}{}\n", p.text.trim())
        }
    }
}

/// Resolves a Poppler CLI binary (`pdftoppm` / `pdftotext`), checking `$PATH` first and then
/// standard macOS Homebrew / MacPorts prefixes so Finder-launched `.app` bundles find it too.
fn resolve_poppler_bin(name: &str) -> Option<PathBuf> {
    if Command::new(name).arg("-v").output().is_ok() {
        return Some(PathBuf::from(name));
    }
    for prefix in ["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"] {
        let candidate = Path::new(prefix).join(name);
        if candidate.is_file() && Command::new(&candidate).arg("-v").output().is_ok() {
            return Some(candidate);
        }
    }
    None
}

fn pdftoppm_bin() -> Option<&'static Path> {
    static BIN: OnceLock<Option<PathBuf>> = OnceLock::new();
    BIN.get_or_init(|| resolve_poppler_bin("pdftoppm"))
        .as_deref()
}

fn pdftotext_bin() -> Option<&'static Path> {
    static BIN: OnceLock<Option<PathBuf>> = OnceLock::new();
    BIN.get_or_init(|| resolve_poppler_bin("pdftotext"))
        .as_deref()
}

/// Checks once whether Poppler's `pdftoppm` binary is installed (on `$PATH` or Homebrew prefixes).
pub fn has_pdftoppm() -> bool {
    pdftoppm_bin().is_some()
}

fn has_pdftotext() -> bool {
    pdftotext_bin().is_some()
}

/// Loads and extracts page-indexed text from a local PDF file (pure-Rust `lopdf`, with optional
/// `pdftotext` fallback for tricky CID/CMap-encoded PDFs). Designed to run off the UI thread.
pub fn load_pdf_file(path: &Path, rel_path: &str) -> Result<LoadedPdfDoc> {
    let started = Instant::now();
    let meta = std::fs::metadata(path)?;
    if meta.len() > MAX_PDF_FILE_BYTES {
        return Err(anyhow!(
            "PDF exceeds {} MiB limit ({} bytes): {rel_path}",
            MAX_PDF_FILE_BYTES / (1024 * 1024),
            meta.len()
        ));
    }

    let doc = LopdfDocument::load(path)
        .map_err(|e| anyhow!("failed to parse PDF '{rel_path}': {e}"))?;

    let (meta_title, meta_author) = extract_pdf_metadata(&doc);
    let page_map = doc.get_pages(); // BTreeMap<u32, ObjectId> ordered by 1-based page number
    let mut raw_pages: Vec<(usize, String)> = Vec::with_capacity(page_map.len());
    let mut any_text = false;

    for (&page_num_u32, _) in &page_map {
        let extracted = doc
            .extract_text(&[page_num_u32])
            .unwrap_or_default();
        let cleaned = normalize_pdf_page_text(&extracted);
        if !cleaned.is_empty() {
            any_text = true;
        }
        raw_pages.push((page_num_u32 as usize, cleaned));
    }

    // Graceful fallback to `pdftotext` if `lopdf` encountered CMap/CID encoding with zero text
    if !any_text && !raw_pages.is_empty() && has_pdftotext() {
        if let Some(bin) = pdftotext_bin()
            && let Ok(output) = Command::new(bin)
            .args(["-layout", "-enc", "UTF-8"])
            .arg(path)
            .arg("-")
            .output()
            && output.status.success()
        {
            let full = String::from_utf8_lossy(&output.stdout);
            let split_pages: Vec<&str> = full.split('\x0c').collect();
            for (idx, (_, text_slot)) in raw_pages.iter_mut().enumerate() {
                if let Some(chunk) = split_pages.get(idx) {
                    let cleaned = normalize_pdf_page_text(chunk);
                    if !cleaned.is_empty() {
                        *text_slot = cleaned;
                    }
                }
            }
        }
    }

    let mut pages = Vec::with_capacity(raw_pages.len());
    let mut total_words = 0usize;
    for (i, (page_num, text)) in raw_pages.into_iter().enumerate() {
        let num = if page_num == 0 { i + 1 } else { page_num };
        let wc = text.split_whitespace().count();
        total_words += wc;
        let title_hint = text
            .lines()
            .map(str::trim)
            .find(|l| l.len() >= 3)
            .map(|l| truncate_chars(l, 72))
            .unwrap_or_default();
        pages.push(PdfPage {
            page_num: num,
            title_hint,
            text,
            word_count: wc,
        });
    }

    let fallback_title = Path::new(rel_path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(rel_path)
        .to_string();
    let title = meta_title.unwrap_or(fallback_title);

    Ok(LoadedPdfDoc {
        rel_path: rel_path.to_string(),
        canonical_path: path.to_path_buf(),
        title,
        author: meta_author,
        pages,
        total_words,
        total_bytes: meta.len(),
        parse_ms: started.elapsed().as_secs_f32() * 1000.0,
    })
}

fn extract_pdf_metadata(doc: &LopdfDocument) -> (Option<String>, Option<String>) {
    let Ok(info_ref) = doc.trailer.get(b"Info") else {
        return (None, None);
    };
    let Ok(info_id) = info_ref.as_reference() else {
        return (None, None);
    };
    let Ok(info_obj) = doc.get_object(info_id) else {
        return (None, None);
    };
    let Ok(dict) = info_obj.as_dict() else {
        return (None, None);
    };
    let get_str = |key: &[u8]| -> Option<String> {
        let obj = dict.get(key).ok()?;
        let bytes = obj.as_str().ok()?;
        let s = if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
            let u16s: Vec<u16> = bytes[2..]
                .chunks_exact(2)
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16_lossy(&u16s)
        } else {
            String::from_utf8_lossy(bytes).to_string()
        };
        let t = s.trim().to_string();
        (!t.is_empty()).then_some(t)
    };
    (get_str(b"Title"), get_str(b"Author"))
}

fn normalize_pdf_page_text(raw: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut prev_blank = false;
    for line in raw.replace("\r\n", "\n").replace('\r', "\n").lines() {
        let trimmed = line.trim_end();
        if trimmed.trim().is_empty() {
            if !prev_blank && !lines.is_empty() {
                lines.push(String::new());
                prev_blank = true;
            }
        } else {
            // Collapse excessive runs of spaces inside extracted lines while keeping clean readability
            let collapsed = trimmed.trim().to_string();
            lines.push(collapsed);
            prev_blank = false;
        }
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    lines.join("\n")
}

/// Renders a single PDF page to a cached PNG via `pdftoppm` (if installed).
/// Call on a background thread (`spawn_blocking`). Returns cached PNG path on repeat requests.
pub fn render_pdf_page_image(
    pdf_path: &Path,
    cache_dir: &Path,
    page_num_1based: usize,
    dpi: u32,
) -> Result<PathBuf> {
    let Some(bin) = pdftoppm_bin() else {
        return Err(anyhow!("pdftoppm not installed on PATH or Homebrew prefixes"));
    };
    let meta = std::fs::metadata(pdf_path)?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    pdf_path.to_string_lossy().hash(&mut hasher);
    meta.len().hash(&mut hasher);
    mtime.hash(&mut hasher);
    let key = format!("{:016x}", hasher.finish());

    let out_dir = cache_dir.join("pdf-pages");
    std::fs::create_dir_all(&out_dir)?;
    let prefix = out_dir.join(format!("pdf_{key}_p{page_num_1based}_{dpi}"));
    let png_path = out_dir.join(format!("pdf_{key}_p{page_num_1based}_{dpi}.png"));
    if png_path.is_file() && std::fs::metadata(&png_path).map_or(false, |m| m.len() > 0) {
        return Ok(png_path);
    }

    let page_s = page_num_1based.max(1).to_string();
    let dpi_s = dpi.clamp(72, 240).to_string();
    let status = Command::new(bin)
        .args(["-png", "-r", &dpi_s, "-f", &page_s, "-l", &page_s, "-singlefile"])
        .arg(pdf_path)
        .arg(&prefix)
        .status()
        .map_err(|e| anyhow!("failed to spawn pdftoppm: {e}"))?;
    if !status.success() || !png_path.is_file() {
        return Err(anyhow!(
            "pdftoppm failed rendering page {page_num_1based} (status: {status})"
        ));
    }
    Ok(png_path)
}

// ---------------------------------------------------------------------------
// Fast Pure-Rust HTML -> Structured Markdown & Section Indexer
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HtmlSection {
    pub index: usize,
    pub level: u8,
    pub title: String,
    pub id: Option<String>,
    pub slug: String,
    pub markdown: String,
    pub plain_text: String,
    pub word_count: usize,
}

impl HtmlSection {
    pub fn breadcrumb_label(&self) -> String {
        let hashes = "#".repeat((self.level as usize).clamp(1, 4));
        format!("{hashes} {}", truncate_chars(&self.title, 40))
    }
}

#[derive(Debug, Clone)]
pub struct LoadedHtmlDoc {
    pub rel_path: String,
    pub title: String,
    pub raw_html: String,
    pub full_markdown: String,
    pub sections: Vec<HtmlSection>,
    pub total_words: usize,
    pub total_bytes: u64,
    pub parse_ms: f32,
}

impl LoadedHtmlDoc {
    pub fn find_section_by_query(&self, query: &str) -> Option<usize> {
        let q = query.trim().trim_start_matches('#').to_ascii_lowercase();
        if q.is_empty() {
            return None;
        }
        if let Ok(n) = q.parse::<usize>()
            && n >= 1
            && n <= self.sections.len()
        {
            return Some(n - 1);
        }
        // Exact slug or id match first, then substring match on title/slug
        self.sections
            .iter()
            .position(|s| {
                s.slug == q
                    || s.id.as_deref().is_some_and(|id| id.eq_ignore_ascii_case(&q))
                    || s.title.eq_ignore_ascii_case(&q)
            })
            .or_else(|| {
                self.sections.iter().position(|s| {
                    s.title.to_ascii_lowercase().contains(&q) || s.slug.contains(&q)
                })
            })
    }

    /// Returns either the full rendered Markdown or a single focused section's Markdown.
    pub fn view_markdown(&self, section_idx: Option<usize>) -> String {
        if let Some(idx) = section_idx
            && let Some(sec) = self.sections.get(idx)
        {
            return sec.markdown.clone();
        }
        self.full_markdown.clone()
    }
}

pub fn load_html_file(path: &Path, rel_path: &str) -> Result<LoadedHtmlDoc> {
    let raw = std::fs::read_to_string(path)?;
    Ok(parse_html_document(rel_path, &raw))
}

#[derive(Debug)]
enum HtmlTok<'a> {
    Open {
        name: String,
        attrs: Vec<(String, String)>,
        self_closing: bool,
    },
    Close(String),
    Text(&'a str),
}

fn tokenize_html(html: &str) -> Vec<HtmlTok<'_>> {
    let mut out = Vec::new();
    let bytes = html.as_bytes();
    let mut i = 0usize;
    let len = bytes.len();

    while i < len {
        if bytes[i] == b'<' {
            // Comment <!-- ... -->
            if html[i..].starts_with("<!--") {
                if let Some(end) = html[i + 4..].find("-->") {
                    i += 4 + end + 3;
                    continue;
                } else {
                    break;
                }
            }
            // Doctype or processing instruction <!...> / <?...>
            if i + 1 < len && (bytes[i + 1] == b'!' || bytes[i + 1] == b'?') {
                if let Some(gt) = html[i..].find('>') {
                    i += gt + 1;
                    continue;
                } else {
                    break;
                }
            }
            // Find matching '>' outside quotes
            let mut j = i + 1;
            let mut quote: Option<u8> = None;
            while j < len {
                let b = bytes[j];
                if let Some(q) = quote {
                    if b == q {
                        quote = None;
                    }
                } else if b == b'"' || b == b'\'' {
                    quote = Some(b);
                } else if b == b'>' {
                    break;
                }
                j += 1;
            }
            if j >= len {
                out.push(HtmlTok::Text(&html[i..]));
                break;
            }
            let inner = html[i + 1..j].trim();
            i = j + 1;
            if inner.is_empty() {
                continue;
            }
            if let Some(rest) = inner.strip_prefix('/') {
                let name = rest
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if !name.is_empty() {
                    out.push(HtmlTok::Close(name));
                }
            } else {
                let self_closing = inner.ends_with('/');
                let body = inner.trim_end_matches('/').trim();
                let name_end = body
                    .find(|c: char| c.is_ascii_whitespace())
                    .unwrap_or(body.len());
                let name = body[..name_end].to_ascii_lowercase();
                let attr_str = body[name_end..].trim();
                let attrs = parse_html_attrs(attr_str);
                if !name.is_empty() {
                    out.push(HtmlTok::Open {
                        name,
                        attrs,
                        self_closing,
                    });
                }
            }
        } else {
            let next_lt = html[i..].find('<').map_or(len, |rel| i + rel);
            out.push(HtmlTok::Text(&html[i..next_lt]));
            i = next_lt;
        }
    }
    out
}

fn parse_html_attrs(s: &str) -> Vec<(String, String)> {
    let mut attrs = Vec::new();
    let bytes = s.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    while i < len {
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= len {
            break;
        }
        let k_start = i;
        while i < len && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' {
            i += 1;
        }
        let key = s[k_start..i].to_ascii_lowercase();
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let val = if i < len && bytes[i] == b'=' {
            i += 1;
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < len && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let q = bytes[i];
                i += 1;
                let v_start = i;
                while i < len && bytes[i] != q {
                    i += 1;
                }
                let v = decode_html_entities(&s[v_start..i]);
                if i < len {
                    i += 1;
                }
                v
            } else {
                let v_start = i;
                while i < len && !bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                decode_html_entities(&s[v_start..i])
            }
        } else {
            String::new()
        };
        if !key.is_empty() {
            attrs.push((key, val));
        }
    }
    attrs
}

pub fn decode_html_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        if let Some(semi) = rest.find(';')
            && semi <= 12
        {
            let entity = &rest[1..semi];
            let decoded = match entity {
                "amp" => Some("&".to_string()),
                "lt" => Some("<".to_string()),
                "gt" => Some(">".to_string()),
                "quot" => Some("\"".to_string()),
                "apos" | "#39" => Some("'".to_string()),
                "nbsp" => Some(" ".to_string()),
                "mdash" => Some("—".to_string()),
                "ndash" => Some("–".to_string()),
                "hellip" => Some("…".to_string()),
                "copy" => Some("©".to_string()),
                "bull" => Some("•".to_string()),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                        .map(|c| c.to_string())
                }
                _ if entity.starts_with('#') => entity[1..]
                    .parse::<u32>()
                    .ok()
                    .and_then(char::from_u32)
                    .map(|c| c.to_string()),
                _ => None,
            };
            if let Some(d) = decoded {
                out.push_str(&d);
                rest = &rest[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = &rest[1..];
    }
    out.push_str(rest);
    out
}

/// Converts raw HTML into clean structured Markdown + indexed heading sections (`<1 ms`).
pub fn parse_html_document(rel_path: &str, raw_html: &str) -> LoadedHtmlDoc {
    let started = Instant::now();
    let tokens = tokenize_html(raw_html);

    let mut md = String::with_capacity(raw_html.len() / 2 + 128);
    let mut doc_title = String::new();
    let mut in_title = false;
    let mut skip_depth = 0usize;
    let mut in_pre = false;
    let mut in_code = false;
    let mut in_blockquote = false;
    let mut list_stack: Vec<(bool, usize)> = Vec::new(); // (ordered, counter)
    let mut link_href: Option<String> = None;
    let mut link_text = String::new();

    // Table builder state
    let mut in_table = false;
    let mut table_rows: Vec<(bool, Vec<String>)> = Vec::new(); // (is_header_row, cells)
    let mut current_row_cells: Vec<String> = Vec::new();
    let mut current_row_is_header = false;
    let mut in_cell = false;
    let mut cell_buf = String::new();

    // Heading / Section tracking
    let mut active_heading: Option<(u8, Option<String>, usize, String)> = None; // (level, id, md_start_offset, text_buf)
    let mut pending_section_id: Option<String> = None;
    let mut heading_markers: Vec<(u8, String, Option<String>, usize)> = Vec::new();

    let push_blank_line = |buf: &mut String| {
        if buf.is_empty() {
            return;
        }
        while buf.ends_with(' ') {
            buf.pop();
        }
        if !buf.ends_with('\n') {
            buf.push('\n');
        }
        if !buf.ends_with("\n\n") {
            buf.push('\n');
        }
    };

    for tok in tokens {
        match tok {
            HtmlTok::Open {
                name,
                attrs,
                self_closing,
            } => {
                if matches!(
                    name.as_str(),
                    "script" | "style" | "noscript" | "svg" | "template"
                ) {
                    if !self_closing {
                        skip_depth += 1;
                    }
                    continue;
                }
                if skip_depth > 0 {
                    continue;
                }
                let attr_val = |k: &str| -> Option<String> {
                    attrs
                        .iter()
                        .find(|(ak, _)| ak == k)
                        .map(|(_, v)| v.clone())
                        .filter(|v| !v.is_empty())
                };
                match name.as_str() {
                    "title" => in_title = true,
                    "section" | "article" | "main" => {
                        if let Some(id) = attr_val("id") {
                            pending_section_id = Some(id);
                        }
                    }
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                        push_blank_line(&mut md);
                        let lvl = name.as_bytes()[1].saturating_sub(b'0').clamp(1, 6);
                        let md_start = md.len();
                        for _ in 0..lvl {
                            md.push('#');
                        }
                        md.push(' ');
                        let id = attr_val("id").or_else(|| pending_section_id.take());
                        active_heading = Some((lvl, id, md_start, String::new()));
                    }
                    "p" | "div" | "header" | "footer" => {
                        if !in_table && !in_pre {
                            push_blank_line(&mut md);
                        }
                    }
                    "br" => {
                        if in_cell {
                            cell_buf.push(' ');
                        } else if !md.ends_with('\n') {
                            md.push('\n');
                        }
                    }
                    "hr" => {
                        push_blank_line(&mut md);
                        md.push_str("---\n\n");
                    }
                    "blockquote" => {
                        push_blank_line(&mut md);
                        in_blockquote = true;
                        md.push_str("> ");
                    }
                    "ul" => {
                        if list_stack.is_empty() {
                            push_blank_line(&mut md);
                        } else if !md.ends_with('\n') {
                            md.push('\n');
                        }
                        list_stack.push((false, 0));
                    }
                    "ol" => {
                        if list_stack.is_empty() {
                            push_blank_line(&mut md);
                        } else if !md.ends_with('\n') {
                            md.push('\n');
                        }
                        list_stack.push((true, 0));
                    }
                    "li" => {
                        if !md.is_empty() && !md.ends_with('\n') {
                            md.push('\n');
                        }
                        let indent = "  ".repeat(list_stack.len().saturating_sub(1));
                        if let Some((ordered, cnt)) = list_stack.last_mut() {
                            *cnt += 1;
                            if *ordered {
                                md.push_str(&format!("{indent}{cnt}. "));
                            } else {
                                md.push_str(&format!("{indent}- "));
                            }
                        } else {
                            md.push_str("- ");
                        }
                    }
                    "strong" | "b" => {
                        if in_cell {
                            cell_buf.push_str("**");
                        } else if link_href.is_some() {
                            link_text.push_str("**");
                        } else if !in_pre {
                            md.push_str("**");
                        }
                    }
                    "em" | "i" => {
                        if in_cell {
                            cell_buf.push('*');
                        } else if link_href.is_some() {
                            link_text.push('*');
                        } else if !in_pre {
                            md.push('*');
                        }
                    }
                    "pre" => {
                        push_blank_line(&mut md);
                        in_pre = true;
                        md.push_str("```\n");
                    }
                    "code" => {
                        if !in_pre {
                            in_code = true;
                            if in_cell {
                                cell_buf.push('`');
                            } else {
                                md.push('`');
                            }
                        }
                    }
                    "a" => {
                        if let Some(href) = attr_val("href") {
                            link_href = Some(href);
                            link_text.clear();
                        }
                    }
                    "table" => {
                        push_blank_line(&mut md);
                        in_table = true;
                        table_rows.clear();
                    }
                    "tr" if in_table => {
                        current_row_cells.clear();
                        current_row_is_header = false;
                    }
                    "th" if in_table => {
                        in_cell = true;
                        current_row_is_header = true;
                        cell_buf.clear();
                    }
                    "td" if in_table => {
                        in_cell = true;
                        cell_buf.clear();
                    }
                    _ => {}
                }
            }
            HtmlTok::Close(name) => {
                if matches!(
                    name.as_str(),
                    "script" | "style" | "noscript" | "svg" | "template"
                ) {
                    skip_depth = skip_depth.saturating_sub(1);
                    continue;
                }
                if skip_depth > 0 {
                    continue;
                }
                match name.as_str() {
                    "title" => in_title = false,
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                        if let Some((lvl, id, md_start, h_text)) = active_heading.take() {
                            let clean = h_text.split_whitespace().collect::<Vec<_>>().join(" ");
                            if !clean.is_empty() {
                                if doc_title.is_empty() && lvl == 1 {
                                    doc_title = clean.clone();
                                }
                                heading_markers.push((lvl, clean, id, md_start));
                            }
                        }
                        push_blank_line(&mut md);
                    }
                    "p" | "section" | "article" | "header" | "footer" => {
                        if !in_table && !in_pre {
                            push_blank_line(&mut md);
                        }
                    }
                    "blockquote" => {
                        in_blockquote = false;
                        push_blank_line(&mut md);
                    }
                    "ul" | "ol" => {
                        list_stack.pop();
                        if list_stack.is_empty() {
                            push_blank_line(&mut md);
                        }
                    }
                    "li" => {
                        if !md.ends_with('\n') {
                            md.push('\n');
                        }
                    }
                    "strong" | "b" => {
                        if in_cell {
                            cell_buf.push_str("**");
                        } else if link_href.is_some() {
                            link_text.push_str("**");
                        } else if !in_pre {
                            md.push_str("**");
                        }
                    }
                    "em" | "i" => {
                        if in_cell {
                            cell_buf.push('*');
                        } else if link_href.is_some() {
                            link_text.push('*');
                        } else if !in_pre {
                            md.push('*');
                        }
                    }
                    "pre" => {
                        if !md.ends_with('\n') {
                            md.push('\n');
                        }
                        md.push_str("```\n\n");
                        in_pre = false;
                    }
                    "code" => {
                        if !in_pre && in_code {
                            in_code = false;
                            if in_cell {
                                cell_buf.push('`');
                            } else {
                                md.push('`');
                            }
                        }
                    }
                    "a" => {
                        if let Some(href) = link_href.take() {
                            let label = link_text.trim();
                            let formatted = if label.is_empty() {
                                href
                            } else {
                                format!("[{label}]({href})")
                            };
                            if in_cell {
                                cell_buf.push_str(&formatted);
                            } else {
                                md.push_str(&formatted);
                            }
                            link_text.clear();
                        }
                    }
                    "th" | "td" if in_table && in_cell => {
                        in_cell = false;
                        let cell = cell_buf
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ")
                            .replace('|', "\\|");
                        current_row_cells.push(cell);
                        cell_buf.clear();
                    }
                    "tr" if in_table => {
                        if !current_row_cells.is_empty() {
                            table_rows.push((
                                current_row_is_header,
                                std::mem::take(&mut current_row_cells),
                            ));
                        }
                    }
                    "table" if in_table => {
                        in_table = false;
                        if !table_rows.is_empty() {
                            let cols = table_rows
                                .iter()
                                .map(|(_, r)| r.len())
                                .max()
                                .unwrap_or(1);
                            let emit_row = |buf: &mut String, cells: &[String]| {
                                buf.push('|');
                                for c in 0..cols {
                                    let val = cells.get(c).map(String::as_str).unwrap_or("");
                                    buf.push_str(&format!(" {val} |"));
                                }
                                buf.push('\n');
                            };
                            emit_row(&mut md, &table_rows[0].1);
                            md.push('|');
                            for _ in 0..cols {
                                md.push_str(" --- |");
                            }
                            md.push('\n');
                            for (_, row) in table_rows.iter().skip(1) {
                                emit_row(&mut md, row);
                            }
                            md.push('\n');
                        }
                        table_rows.clear();
                    }
                    _ => {}
                }
            }
            HtmlTok::Text(raw_txt) => {
                if skip_depth > 0 {
                    continue;
                }
                let decoded = decode_html_entities(raw_txt);
                if in_title {
                    doc_title.push_str(&decoded);
                    continue;
                }
                if in_pre {
                    md.push_str(&decoded);
                    continue;
                }
                // Collapse HTML inter-tag whitespace while preserving inline word spaces
                let collapsed = collapse_html_whitespace(&decoded);
                if collapsed.is_empty() {
                    continue;
                }
                if in_cell {
                    if !cell_buf.is_empty()
                        && !cell_buf.ends_with(' ')
                        && !collapsed.starts_with(' ')
                        && !matches!(collapsed.chars().next(), Some('.' | ',' | ';' | ':' | '!' | '?'))
                    {
                        cell_buf.push(' ');
                    }
                    cell_buf.push_str(collapsed.trim_start());
                } else if link_href.is_some() {
                    link_text.push_str(&collapsed);
                } else {
                    if let Some((_, _, _, ref mut hbuf)) = active_heading {
                        hbuf.push_str(&collapsed);
                    }
                    let slice = if md.is_empty()
                        || md.ends_with('\n')
                        || md.ends_with("# ")
                        || md.ends_with("- ")
                        || md.ends_with("> ")
                        || md.ends_with(' ')
                        || md.ends_with("**")
                        || md.ends_with('*')
                        || md.ends_with('`')
                    {
                        collapsed.trim_start()
                    } else {
                        collapsed.as_str()
                    };
                    if in_blockquote && md.ends_with('\n') && !slice.is_empty() {
                        md.push_str("> ");
                    }
                    md.push_str(slice);
                }
            }
        }
    }

    let full_markdown = md.trim().to_string();
    let doc_title_clean = doc_title.split_whitespace().collect::<Vec<_>>().join(" ");
    let title = if doc_title_clean.is_empty() {
        Path::new(rel_path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(rel_path)
            .to_string()
    } else {
        doc_title_clean
    };

    // Build section slices cleanly from heading offsets into `full_markdown`
    let mut sections: Vec<HtmlSection> = Vec::new();
    let trim_lead = md.len() - md.trim_start().len();
    for (idx, (level, h_title, id, raw_start)) in heading_markers.iter().enumerate() {
        let start = raw_start.saturating_sub(trim_lead).min(full_markdown.len());
        let end = heading_markers
            .get(idx + 1)
            .map(|(_, _, _, next_start)| {
                next_start.saturating_sub(trim_lead).min(full_markdown.len())
            })
            .unwrap_or(full_markdown.len());
        let sec_md = full_markdown[start..end.max(start)].trim().to_string();
        let plain = strip_md_light(&sec_md);
        let wc = plain.split_whitespace().count();
        sections.push(HtmlSection {
            index: idx,
            level: *level,
            title: h_title.clone(),
            id: id.clone(),
            slug: slugify(h_title),
            markdown: sec_md,
            plain_text: plain,
            word_count: wc,
        });
    }

    let total_words = strip_md_light(&full_markdown).split_whitespace().count();
    LoadedHtmlDoc {
        rel_path: rel_path.to_string(),
        title,
        raw_html: raw_html.to_string(),
        full_markdown,
        sections,
        total_words,
        total_bytes: raw_html.len() as u64,
        parse_ms: started.elapsed().as_secs_f32() * 1000.0,
    }
}

fn collapse_html_whitespace(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_ws = false;
    for ch in s.chars() {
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
    if out.trim().is_empty() {
        String::new()
    } else {
        out
    }
}

fn slugify(s: &str) -> String {
    let raw: String = s
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    raw.split('-')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

fn strip_md_light(md: &str) -> String {
    md.replace("**", "")
        .replace('`', "")
        .replace('|', " ")
        .replace('#', " ")
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

// ---------------------------------------------------------------------------
// Smart Page- & Section-Indexed LLM Context Builders (Budgeted, Never Raw Dumps)
// ---------------------------------------------------------------------------

/// Resolves explicit page numbers & ranges mentioned in a prompt (`page 2`, `pages 1..3`, `p.4`, `p2-p5`).
pub fn resolve_pdf_prompt_pages(prompt: &str, total_pages: usize) -> Vec<usize> {
    if total_pages == 0 {
        return Vec::new();
    }
    static RANGE_RE: OnceLock<Regex> = OnceLock::new();
    static SINGLE_RE: OnceLock<Regex> = OnceLock::new();

    let range_re = RANGE_RE.get_or_init(|| {
        Regex::new(r"(?i)\b(?:pages?|pp?\.?)\s*(\d{1,4})\s*(?:\.\.|-|–|to|through)\s*(?:p\.?\s*)?(\d{1,4})\b").unwrap()
    });
    let single_re = SINGLE_RE
        .get_or_init(|| Regex::new(r"(?i)\b(?:page|p\.?)\s*(\d{1,4})\b").unwrap());

    let mut pages: Vec<usize> = Vec::new();
    let mut seen: HashSet<usize> = HashSet::new();

    for cap in range_re.captures_iter(prompt) {
        let a: usize = cap[1].parse().unwrap_or(0);
        let b: usize = cap[2].parse().unwrap_or(0);
        if a >= 1 && b >= 1 {
            let lo = a.min(b).clamp(1, total_pages);
            let hi = a.max(b).clamp(1, total_pages).min(lo + 5);
            for p in lo..=hi {
                if seen.insert(p) {
                    pages.push(p);
                }
            }
        }
    }
    for cap in single_re.captures_iter(prompt) {
        let p: usize = cap[1].parse().unwrap_or(0);
        if p >= 1 && p <= total_pages && seen.insert(p) {
            pages.push(p);
        }
    }
    pages.truncate(6);
    pages
}

fn prompt_keywords(prompt: &str) -> Vec<String> {
    prompt
        .to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| w.len() >= 3)
        .filter(|w| {
            !matches!(
                *w,
                "the" | "and" | "for" | "with" | "from" | "this" | "that" | "what" | "how"
                    | "does" | "about" | "into" | "page" | "pages" | "pdf" | "html" | "file"
                    | "document" | "summarize" | "summary" | "explain" | "read" | "section"
            )
        })
        .map(str::to_string)
        .collect()
}

/// Builds a strictly budgeted, page-indexed LLM context for a read-only PDF.
/// Never dumps a 200-page PDF raw into Ollama: includes compact page index + explicitly
/// requested pages OR active page + top keyword-matched pages.
pub fn build_pdf_context_for_llm(
    doc: &LoadedPdfDoc,
    prompt: &str,
    active_page_idx: usize,
) -> String {
    let mut ctx = String::new();
    let total = doc.pages.len();
    ctx.push_str(&format!(
        "### Active Read-Only PDF: `{}` (Title: \"{}\" • {} pages • {} words)\n",
        doc.rel_path, doc.title, total, doc.total_words
    ));
    if let Some(ref author) = doc.author {
        ctx.push_str(&format!("- Author: {author}\n"));
    }
    ctx.push_str("- Note: This PDF is **read-only**; cite exact page numbers (e.g., `Page 2`) when answering.\n");

    // Compact page index (up to 30 pages)
    if total > 1 {
        ctx.push_str("\n#### Page Index:\n");
        for p in doc.pages.iter().take(30) {
            let hint = if p.title_hint.is_empty() {
                "(no text)".to_string()
            } else {
                truncate_chars(&p.title_hint, 64)
            };
            ctx.push_str(&format!("- Page {} ({}w): {hint}\n", p.page_num, p.word_count));
        }
        if total > 30 {
            ctx.push_str(&format!("- … ({} more pages; ask for any `page N` explicitly)\n", total - 30));
        }
    }

    let explicit_pages = resolve_pdf_prompt_pages(prompt, total);
    let total_text_len: usize = doc.pages.iter().map(|p| p.text.len()).sum();
    let compact_all = total <= 3 && total_text_len <= 8_000;

    let selected_pages: Vec<usize> = if !explicit_pages.is_empty() {
        explicit_pages
    } else if compact_all {
        (1..=total).collect()
    } else {
        // Active visible page + up to 3 top keyword-matched pages
        let mut chosen: Vec<usize> = Vec::new();
        let active_p = (active_page_idx + 1).clamp(1, total.max(1));
        if total > 0 {
            chosen.push(active_p);
        }
        let kws = prompt_keywords(prompt);
        if !kws.is_empty() {
            let mut scored: Vec<(usize, usize)> = doc
                .pages
                .iter()
                .filter(|p| p.page_num != active_p)
                .map(|p| {
                    let low = p.text.to_ascii_lowercase();
                    let score: usize = kws
                        .iter()
                        .map(|kw| low.matches(kw.as_str()).count().min(5))
                        .sum();
                    (score, p.page_num)
                })
                .filter(|(s, _)| *s > 0)
                .collect();
            scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            for (_, pnum) in scored.into_iter().take(3) {
                if !chosen.contains(&pnum) {
                    chosen.push(pnum);
                }
            }
        }
        chosen.sort_unstable();
        chosen
    };

    ctx.push_str("\n#### Extracted Page Slice(s):\n");
    let mut budget = 12_000usize;
    for pnum in selected_pages {
        if let Some(p) = doc.pages.get(pnum.saturating_sub(1)) {
            if budget == 0 {
                break;
            }
            let body = if p.text.len() > budget {
                format!("{}… [truncated]", truncate_chars(&p.text, budget))
            } else {
                p.text.clone()
            };
            budget = budget.saturating_sub(body.len());
            ctx.push_str(&format!("\n--- Page {} of {} ---\n{}\n", p.page_num, total, body));
        }
    }
    ctx
}

/// Builds a strictly budgeted, section-indexed LLM context for a read-only HTML document.
pub fn build_html_context_for_llm(
    doc: &LoadedHtmlDoc,
    prompt: &str,
    active_section_idx: Option<usize>,
) -> String {
    let mut ctx = String::new();
    ctx.push_str(&format!(
        "### Active Read-Only HTML Document: `{}` (Title: \"{}\" • {} sections • {} words)\n",
        doc.rel_path,
        doc.title,
        doc.sections.len(),
        doc.total_words
    ));
    ctx.push_str("- Note: This HTML document is **read-only**; reference section titles clearly.\n");

    if !doc.sections.is_empty() {
        ctx.push_str("\n#### Section Outline:\n");
        for s in doc.sections.iter().take(30) {
            ctx.push_str(&format!(
                "- #{} {} (`#{}` • {}w)\n",
                s.index + 1,
                s.title,
                s.slug,
                s.word_count
            ));
        }
    }

    if doc.full_markdown.len() <= 8_000 {
        ctx.push_str(&format!("\n#### Rendered Content:\n{}\n", doc.full_markdown));
        return ctx;
    }

    // Budgeted section slicing for large HTML docs
    let mut chosen: Vec<usize> = Vec::new();
    if let Some(sel) = active_section_idx
        && sel < doc.sections.len()
    {
        chosen.push(sel);
    }
    let kws = prompt_keywords(prompt);
    if !kws.is_empty() {
        let mut scored: Vec<(usize, usize)> = doc
            .sections
            .iter()
            .filter(|s| !chosen.contains(&s.index))
            .map(|s| {
                let low_t = s.title.to_ascii_lowercase();
                let low_b = s.plain_text.to_ascii_lowercase();
                let score: usize = kws
                    .iter()
                    .map(|kw| {
                        low_t.matches(kw.as_str()).count() * 4
                            + low_b.matches(kw.as_str()).count().min(5)
                    })
                    .sum();
                (score, s.index)
            })
            .filter(|(s, _)| *s > 0)
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        for (_, idx) in scored.into_iter().take(4) {
            chosen.push(idx);
        }
    }
    if chosen.is_empty() && !doc.sections.is_empty() {
        chosen.push(0);
    }
    chosen.sort_unstable();

    ctx.push_str("\n#### Addressed Section Slice(s):\n");
    let mut budget = 10_000usize;
    for idx in chosen {
        if let Some(sec) = doc.sections.get(idx) {
            if budget == 0 {
                break;
            }
            let body = if sec.markdown.len() > budget {
                format!("{}… [truncated]", truncate_chars(&sec.markdown, budget))
            } else {
                sec.markdown.clone()
            };
            budget = budget.saturating_sub(body.len());
            ctx.push_str(&format!("\n{}\n", body));
        }
    }
    ctx
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_minimal_3page_pdf() -> Vec<u8> {
        let pages = [
            "Executive Overview - Launch Plan 2026",
            "Financial Highlights: Year 1 Revenue $1,010,400 and 68.4% gross margin",
            "Go-to-Market Roadmap: Q1 Loring S15 roaster and Q4 holiday boxes",
        ];
        let mut objs: Vec<Vec<u8>> = Vec::new();
        objs.push(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".to_vec());
        objs.push(b"2 0 obj\n<< /Type /Pages /Kids [4 0 R 6 0 R 8 0 R] /Count 3 >>\nendobj\n".to_vec());
        objs.push(b"3 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n".to_vec());
        for (i, text) in pages.iter().enumerate() {
            let p_id = 4 + i * 2;
            let c_id = p_id + 1;
            let stream = format!("BT /F1 12 Tf 54 740 Td ({text}) Tj ET\n");
            objs.push(
                format!(
                    "{p_id} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents {c_id} 0 R >>\nendobj\n"
                )
                .into_bytes(),
            );
            objs.push(
                format!(
                    "{c_id} 0 obj\n<< /Length {} >>\nstream\n{stream}endstream\nendobj\n",
                    stream.len()
                )
                .into_bytes(),
            );
        }
        let mut out = b"%PDF-1.4\n".to_vec();
        let mut offsets = vec![0usize];
        for o in &objs {
            offsets.push(out.len());
            out.extend_from_slice(o);
        }
        let xref = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len()).as_bytes());
        for off in &offsets[1..] {
            out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", offsets.len())
                .as_bytes(),
        );
        out
    }

    #[test]
    fn loads_multipage_pdf_and_slices_addressed_pages_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let pdf_path = dir.path().join("summary.pdf");
        std::fs::write(&pdf_path, build_minimal_3page_pdf()).unwrap();

        let doc = load_pdf_file(&pdf_path, "summary.pdf").unwrap();
        assert_eq!(doc.page_count(), 3);
        assert!(doc.pages[0].text.contains("Executive Overview"));
        assert!(doc.pages[1].text.contains("1,010,400"));
        assert!(doc.pages[2].text.contains("Go-to-Market"));

        // Explicit page targeting sends ONLY Page 2!
        let ctx_p2 = build_pdf_context_for_llm(&doc, "What is the revenue on page 2?", 0);
        assert!(ctx_p2.contains("--- Page 2 of 3 ---"));
        assert!(ctx_p2.contains("1,010,400"));
        assert!(!ctx_p2.contains("--- Page 3 of 3 ---"));

        // Page range parser handles `pages 1..3`, `p.2`, etc.
        assert_eq!(resolve_pdf_prompt_pages("Compare pages 1..2 and p.3", 5), vec![1, 2, 3]);
    }

    #[test]
    fn converts_html_tables_lists_code_and_indexes_sections() {
        let html = r#"<!DOCTYPE html>
<html>
<head><title>Coffee Brief</title><style>body{color:red}</style></head>
<body>
  <script>alert('ignore me');</script>
  <h1>Market Brief &mdash; 2026</h1>
  <section id="takeaways">
    <h2>Executive Takeaways</h2>
    <ul>
      <li>Growth hit <strong>14.8% YoY</strong>.</li>
      <li>See <a href="https://example.com">full report</a>.</li>
    </ul>
  </section>
  <section id="competitors">
    <h2>Competitor Snapshot</h2>
    <table>
      <thead><tr><th>Roaster</th><th>Price</th></tr></thead>
      <tbody><tr><td>Aether</td><td>$21.00</td></tr></tbody>
    </table>
    <pre><code>{"ok": true}</code></pre>
  </section>
</body>
</html>"#;

        let doc = parse_html_document("brief.html", html);
        assert_eq!(doc.title, "Coffee Brief");
        assert!(!doc.full_markdown.contains("alert("));
        assert!(!doc.full_markdown.contains("color:red"));
        assert!(doc.full_markdown.contains("# Market Brief — 2026"));
        assert!(doc.full_markdown.contains("| Roaster | Price |"));
        assert!(doc.full_markdown.contains("| Aether | $21.00 |"));
        assert!(doc.full_markdown.contains("[full report](https://example.com)"));
        assert!(doc.full_markdown.contains("{\"ok\": true}"));
        assert_eq!(doc.sections.len(), 3);
        assert_eq!(doc.find_section_by_query("competitors"), Some(2));
        assert_eq!(doc.find_section_by_query("takeaways"), Some(1));

        let ctx = build_html_context_for_llm(&doc, "Compare competitors", Some(2));
        assert!(ctx.contains("Competitor Snapshot"));
        assert!(ctx.contains("Aether"));
    }
}
