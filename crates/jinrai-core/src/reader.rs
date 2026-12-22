use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::hash::{Hash, Hasher};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::{Instant, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow};
use lopdf::Document as LopdfDocument;
use quick_xml::Reader as XmlReader;
use quick_xml::events::Event as XmlEvent;
use regex::Regex;
use serde::{Deserialize, Serialize};
use zip::ZipArchive;

use crate::workspace::MAX_PDF_FILE_BYTES;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReadOnlyDocKind {
    Pdf,
    Html,
    Pptx,
    Odp,
    Docx,
    Odt,
}

impl ReadOnlyDocKind {
    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "pdf" => Some(Self::Pdf),
            "html" | "htm" => Some(Self::Html),
            "pptx" => Some(Self::Pptx),
            "odp" => Some(Self::Odp),
            "docx" => Some(Self::Docx),
            "odt" => Some(Self::Odt),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Pdf => "PDF",
            Self::Html => "HTML",
            Self::Pptx => "PPTX",
            Self::Odp => "ODP",
            Self::Docx => "DOCX",
            Self::Odt => "ODT",
        }
    }
}

pub fn is_pdf_path(path: &Path) -> bool {
    ReadOnlyDocKind::from_path(path) == Some(ReadOnlyDocKind::Pdf)
}

pub fn is_html_path(path: &Path) -> bool {
    ReadOnlyDocKind::from_path(path) == Some(ReadOnlyDocKind::Html)
}

pub fn is_pptx_path(path: &Path) -> bool {
    ReadOnlyDocKind::from_path(path) == Some(ReadOnlyDocKind::Pptx)
}

pub fn is_odp_path(path: &Path) -> bool {
    ReadOnlyDocKind::from_path(path) == Some(ReadOnlyDocKind::Odp)
}

pub fn is_deck_path(path: &Path) -> bool {
    matches!(
        ReadOnlyDocKind::from_path(path),
        Some(ReadOnlyDocKind::Pptx | ReadOnlyDocKind::Odp)
    )
}

pub fn is_docx_path(path: &Path) -> bool {
    ReadOnlyDocKind::from_path(path) == Some(ReadOnlyDocKind::Docx)
}

pub fn is_odt_path(path: &Path) -> bool {
    ReadOnlyDocKind::from_path(path) == Some(ReadOnlyDocKind::Odt)
}

pub fn is_word_doc_path(path: &Path) -> bool {
    matches!(
        ReadOnlyDocKind::from_path(path),
        Some(ReadOnlyDocKind::Docx | ReadOnlyDocKind::Odt)
    )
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
        Regex::new(r"(?i)\b(?:pages?|pp?\.?)\s*\[?\s*(\d{1,4})\s*(?:\.\.|-|–|to|through)\s*(?:p\.?\s*)?(\d{1,4})\s*\]?").unwrap()
    });
    let single_re = SINGLE_RE
        .get_or_init(|| Regex::new(r"(?i)\b(?:page(?:\s*\[|\s+)|p\.?\s*)(\d{1,4})").unwrap());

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
    for addr in crate::dataspace::extract_dataspace_addresses(prompt) {
        let sq = addr.to_section_query();
        if !sq.is_empty()
            && let Some(sec_idx) = doc.find_section_by_query(&sq)
            && !chosen.contains(&sec_idx)
        {
            chosen.push(sec_idx);
        }
    }
    if let Some(sel) = active_section_idx
        && sel < doc.sections.len()
        && !chosen.contains(&sel)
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

// ---------------------------------------------------------------------------
// Slide Deck Engine — Pure-Rust ZIP + XML (.pptx OOXML & .odp OpenDocument)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeckKind {
    Pptx,
    Odp,
}

impl DeckKind {
    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "pptx" => Some(Self::Pptx),
            "odp" => Some(Self::Odp),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Pptx => "PPTX",
            Self::Odp => "ODP",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeckBullet {
    /// 0 = top-level bullet/paragraph, 1+ = nested sub-bullet.
    pub level: usize,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeckTable {
    pub rows: Vec<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeckSlide {
    /// 1-based slide number.
    pub slide_num: usize,
    pub title: String,
    pub subtitle: String,
    pub bullets: Vec<DeckBullet>,
    pub tables: Vec<DeckTable>,
    pub notes: String,
    pub media: Vec<String>,
    /// Extracted plain text (title, subtitle, bullets, tables) for search & plain-text view.
    pub plain_text: String,
    pub word_count: usize,
}

impl DeckSlide {
    pub fn breadcrumb_label(&self, total_slides: usize) -> String {
        let heading = self.title.trim();
        if heading.is_empty() {
            format!("Slide {} / {}", self.slide_num, total_slides)
        } else {
            format!(
                "Slide {} / {} — {}",
                self.slide_num,
                total_slides,
                truncate_chars(heading, 36)
            )
        }
    }

    /// Renders this slide into clean formatted Markdown for the Document Column viewer or export.
    pub fn to_markdown(&self, total_slides: usize, include_notes: bool) -> String {
        let mut out = String::new();
        let heading = self.title.trim();
        if heading.is_empty() {
            out.push_str(&format!("## Slide {} / {}\n\n", self.slide_num, total_slides));
        } else {
            out.push_str(&format!(
                "## Slide {} / {} — {}\n\n",
                self.slide_num, total_slides, heading
            ));
        }
        if !self.subtitle.trim().is_empty() {
            out.push_str(&format!("*{}*\n\n", self.subtitle.trim()));
        }
        if !self.bullets.is_empty() {
            for b in &self.bullets {
                let indent = "  ".repeat(b.level.min(5));
                out.push_str(&format!("{indent}- {}\n", b.text.trim()));
            }
            out.push('\n');
        }
        for tbl in &self.tables {
            if tbl.rows.is_empty() {
                continue;
            }
            let max_cols = tbl.rows.iter().map(|r| r.len()).max().unwrap_or(0);
            if max_cols == 0 {
                continue;
            }
            for (r_idx, row) in tbl.rows.iter().enumerate() {
                out.push('|');
                for c in 0..max_cols {
                    let cell = row
                        .get(c)
                        .map(|s| s.replace('|', "\\|").replace('\n', " "))
                        .unwrap_or_default();
                    out.push_str(&format!(" {} |", cell.trim()));
                }
                out.push('\n');
                if r_idx == 0 {
                    out.push('|');
                    for _ in 0..max_cols {
                        out.push_str(" --- |");
                    }
                    out.push('\n');
                }
            }
            out.push('\n');
        }
        if !self.media.is_empty() {
            out.push_str(&format!("> **Embedded Media:** {}\n\n", self.media.join(", ")));
        }
        if self.bullets.is_empty() && self.tables.is_empty() && self.subtitle.trim().is_empty() {
            if self.media.is_empty() {
                out.push_str("*No body text on this slide.*\n\n");
            }
        }
        if include_notes && !self.notes.trim().is_empty() {
            out.push_str("---\n\n### Speaker Notes\n\n");
            for para in self.notes.lines() {
                let t = para.trim();
                if !t.is_empty() {
                    out.push_str(&format!("> {t}\n"));
                }
            }
            out.push('\n');
        }
        out
    }

    /// Plain-text representation for `Ctrl+Shift+M` Formatted ↔ Plain Text flip.
    pub fn to_plain_text(&self, total_slides: usize, include_notes: bool) -> String {
        let mut out = format!("=== Slide {} / {} ===\n", self.slide_num, total_slides);
        if !self.title.trim().is_empty() {
            out.push_str(&format!("Title: {}\n", self.title.trim()));
        }
        if !self.subtitle.trim().is_empty() {
            out.push_str(&format!("Subtitle: {}\n", self.subtitle.trim()));
        }
        if !self.bullets.is_empty() {
            out.push('\n');
            for b in &self.bullets {
                let indent = "  ".repeat(b.level.min(5));
                out.push_str(&format!("{indent}- {}\n", b.text.trim()));
            }
        }
        for tbl in &self.tables {
            if !tbl.rows.is_empty() {
                out.push('\n');
                for row in &tbl.rows {
                    out.push_str(&row.join("\t"));
                    out.push('\n');
                }
            }
        }
        if !self.media.is_empty() {
            out.push_str(&format!("\n[Media: {}]\n", self.media.join(", ")));
        }
        if include_notes && !self.notes.trim().is_empty() {
            out.push_str(&format!("\n[Speaker Notes]\n{}\n", self.notes.trim()));
        }
        out
    }
}

#[derive(Debug, Clone)]
pub struct LoadedDeckDoc {
    pub rel_path: String,
    pub canonical_path: PathBuf,
    pub kind: DeckKind,
    pub title: String,
    pub author: Option<String>,
    pub slides: Vec<DeckSlide>,
    pub total_words: usize,
    pub total_notes_words: usize,
    pub total_media: usize,
    pub total_bytes: u64,
    pub parse_ms: f32,
}

impl LoadedDeckDoc {
    pub fn slide_count(&self) -> usize {
        self.slides.len()
    }

    pub fn slide(&self, idx_0based: usize) -> Option<&DeckSlide> {
        self.slides.get(idx_0based)
    }

    pub fn slide_markdown(&self, idx_0based: usize, include_notes: bool) -> String {
        let total = self.slides.len();
        self.slides
            .get(idx_0based)
            .map(|s| s.to_markdown(total, include_notes))
            .unwrap_or_default()
    }

    pub fn slide_plain_text(&self, idx_0based: usize, include_notes: bool) -> String {
        let total = self.slides.len();
        self.slides
            .get(idx_0based)
            .map(|s| s.to_plain_text(total, include_notes))
            .unwrap_or_default()
    }

    /// Full multi-slide handout Markdown (with page breaks between slides) for `/export-pdf` & `/export-html`.
    pub fn full_markdown(&self, include_notes: bool) -> String {
        let mut out = format!("# {}\n\n", self.title);
        let mut meta = vec![
            format!("**Format:** {}", self.kind.label()),
            format!("**Slides:** {}", self.slides.len()),
            format!("**Words:** {}", self.total_words),
        ];
        if let Some(ref author) = self.author {
            meta.push(format!("**Author:** {author}"));
        }
        out.push_str(&format!("> {}\n\n", meta.join(" • ")));
        let total = self.slides.len();
        for (idx, slide) in self.slides.iter().enumerate() {
            if idx > 0 {
                out.push_str("\n<!-- pagebreak -->\n\n");
            }
            out.push_str(&slide.to_markdown(total, include_notes));
        }
        out
    }

    /// Resolves a `/page` or `/path` slide query: `"2"`, `"s.2"`, `"slide 2"`, `"slide_2"`, `"#2"`,
    /// or case-insensitive substring match against slide titles / plain text.
    pub fn find_slide_by_query(&self, query: &str) -> Option<usize> {
        let q = query.trim();
        if q.is_empty() || self.slides.is_empty() {
            return None;
        }
        let low = q.to_ascii_lowercase();
        let num_str = low
            .strip_prefix("slide ")
            .or_else(|| low.strip_prefix("slide_"))
            .or_else(|| low.strip_prefix("slide."))
            .or_else(|| low.strip_prefix("s."))
            .or_else(|| low.strip_prefix('#'))
            .unwrap_or(low.as_str())
            .trim();
        if let Ok(n) = num_str.parse::<usize>()
            && n >= 1
            && n <= self.slides.len()
        {
            return Some(n - 1);
        }
        // Exact or substring match against slide title first
        if let Some(s) = self
            .slides
            .iter()
            .find(|s| s.title.to_ascii_lowercase().contains(&low))
        {
            return Some(s.slide_num - 1);
        }
        // Fallback: substring match against full slide plain text or speaker notes
        self.slides
            .iter()
            .find(|s| {
                s.plain_text.to_ascii_lowercase().contains(&low)
                    || s.notes.to_ascii_lowercase().contains(&low)
            })
            .map(|s| s.slide_num - 1)
    }
}

/// Loads a `.pptx` or `.odp` presentation purely in Rust using `zip` + `quick-xml`.
/// Safe for background threads (`rt.spawn_blocking`) and sub-20 ms for typical decks.
pub fn load_deck_file(path: &Path, rel_path: &str) -> Result<LoadedDeckDoc> {
    let t0 = Instant::now();
    let kind = DeckKind::from_path(path)
        .ok_or_else(|| anyhow!("unsupported slide deck extension: {rel_path}"))?;
    let meta = std::fs::metadata(path)
        .with_context(|| format!("failed to stat slide deck {rel_path}"))?;
    let total_bytes = meta.len();
    if total_bytes > MAX_PDF_FILE_BYTES {
        return Err(anyhow!(
            "slide deck exceeds 50 MiB read-only limit ({} MiB): {rel_path}",
            total_bytes / (1024 * 1024)
        ));
    }
    let file = File::open(path).with_context(|| format!("failed to open slide deck {rel_path}"))?;
    let mut archive = ZipArchive::new(file)
        .with_context(|| format!("invalid ZIP container in slide deck {rel_path}"))?;

    let (meta_title, author, slides) = match kind {
        DeckKind::Pptx => parse_pptx_archive(&mut archive)?,
        DeckKind::Odp => parse_odp_archive(&mut archive)?,
    };

    let fallback_title = slides
        .first()
        .map(|s| s.title.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            Path::new(rel_path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(rel_path)
                .to_string()
        });
    let title = meta_title
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .unwrap_or(fallback_title);

    let total_words: usize = slides.iter().map(|s| s.word_count).sum();
    let total_notes_words: usize = slides
        .iter()
        .map(|s| s.notes.split_whitespace().count())
        .sum();
    let total_media: usize = slides.iter().map(|s| s.media.len()).sum();

    Ok(LoadedDeckDoc {
        rel_path: rel_path.to_string(),
        canonical_path: path.canonicalize().unwrap_or_else(|_| path.to_path_buf()),
        kind,
        title,
        author,
        slides,
        total_words,
        total_notes_words,
        total_media,
        total_bytes,
        parse_ms: t0.elapsed().as_secs_f32() * 1000.0,
    })
}

fn read_zip_entry_string(archive: &mut ZipArchive<File>, name: &str) -> Option<String> {
    let mut entry = archive.by_name(name).ok()?;
    let mut s = String::new();
    entry.read_to_string(&mut s).ok()?;
    Some(s)
}

/// Resolves a relative OOXML relationship target (e.g. `../notesSlides/notesSlide1.xml`)
/// against a ZIP base directory (e.g. `ppt/slides`).
fn resolve_zip_rel_path(base_dir: &str, target: &str) -> String {
    let clean = target.trim().replace('\\', "/");
    if let Some(abs) = clean.strip_prefix('/') {
        return abs.to_string();
    }
    let mut parts: Vec<&str> = base_dir
        .split('/')
        .filter(|p| !p.is_empty())
        .collect();
    for seg in clean.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

fn collapse_inline_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_ws = true;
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
    while out.ends_with(' ') {
        out.pop();
    }
    out
}

fn xml_local_name(name: &str) -> &str {
    name.rsplit_once(':').map(|(_, l)| l).unwrap_or(name)
}

fn xml_attr_by_local(e: &quick_xml::events::BytesStart<'_>, local: &str) -> Option<String> {
    for attr in e.attributes().flatten() {
        let key = attr.key.as_ref();
        if xml_local_name(key) == local {
            return Some(decode_html_entities(attr.value.as_ref()));
        }
    }
    None
}

fn parse_dublin_core_meta(xml: &str) -> (Option<String>, Option<String>) {
    let mut reader = XmlReader::from_str(xml);
    let mut buf = Vec::new();
    let mut active_tag: Option<&'static str> = None;
    let mut title = String::new();
    let mut creator = String::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(XmlEvent::Start(e)) => {
                let qn = e.name();
                active_tag = match xml_local_name(qn.as_ref()) {
                    "title" => Some("title"),
                    "creator" | "initial-creator" => Some("creator"),
                    _ => None,
                };
            }
            Ok(XmlEvent::Text(t)) => {
                let decoded = decode_html_entities(t.as_ref());
                match active_tag {
                    Some("title") => title.push_str(&decoded),
                    Some("creator") if creator.is_empty() => creator.push_str(&decoded),
                    _ => {}
                }
            }
            Ok(XmlEvent::GeneralRef(r)) => {
                let decoded = decode_html_entities(&format!("&{};", r.as_ref()));
                match active_tag {
                    Some("title") => title.push_str(&decoded),
                    Some("creator") if creator.is_empty() => creator.push_str(&decoded),
                    _ => {}
                }
            }
            Ok(XmlEvent::End(_)) => active_tag = None,
            Ok(XmlEvent::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    let t = title.trim().to_string();
    let c = creator.trim().to_string();
    (
        (!t.is_empty()).then_some(t),
        (!c.is_empty()).then_some(c),
    )
}

#[derive(Debug, Clone)]
struct OoxmlRel {
    id: String,
    rel_type: String,
    target: String,
}

fn parse_ooxml_rels(xml: &str) -> Vec<OoxmlRel> {
    let mut reader = XmlReader::from_str(xml);
    let mut buf = Vec::new();
    let mut rels = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(XmlEvent::Empty(e)) | Ok(XmlEvent::Start(e)) => {
                if xml_local_name(e.name().as_ref()) == "Relationship" {
                    let id = xml_attr_by_local(&e, "Id").unwrap_or_default();
                    let rel_type = xml_attr_by_local(&e, "Type").unwrap_or_default();
                    let target = xml_attr_by_local(&e, "Target").unwrap_or_default();
                    if !id.is_empty() && !target.is_empty() {
                        rels.push(OoxmlRel {
                            id,
                            rel_type,
                            target,
                        });
                    }
                }
            }
            Ok(XmlEvent::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    rels
}

fn parse_pptx_slide_order(archive: &mut ZipArchive<File>) -> Vec<String> {
    let mut ordered: Vec<String> = Vec::new();
    if let (Some(pres_xml), Some(rels_xml)) = (
        read_zip_entry_string(archive, "ppt/presentation.xml"),
        read_zip_entry_string(archive, "ppt/_rels/presentation.xml.rels"),
    ) {
        let rel_map: HashMap<String, String> = parse_ooxml_rels(&rels_xml)
            .into_iter()
            .map(|r| (r.id, resolve_zip_rel_path("ppt", &r.target)))
            .collect();
        let mut reader = XmlReader::from_str(&pres_xml);
        let mut buf = Vec::new();
        loop {
            match reader.read_event_into(&mut buf) {
                Ok(XmlEvent::Empty(e)) | Ok(XmlEvent::Start(e)) => {
                    if xml_local_name(e.name().as_ref()) == "sldId" {
                        // Look for `r:id` (distinct from numeric `id="256"`)
                        let mut rid = None;
                        for attr in e.attributes().flatten() {
                            let k = attr.key.as_ref();
                            if k == "r:id" || k.ends_with(":id") {
                                rid = Some(decode_html_entities(attr.value.as_ref()));
                                break;
                            }
                        }
                        if let Some(rid) = rid
                            && let Some(target) = rel_map.get(&rid)
                            && !ordered.contains(target)
                        {
                            ordered.push(target.clone());
                        }
                    }
                }
                Ok(XmlEvent::Eof) | Err(_) => break,
                _ => {}
            }
            buf.clear();
        }
    }

    if ordered.is_empty() {
        // Fallback: collect all `ppt/slides/slideN.xml` entries sorted by natural slide number
        let mut fallback: Vec<(usize, String)> = Vec::new();
        for i in 0..archive.len() {
            if let Ok(f) = archive.by_index(i)
                && let Ok(name_cow) = f.name()
            {
                let name = name_cow.into_owned();
                if name.starts_with("ppt/slides/slide") && name.ends_with(".xml") {
                    let stem = name
                        .trim_start_matches("ppt/slides/slide")
                        .trim_end_matches(".xml");
                    let num = stem.parse::<usize>().unwrap_or(usize::MAX);
                    fallback.push((num, name));
                }
            }
        }
        fallback.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        ordered = fallback.into_iter().map(|(_, n)| n).collect();
    }
    ordered
}

fn parse_pptx_archive(
    archive: &mut ZipArchive<File>,
) -> Result<(Option<String>, Option<String>, Vec<DeckSlide>)> {
    let (meta_title, author) = read_zip_entry_string(archive, "docProps/core.xml")
        .map(|xml| parse_dublin_core_meta(&xml))
        .unwrap_or((None, None));

    let slide_paths = parse_pptx_slide_order(archive);
    if slide_paths.is_empty() {
        return Err(anyhow!("no slides found inside PPTX archive"));
    }

    let mut slides = Vec::with_capacity(slide_paths.len());
    for (idx, slide_path) in slide_paths.iter().enumerate() {
        let Some(slide_xml) = read_zip_entry_string(archive, slide_path) else {
            continue;
        };
        // Locate slide relationships for speaker notes & embedded media
        let (base_dir, file_name) = slide_path
            .rsplit_once('/')
            .unwrap_or(("ppt/slides", slide_path.as_str()));
        let rels_path = format!("{base_dir}/_rels/{file_name}.rels");
        let mut notes_path: Option<String> = None;
        let mut media: Vec<String> = Vec::new();
        if let Some(rels_xml) = read_zip_entry_string(archive, &rels_path) {
            for r in parse_ooxml_rels(&rels_xml) {
                let t_low = r.rel_type.to_ascii_lowercase();
                let target_low = r.target.to_ascii_lowercase();
                if t_low.ends_with("/notesslide") || target_low.contains("notesslide") {
                    notes_path = Some(resolve_zip_rel_path(base_dir, &r.target));
                } else if t_low.ends_with("/image")
                    || t_low.ends_with("/audio")
                    || t_low.ends_with("/video")
                    || target_low.contains("/media/")
                {
                    let resolved = resolve_zip_rel_path(base_dir, &r.target);
                    let fname = resolved
                        .rsplit('/')
                        .next()
                        .unwrap_or(&resolved)
                        .to_string();
                    if !fname.is_empty() && !media.contains(&fname) {
                        media.push(fname);
                    }
                }
            }
        }

        let notes = notes_path
            .as_deref()
            .and_then(|p| read_zip_entry_string(archive, p))
            .map(|xml| parse_pptx_notes_xml(&xml))
            .unwrap_or_default();

        let slide = parse_pptx_slide_xml(idx + 1, &slide_xml, notes, media);
        slides.push(slide);
    }

    Ok((meta_title, author, slides))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShapeRole {
    Body,
    Title,
    Subtitle,
    Boilerplate,
}

fn parse_pptx_slide_xml(
    slide_num: usize,
    xml: &str,
    notes: String,
    media: Vec<String>,
) -> DeckSlide {
    let mut reader = XmlReader::from_str(xml);
    let mut buf = Vec::new();

    let mut title_parts: Vec<String> = Vec::new();
    let mut subtitle_parts: Vec<String> = Vec::new();
    let mut bullets: Vec<DeckBullet> = Vec::new();
    let mut tables: Vec<DeckTable> = Vec::new();

    let mut in_sp = false;
    let mut sp_role = ShapeRole::Body;
    let mut in_tx_body = false;

    let mut in_tbl = false;
    let mut cur_table: Vec<Vec<String>> = Vec::new();
    let mut cur_row: Vec<String> = Vec::new();
    let mut in_tc = false;
    let mut cur_cell_paras: Vec<String> = Vec::new();

    let mut in_p = false;
    let mut cur_p_lvl: usize = 0;
    let mut cur_p_text = String::new();
    let mut in_t = false;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(XmlEvent::Start(e)) => {
                let qn = e.name();
                let local = xml_local_name(qn.as_ref());
                match local {
                    "sp" => {
                        in_sp = true;
                        sp_role = ShapeRole::Body;
                    }
                    "ph" if in_sp => {
                        if let Some(ph_type) = xml_attr_by_local(&e, "type") {
                            sp_role = match ph_type.as_str() {
                                "title" | "ctrTitle" => ShapeRole::Title,
                                "subTitle" => ShapeRole::Subtitle,
                                "sldNum" | "dt" | "ftr" | "hdr" => ShapeRole::Boilerplate,
                                _ => ShapeRole::Body,
                            };
                        }
                    }
                    "txBody" if in_sp => in_tx_body = true,
                    "tbl" => {
                        in_tbl = true;
                        cur_table.clear();
                    }
                    "tr" if in_tbl => cur_row.clear(),
                    "tc" if in_tbl => {
                        in_tc = true;
                        cur_cell_paras.clear();
                    }
                    "p" if in_tx_body || in_tc => {
                        in_p = true;
                        cur_p_lvl = 0;
                        cur_p_text.clear();
                    }
                    "pPr" if in_p => {
                        if let Some(lvl_str) = xml_attr_by_local(&e, "lvl")
                            && let Ok(lvl) = lvl_str.parse::<usize>()
                        {
                            cur_p_lvl = lvl;
                        }
                    }
                    "t" if in_p => in_t = true,
                    "br" if in_p => cur_p_text.push(' '),
                    "tab" if in_p => cur_p_text.push(' '),
                    _ => {}
                }
            }
            Ok(XmlEvent::Empty(e)) => {
                let qn = e.name();
                let local = xml_local_name(qn.as_ref());
                match local {
                    "ph" if in_sp => {
                        if let Some(ph_type) = xml_attr_by_local(&e, "type") {
                            sp_role = match ph_type.as_str() {
                                "title" | "ctrTitle" => ShapeRole::Title,
                                "subTitle" => ShapeRole::Subtitle,
                                "sldNum" | "dt" | "ftr" | "hdr" => ShapeRole::Boilerplate,
                                _ => ShapeRole::Body,
                            };
                        }
                    }
                    "pPr" if in_p => {
                        if let Some(lvl_str) = xml_attr_by_local(&e, "lvl")
                            && let Ok(lvl) = lvl_str.parse::<usize>()
                        {
                            cur_p_lvl = lvl;
                        }
                    }
                    "br" if in_p => cur_p_text.push(' '),
                    "tab" if in_p => cur_p_text.push(' '),
                    _ => {}
                }
            }
            Ok(XmlEvent::Text(t)) if in_t => {
                cur_p_text.push_str(&decode_html_entities(t.as_ref()));
            }
            Ok(XmlEvent::GeneralRef(r)) if in_t => {
                cur_p_text.push_str(&decode_html_entities(&format!("&{};", r.as_ref())));
            }
            Ok(XmlEvent::End(e)) => {
                let qn = e.name();
                let local = xml_local_name(qn.as_ref());
                match local {
                    "t" => in_t = false,
                    "p" if in_p => {
                        in_p = false;
                        let cleaned = collapse_inline_ws(&cur_p_text);
                        if !cleaned.is_empty() {
                            if in_tc {
                                cur_cell_paras.push(cleaned);
                            } else if in_tx_body {
                                match sp_role {
                                    ShapeRole::Title => title_parts.push(cleaned),
                                    ShapeRole::Subtitle => subtitle_parts.push(cleaned),
                                    ShapeRole::Boilerplate => {}
                                    ShapeRole::Body => bullets.push(DeckBullet {
                                        level: cur_p_lvl,
                                        text: cleaned,
                                    }),
                                }
                            }
                        }
                        cur_p_text.clear();
                    }
                    "tc" if in_tc => {
                        in_tc = false;
                        cur_row.push(cur_cell_paras.join(" "));
                        cur_cell_paras.clear();
                    }
                    "tr" if in_tbl => {
                        if cur_row.iter().any(|c| !c.trim().is_empty()) {
                            cur_table.push(std::mem::take(&mut cur_row));
                        } else {
                            cur_row.clear();
                        }
                    }
                    "tbl" if in_tbl => {
                        in_tbl = false;
                        if !cur_table.is_empty() {
                            tables.push(DeckTable {
                                rows: std::mem::take(&mut cur_table),
                            });
                        }
                    }
                    "txBody" => in_tx_body = false,
                    "sp" => {
                        in_sp = false;
                        in_tx_body = false;
                        sp_role = ShapeRole::Body;
                    }
                    _ => {}
                }
            }
            Ok(XmlEvent::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    finalize_deck_slide(
        slide_num,
        title_parts.join(" "),
        subtitle_parts.join(" "),
        bullets,
        tables,
        notes,
        media,
    )
}

fn parse_pptx_notes_xml(xml: &str) -> String {
    let mut reader = XmlReader::from_str(xml);
    let mut buf = Vec::new();
    let mut paras: Vec<String> = Vec::new();
    let mut in_sp = false;
    let mut skip_shape = false;
    let mut in_p = false;
    let mut in_t = false;
    let mut cur_p = String::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(XmlEvent::Start(e)) => {
                let qn = e.name();
                let local = xml_local_name(qn.as_ref());
                match local {
                    "sp" => {
                        in_sp = true;
                        skip_shape = false;
                    }
                    "ph" if in_sp => {
                        if let Some(ph_type) = xml_attr_by_local(&e, "type")
                            && matches!(ph_type.as_str(), "sldNum" | "sldImg" | "dt" | "ftr" | "hdr")
                        {
                            skip_shape = true;
                        }
                    }
                    "p" if in_sp && !skip_shape => {
                        in_p = true;
                        cur_p.clear();
                    }
                    "t" if in_p => in_t = true,
                    "br" if in_p => cur_p.push(' '),
                    _ => {}
                }
            }
            Ok(XmlEvent::Empty(e)) => {
                let qn = e.name();
                let local = xml_local_name(qn.as_ref());
                if local == "ph" && in_sp {
                    if let Some(ph_type) = xml_attr_by_local(&e, "type")
                        && matches!(ph_type.as_str(), "sldNum" | "sldImg" | "dt" | "ftr" | "hdr")
                    {
                        skip_shape = true;
                    }
                } else if local == "br" && in_p {
                    cur_p.push(' ');
                }
            }
            Ok(XmlEvent::Text(t)) if in_t => {
                cur_p.push_str(&decode_html_entities(t.as_ref()));
            }
            Ok(XmlEvent::GeneralRef(r)) if in_t => {
                cur_p.push_str(&decode_html_entities(&format!("&{};", r.as_ref())));
            }
            Ok(XmlEvent::End(e)) => {
                let qn = e.name();
                let local = xml_local_name(qn.as_ref());
                match local {
                    "t" => in_t = false,
                    "p" if in_p => {
                        in_p = false;
                        let cleaned = collapse_inline_ws(&cur_p);
                        if !cleaned.is_empty() {
                            paras.push(cleaned);
                        }
                        cur_p.clear();
                    }
                    "sp" => {
                        in_sp = false;
                        skip_shape = false;
                        in_p = false;
                        in_t = false;
                    }
                    _ => {}
                }
            }
            Ok(XmlEvent::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    paras.join("\n")
}

fn parse_odp_archive(
    archive: &mut ZipArchive<File>,
) -> Result<(Option<String>, Option<String>, Vec<DeckSlide>)> {
    let (meta_title, author) = read_zip_entry_string(archive, "meta.xml")
        .map(|xml| parse_dublin_core_meta(&xml))
        .unwrap_or((None, None));
    let content_xml = read_zip_entry_string(archive, "content.xml")
        .ok_or_else(|| anyhow!("missing content.xml inside ODP archive"))?;

    let mut reader = XmlReader::from_str(&content_xml);
    let mut buf = Vec::new();
    let mut slides: Vec<DeckSlide> = Vec::new();

    let mut in_page = false;
    let mut page_name = String::new();
    let mut in_notes = false;
    let mut frame_role = ShapeRole::Body;
    let mut list_depth: usize = 0;

    let mut title_parts: Vec<String> = Vec::new();
    let mut subtitle_parts: Vec<String> = Vec::new();
    let mut bullets: Vec<DeckBullet> = Vec::new();
    let mut tables: Vec<DeckTable> = Vec::new();
    let mut notes_parts: Vec<String> = Vec::new();
    let mut media: Vec<String> = Vec::new();

    let mut in_table = false;
    let mut cur_table: Vec<Vec<String>> = Vec::new();
    let mut cur_row: Vec<String> = Vec::new();
    let mut in_cell = false;
    let mut cell_repeat: usize = 1;
    let mut cur_cell_paras: Vec<String> = Vec::new();

    let mut in_text_p = false;
    let mut skip_field_depth: usize = 0;
    let mut cur_p = String::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(XmlEvent::Start(e)) => {
                let qn = e.name();
                let local = xml_local_name(qn.as_ref());
                match local {
                    "page" => {
                        in_page = true;
                        page_name = xml_attr_by_local(&e, "name").unwrap_or_default();
                        in_notes = false;
                        frame_role = ShapeRole::Body;
                        list_depth = 0;
                        title_parts.clear();
                        subtitle_parts.clear();
                        bullets.clear();
                        tables.clear();
                        notes_parts.clear();
                        media.clear();
                    }
                    "notes" if in_page => {
                        in_notes = true;
                        frame_role = ShapeRole::Body;
                    }
                    "frame" if in_page => {
                        frame_role = match xml_attr_by_local(&e, "class").as_deref() {
                            Some("title") => ShapeRole::Title,
                            Some("subtitle") => ShapeRole::Subtitle,
                            Some("page-number" | "date-time" | "footer" | "header") => {
                                ShapeRole::Boilerplate
                            }
                            _ => ShapeRole::Body,
                        };
                    }
                    "list" if in_page && !in_notes => {
                        list_depth = list_depth.saturating_add(1);
                    }
                    "table" if in_page && !in_notes => {
                        in_table = true;
                        cur_table.clear();
                    }
                    "table-row" if in_table => cur_row.clear(),
                    "table-cell" if in_table => {
                        in_cell = true;
                        cur_cell_paras.clear();
                        cell_repeat = xml_attr_by_local(&e, "number-columns-repeated")
                            .and_then(|s| s.parse::<usize>().ok())
                            .unwrap_or(1)
                            .clamp(1, 32);
                    }
                    "image" if in_page && !in_notes => {
                        if let Some(href) = xml_attr_by_local(&e, "href") {
                            let fname = href.rsplit('/').next().unwrap_or(&href).to_string();
                            if !fname.is_empty() && !media.contains(&fname) {
                                media.push(fname);
                            }
                        }
                    }
                    "p" | "h" if in_page => {
                        in_text_p = true;
                        cur_p.clear();
                    }
                    "page-number" | "date-time" if in_text_p => {
                        skip_field_depth = skip_field_depth.saturating_add(1);
                    }
                    "s" if in_text_p => {
                        let c = xml_attr_by_local(&e, "c")
                            .and_then(|s| s.parse::<usize>().ok())
                            .unwrap_or(1)
                            .min(8);
                        for _ in 0..c {
                            cur_p.push(' ');
                        }
                    }
                    "tab" | "line-break" if in_text_p => cur_p.push(' '),
                    _ => {}
                }
            }
            Ok(XmlEvent::Empty(e)) => {
                let qn = e.name();
                let local = xml_local_name(qn.as_ref());
                match local {
                    "image" if in_page && !in_notes => {
                        if let Some(href) = xml_attr_by_local(&e, "href") {
                            let fname = href.rsplit('/').next().unwrap_or(&href).to_string();
                            if !fname.is_empty() && !media.contains(&fname) {
                                media.push(fname);
                            }
                        }
                    }
                    "s" if in_text_p => {
                        let c = xml_attr_by_local(&e, "c")
                            .and_then(|s| s.parse::<usize>().ok())
                            .unwrap_or(1)
                            .min(8);
                        for _ in 0..c {
                            cur_p.push(' ');
                        }
                    }
                    "tab" | "line-break" if in_text_p => cur_p.push(' '),
                    "table-cell" if in_table => {
                        let rep = xml_attr_by_local(&e, "number-columns-repeated")
                            .and_then(|s| s.parse::<usize>().ok())
                            .unwrap_or(1)
                            .clamp(1, 8);
                        for _ in 0..rep {
                            cur_row.push(String::new());
                        }
                    }
                    _ => {}
                }
            }
            Ok(XmlEvent::Text(t)) if in_text_p && skip_field_depth == 0 => {
                cur_p.push_str(&decode_html_entities(t.as_ref()));
            }
            Ok(XmlEvent::GeneralRef(r)) if in_text_p && skip_field_depth == 0 => {
                cur_p.push_str(&decode_html_entities(&format!("&{};", r.as_ref())));
            }
            Ok(XmlEvent::End(e)) => {
                let qn = e.name();
                let local = xml_local_name(qn.as_ref());
                match local {
                    "page-number" | "date-time" => {
                        skip_field_depth = skip_field_depth.saturating_sub(1);
                    }
                    "p" | "h" if in_text_p => {
                        in_text_p = false;
                        let cleaned = collapse_inline_ws(&cur_p);
                        if !cleaned.is_empty() {
                            if in_notes {
                                if frame_role != ShapeRole::Boilerplate {
                                    notes_parts.push(cleaned);
                                }
                            } else if in_cell {
                                cur_cell_paras.push(cleaned);
                            } else {
                                match frame_role {
                                    ShapeRole::Title => title_parts.push(cleaned),
                                    ShapeRole::Subtitle => subtitle_parts.push(cleaned),
                                    ShapeRole::Boilerplate => {}
                                    ShapeRole::Body => bullets.push(DeckBullet {
                                        level: list_depth.saturating_sub(1),
                                        text: cleaned,
                                    }),
                                }
                            }
                        }
                        cur_p.clear();
                    }
                    "table-cell" if in_cell => {
                        in_cell = false;
                        let joined = cur_cell_paras.join(" ");
                        let reps = if joined.is_empty() {
                            cell_repeat.min(8)
                        } else {
                            cell_repeat
                        };
                        for _ in 0..reps {
                            cur_row.push(joined.clone());
                        }
                        cur_cell_paras.clear();
                    }
                    "table-row" if in_table => {
                        while cur_row.last().is_some_and(|c| c.trim().is_empty()) {
                            cur_row.pop();
                        }
                        if !cur_row.is_empty() {
                            cur_table.push(std::mem::take(&mut cur_row));
                        }
                    }
                    "table" if in_table => {
                        in_table = false;
                        if !cur_table.is_empty() {
                            tables.push(DeckTable {
                                rows: std::mem::take(&mut cur_table),
                            });
                        }
                    }
                    "list" => list_depth = list_depth.saturating_sub(1),
                    "frame" => frame_role = ShapeRole::Body,
                    "notes" => in_notes = false,
                    "page" if in_page => {
                        in_page = false;
                        let mut title = title_parts.join(" ");
                        if title.trim().is_empty()
                            && !page_name.trim().is_empty()
                            && !page_name.to_ascii_lowercase().starts_with("page")
                        {
                            title = page_name.trim().to_string();
                        }
                        let slide_num = slides.len() + 1;
                        slides.push(finalize_deck_slide(
                            slide_num,
                            title,
                            subtitle_parts.join(" "),
                            std::mem::take(&mut bullets),
                            std::mem::take(&mut tables),
                            notes_parts.join("\n"),
                            std::mem::take(&mut media),
                        ));
                    }
                    _ => {}
                }
            }
            Ok(XmlEvent::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    if slides.is_empty() {
        return Err(anyhow!("no slides (<draw:page>) found inside ODP archive"));
    }
    Ok((meta_title, author, slides))
}

fn finalize_deck_slide(
    slide_num: usize,
    title: String,
    subtitle: String,
    bullets: Vec<DeckBullet>,
    tables: Vec<DeckTable>,
    notes: String,
    media: Vec<String>,
) -> DeckSlide {
    let mut plain_parts: Vec<String> = Vec::new();
    if !title.trim().is_empty() {
        plain_parts.push(title.trim().to_string());
    }
    if !subtitle.trim().is_empty() {
        plain_parts.push(subtitle.trim().to_string());
    }
    for b in &bullets {
        plain_parts.push(b.text.clone());
    }
    for tbl in &tables {
        for row in &tbl.rows {
            plain_parts.push(row.join(" | "));
        }
    }
    let plain_text = plain_parts.join("\n");
    let word_count = plain_text.split_whitespace().count();
    DeckSlide {
        slide_num,
        title: title.trim().to_string(),
        subtitle: subtitle.trim().to_string(),
        bullets,
        tables,
        notes: notes.trim().to_string(),
        media,
        plain_text,
        word_count,
    }
}

/// Parses explicit slide references from a prompt (e.g., `slide 2`, `slides 1-3`, `s.2`, `slide_4`).
/// Returns sorted unique 1-based slide numbers capped at 6 slides.
pub fn resolve_deck_prompt_slides(prompt: &str, total_slides: usize) -> Vec<usize> {
    if total_slides == 0 {
        return Vec::new();
    }
    static RANGE_RE: OnceLock<Regex> = OnceLock::new();
    static SINGLE_RE: OnceLock<Regex> = OnceLock::new();
    let range_re = RANGE_RE
        .get_or_init(|| Regex::new(r"(?i)\bslides?\s*\[?\s*(\d{1,3})\s*(?:-|\.\.|to)\s*(\d{1,3})\s*\]?").unwrap());
    let single_re = SINGLE_RE
        .get_or_init(|| Regex::new(r"(?i)(?:\bslide(?:\s*\[|[\s_.]*)|\bs\.)(\d{1,3})").unwrap());

    let mut out: Vec<usize> = Vec::new();
    for cap in range_re.captures_iter(prompt) {
        if let (Ok(a), Ok(b)) = (cap[1].parse::<usize>(), cap[2].parse::<usize>()) {
            let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
            for s in lo.max(1)..=hi.min(total_slides) {
                if !out.contains(&s) && out.len() < 6 {
                    out.push(s);
                }
            }
        }
    }
    for cap in single_re.captures_iter(prompt) {
        if let Ok(s) = cap[1].parse::<usize>()
            && s >= 1
            && s <= total_slides
            && !out.contains(&s)
            && out.len() < 6
        {
            out.push(s);
        }
    }
    out.sort_unstable();
    out
}

/// Builds a strictly budgeted, slide-indexed LLM context for a read-only `.pptx` / `.odp` deck.
/// Includes a compact Slide Index + addressed slides (with bullets, tables, media, and speaker notes).
pub fn build_deck_context_for_llm(
    doc: &LoadedDeckDoc,
    prompt: &str,
    active_slide_idx: usize,
) -> String {
    let mut ctx = String::new();
    let total = doc.slides.len();
    ctx.push_str(&format!(
        "### Active Read-Only {} Slide Deck: `{}` (Title: \"{}\" • {} slides • {} body words • {} notes words)\n",
        doc.kind.label(),
        doc.rel_path,
        doc.title,
        total,
        doc.total_words,
        doc.total_notes_words
    ));
    if let Some(ref author) = doc.author {
        ctx.push_str(&format!("- Author: {author}\n"));
    }
    ctx.push_str("- Note: This slide deck is **read-only**; cite exact slide numbers (e.g., `Slide 2`) when critiquing, rewriting copy suggestions, or summarizing.\n");

    if total > 0 {
        ctx.push_str("\n#### Slide Index:\n");
        for s in doc.slides.iter().take(40) {
            let title = if s.title.is_empty() {
                "(untitled)".to_string()
            } else {
                truncate_chars(&s.title, 60)
            };
            let mut tags: Vec<String> = vec![format!("{}w", s.word_count)];
            if !s.tables.is_empty() {
                tags.push(format!("{} tbl", s.tables.len()));
            }
            if !s.notes.is_empty() {
                tags.push("notes".to_string());
            }
            if !s.media.is_empty() {
                tags.push(format!("{} media", s.media.len()));
            }
            ctx.push_str(&format!(
                "- Slide {}: {} ({})\n",
                s.slide_num,
                title,
                tags.join(", ")
            ));
        }
        if total > 40 {
            ctx.push_str(&format!(
                "- … ({} more slides; ask for any `slide N` explicitly)\n",
                total - 40
            ));
        }
    }

    let explicit_slides = resolve_deck_prompt_slides(prompt, total);
    let total_chars: usize = doc
        .slides
        .iter()
        .map(|s| s.plain_text.len() + s.notes.len())
        .sum();
    let compact_all = total <= 8 && total_chars <= 10_000;

    let selected_slides: Vec<usize> = if !explicit_slides.is_empty() {
        explicit_slides
    } else if compact_all {
        (1..=total).collect()
    } else {
        let mut chosen: Vec<usize> = Vec::new();
        let active_s = (active_slide_idx + 1).clamp(1, total.max(1));
        if total > 0 {
            chosen.push(active_s);
        }
        let kws = prompt_keywords(prompt);
        if !kws.is_empty() {
            let mut scored: Vec<(usize, usize)> = doc
                .slides
                .iter()
                .filter(|s| s.slide_num != active_s)
                .map(|s| {
                    let low_t = s.title.to_ascii_lowercase();
                    let low_b = s.plain_text.to_ascii_lowercase();
                    let low_n = s.notes.to_ascii_lowercase();
                    let score: usize = kws
                        .iter()
                        .map(|kw| {
                            low_t.matches(kw.as_str()).count() * 4
                                + low_b.matches(kw.as_str()).count().min(5) * 2
                                + low_n.matches(kw.as_str()).count().min(3)
                        })
                        .sum();
                    (score, s.slide_num)
                })
                .filter(|(score, _)| *score > 0)
                .collect();
            scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            for (_, snum) in scored.into_iter().take(4) {
                if !chosen.contains(&snum) {
                    chosen.push(snum);
                }
            }
        }
        chosen.sort_unstable();
        chosen
    };

    ctx.push_str("\n#### Addressed Slide Content:\n");
    let mut budget = 12_000usize;
    for snum in selected_slides {
        if let Some(slide) = doc.slides.get(snum.saturating_sub(1)) {
            if budget == 0 {
                break;
            }
            let rendered = slide.to_markdown(total, true);
            let chunk = if rendered.len() > budget {
                format!("{}… [truncated]", truncate_chars(&rendered, budget))
            } else {
                rendered
            };
            budget = budget.saturating_sub(chunk.len());
            ctx.push_str(&format!("\n{chunk}\n"));
        }
    }
    ctx
}

// ---------------------------------------------------------------------------
// Phase 26: Word / OpenDocument Engine — Pure-Rust ZIP + XML (.docx & .odt)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WordDocKind {
    Docx,
    Odt,
}

impl WordDocKind {
    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "docx" => Some(Self::Docx),
            "odt" => Some(Self::Odt),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Docx => "DOCX",
            Self::Odt => "ODT",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WordSection {
    pub index: usize,
    pub level: u8,
    pub title: String,
    pub slug: String,
    pub markdown: String,
    pub plain_text: String,
    pub word_count: usize,
}

impl WordSection {
    pub fn breadcrumb_label(&self) -> String {
        format!("§{} {}", self.index + 1, self.title)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WordComment {
    pub id: String,
    pub author: String,
    pub date: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadedWordDoc {
    pub rel_path: String,
    pub kind: WordDocKind,
    pub title: String,
    pub author: Option<String>,
    pub full_markdown: String,
    pub plain_text: String,
    pub sections: Vec<WordSection>,
    pub comments: Vec<WordComment>,
    pub tracked_insertions: usize,
    pub tracked_deletions: usize,
    pub total_words: usize,
    pub total_bytes: u64,
    pub parse_ms: f32,
}

impl LoadedWordDoc {
    pub fn comments_markdown(&self) -> String {
        if self.comments.is_empty() {
            return String::new();
        }
        let mut out = format!("---\n\n### Comments ({})\n\n", self.comments.len());
        for (i, c) in self.comments.iter().enumerate() {
            let who = if c.author.trim().is_empty() {
                "Reviewer"
            } else {
                c.author.trim()
            };
            let date_part = c
                .date
                .as_deref()
                .map(str::trim)
                .filter(|d| !d.is_empty())
                .map(|d| format!(" *({})*", d.get(..10).unwrap_or(d)))
                .unwrap_or_default();
            out.push_str(&format!(
                "- **#{}. {}**{}: {}\n",
                i + 1,
                who,
                date_part,
                c.text.trim().replace('\n', " ")
            ));
        }
        out
    }

    pub fn view_markdown(&self, section_idx: Option<usize>, show_comments: bool) -> String {
        let mut out = match section_idx.and_then(|i| self.sections.get(i)) {
            Some(sec) => sec.markdown.clone(),
            None => self.full_markdown.clone(),
        };
        if show_comments && section_idx.is_none() && !self.comments.is_empty() {
            if !out.trim().is_empty() {
                out.push_str("\n\n");
            }
            out.push_str(&self.comments_markdown());
        }
        out
    }

    pub fn find_section_by_query(&self, query: &str) -> Option<usize> {
        let q = query
            .trim()
            .trim_start_matches('#')
            .trim_start_matches('§')
            .to_ascii_lowercase();
        if q.is_empty() {
            return None;
        }
        if let Ok(num) = q.parse::<usize>()
            && num >= 1
            && num <= self.sections.len()
        {
            return Some(num - 1);
        }
        if let Some(i) = self
            .sections
            .iter()
            .position(|s| s.slug == q || s.title.to_ascii_lowercase() == q)
        {
            return Some(i);
        }
        self.sections
            .iter()
            .position(|s| s.title.to_ascii_lowercase().contains(&q) || s.slug.contains(&q))
    }
}

/// Loads a `.docx` (OOXML Word) or `.odt` (OpenDocument Text) document purely in Rust
/// using `zip` + `quick-xml`, extracting headings, inline styles, lists, hyperlinks, tables,
/// comments/annotations, and cleanly resolving tracked changes (`<w:ins>` kept, `<w:del>` skipped).
pub fn load_word_doc_file(path: &Path, rel_path: &str) -> Result<LoadedWordDoc> {
    let started = Instant::now();
    let kind = WordDocKind::from_path(path)
        .ok_or_else(|| anyhow!("Unsupported word document format: {}", path.display()))?;
    let meta = std::fs::metadata(path)
        .with_context(|| format!("Unable to stat document {}", path.display()))?;
    let total_bytes = meta.len();
    if total_bytes > MAX_PDF_FILE_BYTES {
        return Err(anyhow!(
            "Document exceeds {} MB read-only limit ({:.1} MB)",
            MAX_PDF_FILE_BYTES / (1024 * 1024),
            total_bytes as f64 / (1024.0 * 1024.0)
        ));
    }
    let file = File::open(path)
        .with_context(|| format!("Unable to open document {}", path.display()))?;
    let mut archive = ZipArchive::new(file)
        .with_context(|| format!("Invalid {} ZIP archive: {}", kind.label(), path.display()))?;

    let parsed = match kind {
        WordDocKind::Docx => parse_docx_archive(&mut archive)?,
        WordDocKind::Odt => parse_odt_archive(&mut archive)?,
    };

    let full_markdown = parsed.markdown.trim().to_string();
    let sections = split_word_markdown_sections(&full_markdown);
    let plain_text = strip_md_light(&full_markdown);
    let total_words = plain_text.split_whitespace().count();
    let title = parsed
        .title
        .filter(|t| !t.trim().is_empty())
        .or_else(|| sections.first().map(|s| s.title.clone()))
        .unwrap_or_else(|| {
            path.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(rel_path)
                .to_string()
        });

    Ok(LoadedWordDoc {
        rel_path: rel_path.to_string(),
        kind,
        title,
        author: parsed.author.filter(|a| !a.trim().is_empty()),
        full_markdown,
        plain_text,
        sections,
        comments: parsed.comments,
        tracked_insertions: parsed.tracked_insertions,
        tracked_deletions: parsed.tracked_deletions,
        total_words,
        total_bytes,
        parse_ms: started.elapsed().as_secs_f32() * 1000.0,
    })
}

struct ParsedWordArchive {
    title: Option<String>,
    author: Option<String>,
    markdown: String,
    comments: Vec<WordComment>,
    tracked_insertions: usize,
    tracked_deletions: usize,
}

fn split_word_markdown_sections(full_md: &str) -> Vec<WordSection> {
    let mut markers: Vec<(u8, String, usize)> = Vec::new();
    let mut in_fence = false;
    let mut offset = 0usize;
    for line in full_md.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
        } else if !in_fence && trimmed.starts_with('#') {
            let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
            if (1..=6).contains(&hashes) {
                let rest = trimmed[hashes..].trim();
                if !rest.is_empty() && trimmed.as_bytes().get(hashes) == Some(&b' ') {
                    let clean_title = strip_md_light(rest).trim().to_string();
                    markers.push((hashes as u8, clean_title, offset));
                }
            }
        }
        offset += line.len();
    }

    let mut sections = Vec::with_capacity(markers.len());
    for (idx, (level, title, start)) in markers.iter().enumerate() {
        let end = markers
            .get(idx + 1)
            .map(|(_, _, next_start)| *next_start)
            .unwrap_or(full_md.len());
        let sec_md = full_md[*start..end.max(*start)].trim().to_string();
        let plain = strip_md_light(&sec_md);
        let wc = plain.split_whitespace().count();
        sections.push(WordSection {
            index: idx,
            level: *level,
            slug: slugify(title),
            title: title.clone(),
            markdown: sec_md,
            plain_text: plain,
            word_count: wc,
        });
    }
    sections
}

fn format_inline_styled(
    raw: &str,
    bold: bool,
    italic: bool,
    strike: bool,
    mono: bool,
) -> String {
    if raw.is_empty() {
        return String::new();
    }
    let lead_len = raw.len() - raw.trim_start().len();
    let trail_len = raw.len() - raw.trim_end().len();
    let lead = &raw[..lead_len];
    let core = raw.trim();
    let trail = if trail_len > 0 && lead_len + core.len() <= raw.len() {
        &raw[raw.len() - trail_len..]
    } else {
        ""
    };
    if core.is_empty() {
        return raw.to_string();
    }
    let mut styled = core.to_string();
    if mono && !styled.contains('`') {
        styled = format!("`{styled}`");
    } else {
        if bold && italic {
            styled = format!("***{styled}***");
        } else if bold {
            styled = format!("**{styled}**");
        } else if italic {
            styled = format!("*{styled}*");
        }
        if strike {
            styled = format!("~~{styled}~~");
        }
    }
    format!("{lead}{styled}{trail}")
}

fn format_gfm_table(rows: &[Vec<String>]) -> String {
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
    if cols == 0 || rows.is_empty() {
        return String::new();
    }
    let esc = |s: &str| collapse_inline_ws(s).replace('|', "\\|");
    let mut out = String::new();
    out.push('|');
    for c in 0..cols {
        let cell = rows[0].get(c).map(|s| esc(s)).unwrap_or_default();
        out.push_str(&format!(" {cell} |"));
    }
    out.push('\n');
    out.push('|');
    for _ in 0..cols {
        out.push_str(" --- |");
    }
    out.push('\n');
    for row in rows.iter().skip(1) {
        out.push('|');
        for c in 0..cols {
            let cell = row.get(c).map(|s| esc(s)).unwrap_or_default();
            out.push_str(&format!(" {cell} |"));
        }
        out.push('\n');
    }
    out
}

fn parse_docx_numbering(xml: &str) -> HashMap<(String, usize), bool> {
    // Maps (numId, ilvl) -> is_ordered (true for decimal/roman/letter, false for bullet)
    let mut abstract_levels: HashMap<(String, usize), bool> = HashMap::new();
    let mut num_to_abstract: HashMap<String, String> = HashMap::new();

    let mut reader = XmlReader::from_str(xml);
    let mut buf = Vec::new();
    let mut cur_abstract: Option<String> = None;
    let mut cur_ilvl: Option<usize> = None;
    let mut cur_num: Option<String> = None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(XmlEvent::Start(ref e)) | Ok(XmlEvent::Empty(ref e)) => {
                let is_empty = matches!(
                    reader.buffer_position(),
                    _ if false
                );
                let _ = is_empty;
                let lname = xml_local_name(e.name().as_ref()).to_string();
                match lname.as_str() {
                    "abstractNum" => {
                        cur_abstract = xml_attr_by_local(e, "abstractNumId");
                    }
                    "lvl" => {
                        cur_ilvl = xml_attr_by_local(e, "ilvl").and_then(|v| v.parse().ok());
                    }
                    "numFmt" => {
                        if let (Some(abs_id), Some(lvl)) = (&cur_abstract, cur_ilvl)
                            && let Some(val) = xml_attr_by_local(e, "val")
                        {
                            let ordered = !val.eq_ignore_ascii_case("bullet")
                                && !val.eq_ignore_ascii_case("none");
                            abstract_levels.insert((abs_id.clone(), lvl), ordered);
                        }
                    }
                    "num" => {
                        cur_num = xml_attr_by_local(e, "numId");
                    }
                    "abstractNumId" => {
                        if let (Some(num_id), Some(val)) =
                            (&cur_num, xml_attr_by_local(e, "val"))
                        {
                            num_to_abstract.insert(num_id.clone(), val);
                        }
                    }
                    _ => {}
                }
            }
            Ok(XmlEvent::End(ref e)) => {
                let qn = e.name();
                let lname = xml_local_name(qn.as_ref());
                match lname {
                    "abstractNum" => cur_abstract = None,
                    "lvl" => cur_ilvl = None,
                    "num" => cur_num = None,
                    _ => {}
                }
            }
            Ok(XmlEvent::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    let mut out = HashMap::new();
    for (num_id, abs_id) in num_to_abstract {
        for ((a, lvl), ordered) in &abstract_levels {
            if a == &abs_id {
                out.insert((num_id.clone(), *lvl), *ordered);
            }
        }
    }
    out
}

fn parse_docx_comments(xml: &str) -> Vec<WordComment> {
    let mut reader = XmlReader::from_str(xml);
    let mut buf = Vec::new();
    let mut out = Vec::new();
    let mut cur: Option<WordComment> = None;
    let mut in_text = false;
    let mut para_buf = String::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(XmlEvent::Start(ref e)) => {
                let qn = e.name();
                let lname = xml_local_name(qn.as_ref());
                match lname {
                    "comment" => {
                        cur = Some(WordComment {
                            id: xml_attr_by_local(e, "id").unwrap_or_default(),
                            author: xml_attr_by_local(e, "author").unwrap_or_default(),
                            date: xml_attr_by_local(e, "date"),
                            text: String::new(),
                        });
                        para_buf.clear();
                    }
                    "t" if cur.is_some() => in_text = true,
                    _ => {}
                }
            }
            Ok(XmlEvent::Text(ref t)) if in_text => {
                para_buf.push_str(&decode_html_entities(t.as_ref()));
            }
            Ok(XmlEvent::GeneralRef(ref r)) if in_text => {
                para_buf.push_str(&decode_html_entities(&format!("&{};", r.as_ref())));
            }
            Ok(XmlEvent::End(ref e)) => {
                let qn = e.name();
                let lname = xml_local_name(qn.as_ref());
                match lname {
                    "t" => in_text = false,
                    "p" => {
                        if let Some(ref mut c) = cur {
                            let line = para_buf.trim();
                            if !line.is_empty() {
                                if !c.text.is_empty() {
                                    c.text.push('\n');
                                }
                                c.text.push_str(line);
                            }
                            para_buf.clear();
                        }
                    }
                    "comment" => {
                        if let Some(c) = cur.take()
                            && !c.text.trim().is_empty()
                        {
                            out.push(c);
                        }
                    }
                    _ => {}
                }
            }
            Ok(XmlEvent::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    out
}

fn heading_level_from_docx_style(style: &str) -> Option<u8> {
    let low = style.trim().to_ascii_lowercase();
    if low == "title" {
        return Some(1);
    }
    if low == "subtitle" {
        return Some(2);
    }
    for prefix in ["heading", "heading ", "titre", "überschrift"] {
        if let Some(rest) = low.strip_prefix(prefix)
            && let Ok(n) = rest.trim().parse::<u8>()
            && (1..=6).contains(&n)
        {
            return Some(n);
        }
    }
    None
}

fn is_mono_font_name(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    low.contains("mono")
        || low.contains("courier")
        || low.contains("consolas")
        || low.contains("menlo")
        || low.contains("fira code")
        || low.contains("jetbrains")
        || low.contains("source code")
}

fn parse_docx_archive(archive: &mut ZipArchive<File>) -> Result<ParsedWordArchive> {
    let (title, author) = read_zip_entry_string(archive, "docProps/core.xml")
        .map(|xml| parse_dublin_core_meta(&xml))
        .unwrap_or((None, None));

    let hyperlinks: HashMap<String, String> =
        read_zip_entry_string(archive, "word/_rels/document.xml.rels")
            .map(|xml| {
                parse_ooxml_rels(&xml)
                    .into_iter()
                    .filter(|r| r.rel_type.ends_with("/hyperlink"))
                    .map(|r| (r.id, r.target))
                    .collect()
            })
            .unwrap_or_default();

    let numbering = read_zip_entry_string(archive, "word/numbering.xml")
        .map(|xml| parse_docx_numbering(&xml))
        .unwrap_or_default();

    let comments = read_zip_entry_string(archive, "word/comments.xml")
        .map(|xml| parse_docx_comments(&xml))
        .unwrap_or_default();

    let doc_xml = read_zip_entry_string(archive, "word/document.xml")
        .ok_or_else(|| anyhow!("DOCX archive is missing word/document.xml"))?;

    let mut reader = XmlReader::from_str(&doc_xml);
    let mut buf = Vec::new();

    let mut md = String::new();
    let mut tracked_insertions = 0usize;
    let mut tracked_deletions = 0usize;
    let mut del_depth = 0usize;

    // Table state (supports top-level tables cleanly)
    let mut tbl_depth = 0usize;
    let mut tbl_rows: Vec<Vec<String>> = Vec::new();
    let mut cur_row: Vec<String> = Vec::new();
    let mut cur_cell = String::new();

    // Paragraph state
    let mut in_p = false;
    let mut in_ppr = false;
    let mut in_numpr = false;
    let mut p_heading: Option<u8> = None;
    let mut p_num_id: Option<String> = None;
    let mut p_ilvl: usize = 0;
    let mut p_is_quote = false;
    let mut p_buf = String::new();
    let mut prev_was_list = false;

    // Hyperlink state
    let mut link_url: Option<String> = None;
    let mut link_buf = String::new();

    // Run state
    let mut in_r = false;
    let mut in_rpr = false;
    let mut r_bold = false;
    let mut r_italic = false;
    let mut r_strike = false;
    let mut r_mono = false;
    let mut in_t = false;
    let mut r_buf = String::new();

    let flush_run = |r_buf: &mut String,
                     bold: bool,
                     italic: bool,
                     strike: bool,
                     mono: bool,
                     link_url: &Option<String>,
                     link_buf: &mut String,
                     p_buf: &mut String| {
        if r_buf.is_empty() {
            return;
        }
        let formatted = format_inline_styled(r_buf, bold, italic, strike, mono);
        if link_url.is_some() {
            link_buf.push_str(&formatted);
        } else {
            p_buf.push_str(&formatted);
        }
        r_buf.clear();
    };

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(XmlEvent::Start(ref e)) => {
                let lname = xml_local_name(e.name().as_ref()).to_string();
                match lname.as_str() {
                    "del" => {
                        del_depth += 1;
                        tracked_deletions += 1;
                    }
                    "ins" => {
                        if del_depth == 0 {
                            tracked_insertions += 1;
                        }
                    }
                    _ if del_depth > 0 => {}
                    "tbl" => {
                        tbl_depth += 1;
                        if tbl_depth == 1 {
                            tbl_rows.clear();
                        }
                    }
                    "tr" if tbl_depth == 1 => {
                        cur_row.clear();
                    }
                    "tc" if tbl_depth == 1 => {
                        cur_cell.clear();
                    }
                    "p" => {
                        in_p = true;
                        p_heading = None;
                        p_num_id = None;
                        p_ilvl = 0;
                        p_is_quote = false;
                        p_buf.clear();
                    }
                    "pPr" if in_p => in_ppr = true,
                    "numPr" if in_ppr => in_numpr = true,
                    "hyperlink" if in_p => {
                        let url = xml_attr_by_local(e, "id")
                            .and_then(|rid| hyperlinks.get(&rid).cloned());
                        link_url = url;
                        link_buf.clear();
                    }
                    "r" if in_p => {
                        in_r = true;
                        r_bold = false;
                        r_italic = false;
                        r_strike = false;
                        r_mono = false;
                        r_buf.clear();
                    }
                    "rPr" if in_r => in_rpr = true,
                    "t" if in_r => in_t = true,
                    "b" if in_rpr => {
                        let off = xml_attr_by_local(e, "val")
                            .is_some_and(|v| v == "0" || v.eq_ignore_ascii_case("false"));
                        if !off {
                            r_bold = true;
                        }
                    }
                    "i" if in_rpr => {
                        let off = xml_attr_by_local(e, "val")
                            .is_some_and(|v| v == "0" || v.eq_ignore_ascii_case("false"));
                        if !off {
                            r_italic = true;
                        }
                    }
                    "strike" | "dstrike" if in_rpr => {
                        let off = xml_attr_by_local(e, "val")
                            .is_some_and(|v| v == "0" || v.eq_ignore_ascii_case("false"));
                        if !off {
                            r_strike = true;
                        }
                    }
                    _ => {}
                }
            }
            Ok(XmlEvent::Empty(ref e)) => {
                if del_depth > 0 {
                    buf.clear();
                    continue;
                }
                let lname = xml_local_name(e.name().as_ref()).to_string();
                match lname.as_str() {
                    "pStyle" if in_ppr => {
                        if let Some(val) = xml_attr_by_local(e, "val") {
                            if let Some(lvl) = heading_level_from_docx_style(&val) {
                                p_heading = Some(lvl);
                            } else if val.to_ascii_lowercase().contains("quote") {
                                p_is_quote = true;
                            }
                        }
                    }
                    "outlineLvl" if in_ppr && p_heading.is_none() => {
                        if let Some(v) = xml_attr_by_local(e, "val").and_then(|s| s.parse::<u8>().ok())
                            && v <= 5
                        {
                            p_heading = Some(v + 1);
                        }
                    }
                    "ilvl" if in_numpr => {
                        if let Some(v) = xml_attr_by_local(e, "val").and_then(|s| s.parse::<usize>().ok()) {
                            p_ilvl = v.min(5);
                        }
                    }
                    "numId" if in_numpr => {
                        if let Some(v) = xml_attr_by_local(e, "val")
                            && v != "0"
                        {
                            p_num_id = Some(v);
                        }
                    }
                    "b" if in_rpr => {
                        let off = xml_attr_by_local(e, "val")
                            .is_some_and(|v| v == "0" || v.eq_ignore_ascii_case("false"));
                        if !off {
                            r_bold = true;
                        }
                    }
                    "i" if in_rpr => {
                        let off = xml_attr_by_local(e, "val")
                            .is_some_and(|v| v == "0" || v.eq_ignore_ascii_case("false"));
                        if !off {
                            r_italic = true;
                        }
                    }
                    "strike" | "dstrike" if in_rpr => {
                        let off = xml_attr_by_local(e, "val")
                            .is_some_and(|v| v == "0" || v.eq_ignore_ascii_case("false"));
                        if !off {
                            r_strike = true;
                        }
                    }
                    "rFonts" if in_rpr => {
                        if xml_attr_by_local(e, "ascii")
                            .or_else(|| xml_attr_by_local(e, "hAnsi"))
                            .is_some_and(|f| is_mono_font_name(&f))
                        {
                            r_mono = true;
                        }
                    }
                    "tab" if in_r => r_buf.push(' '),
                    "br" if in_r => {
                        if xml_attr_by_local(e, "type").as_deref() == Some("page") {
                            flush_run(
                                &mut r_buf,
                                r_bold,
                                r_italic,
                                r_strike,
                                r_mono,
                                &link_url,
                                &mut link_buf,
                                &mut p_buf,
                            );
                            p_buf.push('\n');
                        } else {
                            r_buf.push('\n');
                        }
                    }
                    _ => {}
                }
            }
            Ok(XmlEvent::Text(ref t)) if in_t && del_depth == 0 => {
                r_buf.push_str(&decode_html_entities(t.as_ref()));
            }
            Ok(XmlEvent::GeneralRef(ref r)) if in_t && del_depth == 0 => {
                r_buf.push_str(&decode_html_entities(&format!("&{};", r.as_ref())));
            }
            Ok(XmlEvent::End(ref e)) => {
                let lname = xml_local_name(e.name().as_ref()).to_string();
                match lname.as_str() {
                    "del" => {
                        del_depth = del_depth.saturating_sub(1);
                    }
                    _ if del_depth > 0 => {}
                    "t" => in_t = false,
                    "rPr" => in_rpr = false,
                    "r" if in_r => {
                        flush_run(
                            &mut r_buf,
                            r_bold,
                            r_italic,
                            r_strike,
                            r_mono,
                            &link_url,
                            &mut link_buf,
                            &mut p_buf,
                        );
                        in_r = false;
                    }
                    "hyperlink" => {
                        if let Some(url) = link_url.take() {
                            let label = link_buf.trim();
                            if !label.is_empty() {
                                p_buf.push_str(&format!("[{label}]({url})"));
                            }
                        } else if !link_buf.is_empty() {
                            p_buf.push_str(&link_buf);
                        }
                        link_buf.clear();
                    }
                    "numPr" => in_numpr = false,
                    "pPr" => in_ppr = false,
                    "p" if in_p => {
                        in_p = false;
                        let line = p_buf.trim();
                        if tbl_depth >= 1 {
                            if !line.is_empty() {
                                if !cur_cell.is_empty() {
                                    cur_cell.push(' ');
                                }
                                cur_cell.push_str(line);
                            }
                        } else if !line.is_empty() {
                            if let Some(lvl) = p_heading {
                                if !md.is_empty() {
                                    md.push_str("\n\n");
                                }
                                let hashes = "#".repeat(lvl as usize);
                                let clean_h = line.replace('\n', " ");
                                md.push_str(&format!("{hashes} {clean_h}"));
                                prev_was_list = false;
                            } else if let Some(ref nid) = p_num_id {
                                let ordered = numbering
                                    .get(&(nid.clone(), p_ilvl))
                                    .copied()
                                    .unwrap_or(false);
                                let indent = "  ".repeat(p_ilvl);
                                let marker = if ordered { "1. " } else { "- " };
                                if !md.is_empty() {
                                    if prev_was_list {
                                        md.push('\n');
                                    } else {
                                        md.push_str("\n\n");
                                    }
                                }
                                md.push_str(&format!("{indent}{marker}{}", line.replace('\n', " ")));
                                prev_was_list = true;
                            } else if p_is_quote {
                                if !md.is_empty() {
                                    md.push_str("\n\n");
                                }
                                md.push_str("> ");
                                md.push_str(&line.replace('\n', "\n> "));
                                prev_was_list = false;
                            } else {
                                if !md.is_empty() {
                                    md.push_str("\n\n");
                                }
                                md.push_str(line);
                                prev_was_list = false;
                            }
                        }
                        p_buf.clear();
                    }
                    "tc" if tbl_depth == 1 => {
                        cur_row.push(cur_cell.trim().to_string());
                        cur_cell.clear();
                    }
                    "tr" if tbl_depth == 1 => {
                        if !cur_row.is_empty() {
                            tbl_rows.push(std::mem::take(&mut cur_row));
                        }
                    }
                    "tbl" => {
                        if tbl_depth == 1 && !tbl_rows.is_empty() {
                            let tbl_md = format_gfm_table(&tbl_rows);
                            if !tbl_md.is_empty() {
                                if !md.is_empty() {
                                    md.push_str("\n\n");
                                }
                                md.push_str(tbl_md.trim_end());
                                prev_was_list = false;
                            }
                            tbl_rows.clear();
                        }
                        tbl_depth = tbl_depth.saturating_sub(1);
                    }
                    _ => {}
                }
            }
            Ok(XmlEvent::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    Ok(ParsedWordArchive {
        title,
        author,
        markdown: md,
        comments,
        tracked_insertions,
        tracked_deletions,
    })
}

#[derive(Default, Clone, Copy)]
struct OdtTextStyle {
    bold: bool,
    italic: bool,
    strike: bool,
    mono: bool,
}

fn parse_odt_archive(archive: &mut ZipArchive<File>) -> Result<ParsedWordArchive> {
    let (title, author) = read_zip_entry_string(archive, "meta.xml")
        .map(|xml| parse_dublin_core_meta(&xml))
        .unwrap_or((None, None));

    let content_xml = read_zip_entry_string(archive, "content.xml")
        .ok_or_else(|| anyhow!("ODT archive is missing content.xml"))?;

    // Pass 1: collect automatic text styles (bold/italic/strike/mono)
    let mut styles: HashMap<String, OdtTextStyle> = HashMap::new();
    {
        let mut r = XmlReader::from_str(&content_xml);
        let mut b = Vec::new();
        let mut cur_style: Option<String> = None;
        loop {
            match r.read_event_into(&mut b) {
                Ok(XmlEvent::Start(ref e)) | Ok(XmlEvent::Empty(ref e)) => {
                    let qn = e.name();
                    let lname = xml_local_name(qn.as_ref());
                    if lname == "style" {
                        cur_style = xml_attr_by_local(e, "name");
                    } else if lname == "text-properties"
                        && let Some(ref sname) = cur_style
                    {
                        let entry = styles.entry(sname.clone()).or_default();
                        if xml_attr_by_local(e, "font-weight")
                            .is_some_and(|v| v.eq_ignore_ascii_case("bold") || v == "700")
                        {
                            entry.bold = true;
                        }
                        if xml_attr_by_local(e, "font-style")
                            .is_some_and(|v| v.eq_ignore_ascii_case("italic") || v.eq_ignore_ascii_case("oblique"))
                        {
                            entry.italic = true;
                        }
                        if xml_attr_by_local(e, "text-line-through-style")
                            .is_some_and(|v| !v.eq_ignore_ascii_case("none"))
                        {
                            entry.strike = true;
                        }
                        if xml_attr_by_local(e, "font-name")
                            .or_else(|| xml_attr_by_local(e, "font-family"))
                            .is_some_and(|f| is_mono_font_name(&f))
                        {
                            entry.mono = true;
                        }
                    }
                }
                Ok(XmlEvent::End(ref e)) => {
                    if xml_local_name(e.name().as_ref()) == "style" {
                        cur_style = None;
                    }
                }
                Ok(XmlEvent::Eof) | Err(_) => break,
                _ => {}
            }
            b.clear();
        }
    }

    // Pass 2: walk `<office:text>` body
    let mut reader = XmlReader::from_str(&content_xml);
    let mut buf = Vec::new();
    let mut md = String::new();
    let mut comments: Vec<WordComment> = Vec::new();
    let mut tracked_insertions = 0usize;
    let mut tracked_deletions = 0usize;

    let mut in_body_text = false;
    let mut tracked_header_depth = 0usize;
    let mut in_annotation = false;
    let mut ann_author = String::new();
    let mut ann_date = String::new();
    let mut ann_text = String::new();
    let mut ann_field: Option<&'static str> = None;

    let mut tbl_depth = 0usize;
    let mut tbl_rows: Vec<Vec<String>> = Vec::new();
    let mut cur_row: Vec<String> = Vec::new();
    let mut cur_cell = String::new();

    let mut list_depth = 0usize;
    let mut prev_was_list = false;

    let mut in_para = false;
    let mut para_heading: Option<u8> = None;
    let mut para_buf = String::new();
    let mut span_stack: Vec<OdtTextStyle> = Vec::new();
    let mut link_href: Option<String> = None;
    let mut link_buf = String::new();

    let push_styled_text = |text: &str,
                            span_stack: &[OdtTextStyle],
                            link_href: &Option<String>,
                            link_buf: &mut String,
                            para_buf: &mut String| {
        if text.is_empty() {
            return;
        }
        let mut st = OdtTextStyle::default();
        for s in span_stack {
            st.bold |= s.bold;
            st.italic |= s.italic;
            st.strike |= s.strike;
            st.mono |= s.mono;
        }
        let formatted = format_inline_styled(text, st.bold, st.italic, st.strike, st.mono);
        if link_href.is_some() {
            link_buf.push_str(&formatted);
        } else {
            para_buf.push_str(&formatted);
        }
    };

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(XmlEvent::Start(ref e)) => {
                let lname = xml_local_name(e.name().as_ref()).to_string();
                if lname == "text" && !in_body_text {
                    // `<office:text>`
                    if e.name().as_ref().starts_with("office:") || !in_body_text {
                        in_body_text = true;
                    }
                    buf.clear();
                    continue;
                }
                if !in_body_text {
                    buf.clear();
                    continue;
                }
                if tracked_header_depth > 0 {
                    if lname == "deletion" {
                        tracked_deletions += 1;
                    } else if lname == "insertion" {
                        tracked_insertions += 1;
                    }
                    tracked_header_depth += 1;
                    buf.clear();
                    continue;
                }
                if in_annotation {
                    match lname.as_str() {
                        "creator" => ann_field = Some("creator"),
                        "date" => ann_field = Some("date"),
                        "p" => ann_field = Some("p"),
                        _ => {}
                    }
                    buf.clear();
                    continue;
                }
                match lname.as_str() {
                    "tracked-changes" => {
                        tracked_header_depth = 1;
                    }
                    "annotation" => {
                        in_annotation = true;
                        ann_author.clear();
                        ann_date.clear();
                        ann_text.clear();
                        ann_field = None;
                    }
                    "table" => {
                        tbl_depth += 1;
                        if tbl_depth == 1 {
                            tbl_rows.clear();
                        }
                    }
                    "table-row" if tbl_depth == 1 => cur_row.clear(),
                    "table-cell" if tbl_depth == 1 => cur_cell.clear(),
                    "list" => list_depth += 1,
                    "h" => {
                        in_para = true;
                        para_heading = xml_attr_by_local(e, "outline-level")
                            .and_then(|v| v.parse::<u8>().ok())
                            .map(|n| n.clamp(1, 6))
                            .or(Some(1));
                        para_buf.clear();
                        span_stack.clear();
                    }
                    "p" => {
                        in_para = true;
                        para_heading = None;
                        para_buf.clear();
                        span_stack.clear();
                    }
                    "span" if in_para => {
                        let st = xml_attr_by_local(e, "style-name")
                            .and_then(|n| styles.get(&n).copied())
                            .unwrap_or_default();
                        span_stack.push(st);
                    }
                    "a" if in_para => {
                        link_href = xml_attr_by_local(e, "href");
                        link_buf.clear();
                    }
                    _ => {}
                }
            }
            Ok(XmlEvent::Empty(ref e)) => {
                if !in_body_text || tracked_header_depth > 0 || in_annotation {
                    buf.clear();
                    continue;
                }
                let qn = e.name();
                let lname = xml_local_name(qn.as_ref());
                if in_para {
                    match lname {
                        "s" => {
                            let count = xml_attr_by_local(e, "c")
                                .and_then(|v| v.parse::<usize>().ok())
                                .unwrap_or(1)
                                .min(32);
                            let spaces = " ".repeat(count);
                            push_styled_text(
                                &spaces,
                                &span_stack,
                                &link_href,
                                &mut link_buf,
                                &mut para_buf,
                            );
                        }
                        "tab" => push_styled_text(
                            " ",
                            &span_stack,
                            &link_href,
                            &mut link_buf,
                            &mut para_buf,
                        ),
                        "line-break" => push_styled_text(
                            "\n",
                            &span_stack,
                            &link_href,
                            &mut link_buf,
                            &mut para_buf,
                        ),
                        _ => {}
                    }
                }
            }
            Ok(XmlEvent::Text(ref t)) => {
                if !in_body_text || tracked_header_depth > 0 {
                    buf.clear();
                    continue;
                }
                let s = decode_html_entities(t.as_ref());
                if in_annotation {
                    match ann_field {
                        Some("creator") => ann_author.push_str(&s),
                        Some("date") => ann_date.push_str(&s),
                        Some("p") => ann_text.push_str(&s),
                        _ => {}
                    }
                } else if in_para {
                    push_styled_text(&s, &span_stack, &link_href, &mut link_buf, &mut para_buf);
                }
            }
            Ok(XmlEvent::GeneralRef(ref r)) => {
                if !in_body_text || tracked_header_depth > 0 {
                    buf.clear();
                    continue;
                }
                let s = decode_html_entities(&format!("&{};", r.as_ref()));
                if in_annotation {
                    match ann_field {
                        Some("creator") => ann_author.push_str(&s),
                        Some("date") => ann_date.push_str(&s),
                        Some("p") => ann_text.push_str(&s),
                        _ => {}
                    }
                } else if in_para {
                    push_styled_text(&s, &span_stack, &link_href, &mut link_buf, &mut para_buf);
                }
            }
            Ok(XmlEvent::End(ref e)) => {
                let lname = xml_local_name(e.name().as_ref()).to_string();
                if tracked_header_depth > 0 {
                    tracked_header_depth = tracked_header_depth.saturating_sub(1);
                    buf.clear();
                    continue;
                }
                if in_annotation {
                    match lname.as_str() {
                        "creator" | "date" => ann_field = None,
                        "p" => {
                            if !ann_text.ends_with('\n') && !ann_text.is_empty() {
                                ann_text.push('\n');
                            }
                            ann_field = None;
                        }
                        "annotation" => {
                            in_annotation = false;
                            let body = ann_text.trim().to_string();
                            if !body.is_empty() {
                                comments.push(WordComment {
                                    id: (comments.len() + 1).to_string(),
                                    author: ann_author.trim().to_string(),
                                    date: if ann_date.trim().is_empty() {
                                        None
                                    } else {
                                        Some(ann_date.trim().to_string())
                                    },
                                    text: body,
                                });
                            }
                        }
                        _ => {}
                    }
                    buf.clear();
                    continue;
                }
                if !in_body_text {
                    buf.clear();
                    continue;
                }
                match lname.as_str() {
                    "span" if in_para => {
                        span_stack.pop();
                    }
                    "a" if in_para => {
                        if let Some(href) = link_href.take() {
                            let label = link_buf.trim();
                            if !label.is_empty() {
                                para_buf.push_str(&format!("[{label}]({href})"));
                            }
                        } else if !link_buf.is_empty() {
                            para_buf.push_str(&link_buf);
                        }
                        link_buf.clear();
                    }
                    "h" | "p" if in_para => {
                        in_para = false;
                        let line = para_buf.trim();
                        if tbl_depth >= 1 {
                            if !line.is_empty() {
                                if !cur_cell.is_empty() {
                                    cur_cell.push(' ');
                                }
                                cur_cell.push_str(line);
                            }
                        } else if !line.is_empty() {
                            if let Some(lvl) = para_heading {
                                if !md.is_empty() {
                                    md.push_str("\n\n");
                                }
                                md.push_str(&format!(
                                    "{} {}",
                                    "#".repeat(lvl as usize),
                                    line.replace('\n', " ")
                                ));
                                prev_was_list = false;
                            } else if list_depth > 0 {
                                let indent = "  ".repeat(list_depth.saturating_sub(1).min(5));
                                if !md.is_empty() {
                                    if prev_was_list {
                                        md.push('\n');
                                    } else {
                                        md.push_str("\n\n");
                                    }
                                }
                                md.push_str(&format!("{indent}- {}", line.replace('\n', " ")));
                                prev_was_list = true;
                            } else {
                                if !md.is_empty() {
                                    md.push_str("\n\n");
                                }
                                md.push_str(line);
                                prev_was_list = false;
                            }
                        }
                        para_buf.clear();
                        span_stack.clear();
                    }
                    "list" => list_depth = list_depth.saturating_sub(1),
                    "table-cell" if tbl_depth == 1 => {
                        cur_row.push(cur_cell.trim().to_string());
                        cur_cell.clear();
                    }
                    "table-row" if tbl_depth == 1 => {
                        if !cur_row.is_empty() {
                            tbl_rows.push(std::mem::take(&mut cur_row));
                        }
                    }
                    "table" => {
                        if tbl_depth == 1 && !tbl_rows.is_empty() {
                            let tbl_md = format_gfm_table(&tbl_rows);
                            if !tbl_md.is_empty() {
                                if !md.is_empty() {
                                    md.push_str("\n\n");
                                }
                                md.push_str(tbl_md.trim_end());
                                prev_was_list = false;
                            }
                            tbl_rows.clear();
                        }
                        tbl_depth = tbl_depth.saturating_sub(1);
                    }
                    _ => {}
                }
            }
            Ok(XmlEvent::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    Ok(ParsedWordArchive {
        title,
        author,
        markdown: md,
        comments,
        tracked_insertions,
        tracked_deletions,
    })
}

/// Builds a strictly budgeted, section-indexed LLM context for a read-only `.docx` / `.odt` document.
pub fn build_word_doc_context_for_llm(
    doc: &LoadedWordDoc,
    prompt: &str,
    focused_section: Option<usize>,
) -> String {
    let mut out = format!(
        "Active read-only {} document: `{}`\nTitle: {}\n",
        doc.kind.label(),
        doc.rel_path,
        doc.title
    );
    if let Some(ref author) = doc.author {
        out.push_str(&format!("Author: {author}\n"));
    }
    out.push_str(&format!(
        "Stats: {} sections • {} words • {} comments\n",
        doc.sections.len(),
        doc.total_words,
        doc.comments.len()
    ));
    if doc.tracked_insertions > 0 || doc.tracked_deletions > 0 {
        out.push_str(&format!(
            "Tracked changes resolved cleanly: {} insertion(s) kept, {} deletion(s) omitted.\n",
            doc.tracked_insertions, doc.tracked_deletions
        ));
    }
    out.push_str("Note: This Word/ODT file is read-only. Do NOT emit `jinrai-file` blocks targeting it directly.\n");

    if !doc.sections.is_empty() {
        out.push_str("\nSection Outline:\n");
        for sec in doc.sections.iter().take(24) {
            out.push_str(&format!("- §{} {}\n", sec.index + 1, sec.title));
        }
    }

    if let Some(sec) = focused_section.and_then(|i| doc.sections.get(i)) {
        out.push_str(&format!(
            "\nFocused Section (§{} {}):\n{}\n",
            sec.index + 1,
            sec.title,
            truncate_chars(&sec.markdown, 14_000)
        ));
    } else {
        let keywords = prompt_keywords(prompt);
        if !keywords.is_empty() && doc.sections.len() > 2 && doc.full_markdown.len() > 14_000 {
            let mut scored: Vec<(usize, usize)> = doc
                .sections
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    let hay = format!("{} {}", s.title, s.plain_text).to_ascii_lowercase();
                    let hits = keywords.iter().filter(|k| hay.contains(k.as_str())).count();
                    (hits, i)
                })
                .filter(|(hits, _)| *hits > 0)
                .collect();
            scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            if !scored.is_empty() {
                out.push_str("\nRelevant Sections:\n");
                let mut budget = 14_000usize;
                for (_, idx) in scored.into_iter().take(4) {
                    if budget < 300 {
                        break;
                    }
                    let sec = &doc.sections[idx];
                    let chunk = truncate_chars(&sec.markdown, budget.min(5_000));
                    budget = budget.saturating_sub(chunk.len());
                    out.push_str(&format!("\n{chunk}\n"));
                }
            } else {
                out.push_str(&format!(
                    "\nDocument Content:\n{}\n",
                    truncate_chars(&doc.full_markdown, 14_000)
                ));
            }
        } else {
            out.push_str(&format!(
                "\nDocument Content:\n{}\n",
                truncate_chars(&doc.full_markdown, 14_000)
            ));
        }
    }

    if !doc.comments.is_empty() {
        out.push_str(&format!(
            "\n{}\n",
            truncate_chars(&doc.comments_markdown(), 2_500)
        ));
    }
    out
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

    fn write_zip_entries(path: &Path, entries: &[(&str, &str)]) {
        use std::io::Write;
        let file = File::create(path).unwrap();
        let mut zw = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, body) in entries {
            zw.start_file(*name, opts).unwrap();
            zw.write_all(body.as_bytes()).unwrap();
        }
        zw.finish().unwrap();
    }

    #[test]
    fn loads_pptx_deck_order_bullets_tables_notes_media_and_slices_llm_context() {
        let dir = tempfile::tempdir().unwrap();
        let pptx_path = dir.path().join("pitch.pptx");
        write_zip_entries(
            &pptx_path,
            &[
                (
                    "docProps/core.xml",
                    r#"<?xml version="1.0"?><cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Aether Seed Deck</dc:title><dc:creator>Maya Lin</dc:creator></cp:coreProperties>"#,
                ),
                (
                    "ppt/presentation.xml",
                    r#"<?xml version="1.0"?><p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst><p:sldId id="256" r:id="rId2"/><p:sldId id="257" r:id="rId1"/></p:sldIdLst></p:presentation>"#,
                ),
                (
                    "ppt/_rels/presentation.xml.rels",
                    r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide2.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/></Relationships>"#,
                ),
                (
                    "ppt/slides/slide1.xml",
                    r#"<?xml version="1.0"?><p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>Aether Coffee &amp; Co</a:t></a:r></a:p></p:txBody></p:sp><p:sp><p:nvSpPr><p:nvPr><p:ph type="subTitle"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>Direct-Trade Micro-Roastery</a:t></a:r></a:p></p:txBody></p:sp><p:sp><p:nvSpPr><p:nvPr><p:ph idx="1"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:pPr lvl="0"/><a:r><a:t>48-hour roast-to-door</a:t></a:r></a:p><a:p><a:pPr lvl="1"/><a:r><a:t>68.4% gross margin</a:t></a:r></a:p></p:txBody></p:sp><p:sp><p:nvSpPr><p:nvPr><p:ph type="sldNum"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>1</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#,
                ),
                (
                    "ppt/slides/_rels/slide1.xml.rels",
                    r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide" Target="../notesSlides/notesSlide1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/roaster_hero.png"/></Relationships>"#,
                ),
                (
                    "ppt/notesSlides/notesSlide1.xml",
                    r#"<?xml version="1.0"?><p:notes xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>Open with the grower payment story.</a:t></a:r></a:p></p:txBody></p:sp><p:sp><p:nvSpPr><p:nvPr><p:ph type="sldNum"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>1</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:notes>"#,
                ),
                (
                    "ppt/slides/slide2.xml",
                    r#"<?xml version="1.0"?><p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>Unit Economics</a:t></a:r></a:p></p:txBody></p:sp><p:graphicFrame><a:graphic><a:graphicData><a:tbl><a:tr><a:tc><a:txBody><a:p><a:r><a:t>Metric</a:t></a:r></a:p></a:txBody></a:tc><a:tc><a:txBody><a:p><a:r><a:t>Value</a:t></a:r></a:p></a:txBody></a:tc></a:tr><a:tr><a:tc><a:txBody><a:p><a:r><a:t>Year 1 Rev</a:t></a:r></a:p></a:txBody></a:tc><a:tc><a:txBody><a:p><a:r><a:t>$1.01M</a:t></a:r></a:p></a:txBody></a:tc></a:tr></a:tbl></a:graphicData></a:graphic></p:graphicFrame></p:spTree></p:cSld></p:sld>"#,
                ),
            ],
        );

        let deck = load_deck_file(&pptx_path, "pitch.pptx").unwrap();
        assert_eq!(deck.kind, DeckKind::Pptx);
        assert_eq!(deck.title, "Aether Seed Deck");
        assert_eq!(deck.author.as_deref(), Some("Maya Lin"));
        assert_eq!(deck.slide_count(), 2);

        // Slide 1 comes first per presentation.xml sldIdLst (rId2 before rId1)
        let s1 = &deck.slides[0];
        assert_eq!(s1.title, "Aether Coffee & Co");
        assert_eq!(s1.subtitle, "Direct-Trade Micro-Roastery");
        assert_eq!(s1.bullets.len(), 2);
        assert_eq!(s1.bullets[0].level, 0);
        assert_eq!(s1.bullets[1].level, 1);
        assert_eq!(s1.notes, "Open with the grower payment story.");
        assert_eq!(s1.media, vec!["roaster_hero.png".to_string()]);
        assert!(!s1.plain_text.contains("\n1\n")); // sldNum boilerplate skipped

        // Slide 2 table extracted cleanly
        let s2 = &deck.slides[1];
        assert_eq!(s2.title, "Unit Economics");
        assert_eq!(s2.tables.len(), 1);
        assert_eq!(s2.tables[0].rows[1], vec!["Year 1 Rev", "$1.01M"]);
        assert!(s2.to_markdown(2, true).contains("| Year 1 Rev | $1.01M |"));

        // Navigation & slide-indexed LLM context
        assert_eq!(deck.find_slide_by_query("s.2"), Some(1));
        assert_eq!(deck.find_slide_by_query("unit economics"), Some(1));
        assert_eq!(resolve_deck_prompt_slides("Critique slide 2 and s.1", 5), vec![1, 2]);
        let ctx_s2 = build_deck_context_for_llm(&deck, "Critique slide 2 metrics", 0);
        assert!(ctx_s2.contains("Slide 2 / 2 — Unit Economics"));
        assert!(ctx_s2.contains("$1.01M"));
        assert!(!ctx_s2.contains("Open with the grower payment story."));
    }

    #[test]
    fn loads_odp_deck_slides_lists_tables_media_and_notes() {
        let dir = tempfile::tempdir().unwrap();
        let odp_path = dir.path().join("roadmap.odp");
        write_zip_entries(
            &odp_path,
            &[
                (
                    "meta.xml",
                    r#"<?xml version="1.0"?><office:document-meta xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:dc="http://purl.org/dc/elements/1.1/"><office:meta><dc:title>Q3 Launch Plan</dc:title><dc:creator>Operations</dc:creator></office:meta></office:document-meta>"#,
                ),
                (
                    "content.xml",
                    r#"<?xml version="1.0"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:presentation="urn:oasis:names:tc:opendocument:xmlns:presentation:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:xlink="http://www.w3.org/1999/xlink"><office:body><office:presentation>
  <draw:page draw:name="Intro">
    <draw:frame presentation:class="title"><draw:text-box><text:p>Q3 Roastery Launch</text:p></draw:text-box></draw:frame>
    <draw:frame presentation:class="outline"><draw:text-box><text:list><text:list-item><text:p>Install Loring S15</text:p><text:list><text:list-item><text:p>Venting inspection passed</text:p></text:list-item></text:list></text:list-item></text:list></draw:text-box></draw:frame>
    <draw:frame><draw:image xlink:href="Pictures/floorplan.png"/></draw:frame>
    <presentation:notes><draw:frame presentation:class="notes"><draw:text-box><text:p>Remind board of permit timeline.</text:p></draw:text-box></draw:frame></presentation:notes>
  </draw:page>
  <draw:page draw:name="Budget">
    <draw:frame presentation:class="title"><draw:text-box><text:p>CapEx Breakdown</text:p></draw:text-box></draw:frame>
    <draw:frame><table:table><table:table-row><table:table-cell><text:p>Item</text:p></table:table-cell><table:table-cell><text:p>Cost</text:p></table:table-cell></table:table-row><table:table-row><table:table-cell><text:p>Roaster</text:p></table:table-cell><table:table-cell><text:p>$64,000</text:p></table:table-cell></table:table-row></table:table></draw:frame>
  </draw:page>
</office:presentation></office:body></office:document-content>"#,
                ),
            ],
        );

        let deck = load_deck_file(&odp_path, "roadmap.odp").unwrap();
        assert_eq!(deck.kind, DeckKind::Odp);
        assert_eq!(deck.title, "Q3 Launch Plan");
        assert_eq!(deck.slide_count(), 2);
        assert_eq!(deck.slides[0].title, "Q3 Roastery Launch");
        assert_eq!(deck.slides[0].bullets[0].level, 0);
        assert_eq!(deck.slides[0].bullets[1].level, 1);
        assert_eq!(deck.slides[0].media, vec!["floorplan.png".to_string()]);
        assert_eq!(deck.slides[0].notes, "Remind board of permit timeline.");
        assert_eq!(deck.slides[1].tables[0].rows[1], vec!["Roaster", "$64,000"]);

        // Export handout Markdown includes pagebreak & speaker notes
        let handout = deck.full_markdown(true);
        assert!(handout.contains("<!-- pagebreak -->"));
        assert!(handout.contains("Remind board of permit timeline."));
        assert!(handout.contains("| Roaster | $64,000 |"));
    }

    #[test]
    fn loads_docx_headings_formatting_lists_tables_links_comments_and_tracked_changes() {
        let dir = tempfile::tempdir().unwrap();
        let docx_path = dir.path().join("proposal.docx");
        write_zip_entries(
            &docx_path,
            &[
                (
                    "docProps/core.xml",
                    r#"<?xml version="1.0"?><cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Q4 Editorial Proposal</dc:title><dc:creator>Ada Lovelace</dc:creator></cp:coreProperties>"#,
                ),
                (
                    "word/_rels/document.xml.rels",
                    r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://jinr.ai" TargetMode="External"/></Relationships>"#,
                ),
                (
                    "word/numbering.xml",
                    r#"<?xml version="1.0"?><w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:abstractNum w:abstractNumId="1"><w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/></w:lvl></w:abstractNum><w:abstractNum w:abstractNumId="2"><w:lvl w:ilvl="0"><w:numFmt w:val="decimal"/></w:lvl></w:abstractNum><w:num w:numId="10"><w:abstractNumId w:val="1"/></w:num><w:num w:numId="20"><w:abstractNumId w:val="2"/></w:num></w:numbering>"#,
                ),
                (
                    "word/comments.xml",
                    r#"<?xml version="1.0"?><w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:comment w:id="0" w:author="Grace Hopper" w:date="2026-12-20T10:00:00Z"><w:p><w:r><w:t>Tighten the Q4 timeline section.</w:t></w:r></w:p></w:comment></w:comments>"#,
                ),
                (
                    "word/document.xml",
                    r#"<?xml version="1.0"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body>
  <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Executive Summary</w:t></w:r></w:p>
  <w:p><w:r><w:t xml:space="preserve">We are launching </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>Jinr.ai</w:t></w:r><w:r><w:t xml:space="preserve"> with </w:t></w:r><w:del w:id="1" w:author="Editor"><w:r><w:delText>deprecated</w:delText></w:r></w:del><w:ins w:id="2" w:author="Editor"><w:r><w:t>native</w:t></w:r></w:ins><w:r><w:t xml:space="preserve"> docs at </w:t></w:r><w:hyperlink r:id="rId5"><w:r><w:t>our site</w:t></w:r></w:hyperlink><w:r><w:t>.</w:t></w:r></w:p>
  <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="10"/></w:numPr></w:pPr><w:r><w:t>Fast local search</w:t></w:r></w:p>
  <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="20"/></w:numPr></w:pPr><w:r><w:t>Step one</w:t></w:r></w:p>
  <w:p><w:pPr><w:pStyle w:val="Heading2"/></w:pPr><w:r><w:t>Budget Table</w:t></w:r></w:p>
  <w:tbl>
    <w:tr><w:tc><w:p><w:r><w:t>Item</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Amount</w:t></w:r></w:p></w:tc></w:tr>
    <w:tr><w:tc><w:p><w:r><w:t>Printing</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>$4,200</w:t></w:r></w:p></w:tc></w:tr>
  </w:tbl>
</w:body></w:document>"#,
                ),
            ],
        );

        let doc = load_word_doc_file(&docx_path, "proposal.docx").unwrap();
        assert_eq!(doc.kind, WordDocKind::Docx);
        assert_eq!(doc.title, "Q4 Editorial Proposal");
        assert_eq!(doc.author.as_deref(), Some("Ada Lovelace"));
        assert_eq!(doc.sections.len(), 2);
        assert_eq!(doc.sections[0].title, "Executive Summary");
        assert_eq!(doc.sections[1].title, "Budget Table");
        assert_eq!(doc.tracked_insertions, 1);
        assert_eq!(doc.tracked_deletions, 1);
        assert!(doc.full_markdown.contains("**Jinr.ai**"));
        assert!(doc.full_markdown.contains("native"));
        assert!(!doc.full_markdown.contains("deprecated"));
        assert!(doc.full_markdown.contains("[our site](https://jinr.ai)"));
        assert!(doc.full_markdown.contains("- Fast local search"));
        assert!(doc.full_markdown.contains("1. Step one"));
        assert!(doc.full_markdown.contains("| Printing | $4,200 |"));
        assert_eq!(doc.comments.len(), 1);
        assert_eq!(doc.comments[0].author, "Grace Hopper");
        assert!(doc.view_markdown(None, true).contains("Tighten the Q4 timeline section."));
        assert!(!doc.view_markdown(None, false).contains("Tighten the Q4 timeline section."));
        assert_eq!(doc.find_section_by_query("budget"), Some(1));
        let ctx = build_word_doc_context_for_llm(&doc, "check budget", Some(1));
        assert!(ctx.contains("Budget Table"));
        assert!(ctx.contains("$4,200"));
        assert!(ctx.contains("Grace Hopper"));
    }

    #[test]
    fn loads_odt_headings_formatting_lists_tables_annotations_and_tracked_changes() {
        let dir = tempfile::tempdir().unwrap();
        let odt_path = dir.path().join("handbook.odt");
        write_zip_entries(
            &odt_path,
            &[
                (
                    "meta.xml",
                    r#"<?xml version="1.0"?><office:document-meta xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:dc="http://purl.org/dc/elements/1.1/"><office:meta><dc:title>Field Handbook</dc:title><dc:creator>Editorial Team</dc:creator></office:meta></office:document-meta>"#,
                ),
                (
                    "content.xml",
                    r#"<?xml version="1.0"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:xlink="http://www.w3.org/1999/xlink">
  <office:automatic-styles>
    <style:style style:name="T1" style:family="text"><style:text-properties fo:font-weight="bold"/></style:style>
    <style:style style:name="T2" style:family="text"><style:text-properties fo:font-style="italic"/></style:style>
  </office:automatic-styles>
  <office:body><office:text>
    <text:tracked-changes><text:changed-region text:id="ct1"><text:deletion><text:p>Deleted secret line</text:p></text:deletion></text:changed-region></text:tracked-changes>
    <text:h text:outline-level="1">Overview</text:h>
    <text:p>Read the <text:span text:style-name="T1">core</text:span> <text:span text:style-name="T2">guide</text:span> at <text:a xlink:href="https://example.org">Docs</text:a>.<office:annotation><dc:creator>Reviewer</dc:creator><dc:date>2026-12-21</dc:date><text:p>Double check link.</text:p></office:annotation></text:p>
    <text:list><text:list-item><text:p>First item</text:p></text:list-item></text:list>
    <table:table><table:table-row><table:table-cell><text:p>Key</text:p></table:table-cell><table:table-cell><text:p>Val</text:p></table:table-cell></table:table-row><table:table-row><table:table-cell><text:p>Mode</text:p></table:table-cell><table:table-cell><text:p>Zen</text:p></table:table-cell></table:table-row></table:table>
  </office:text></office:body>
</office:document-content>"#,
                ),
            ],
        );

        let doc = load_word_doc_file(&odt_path, "handbook.odt").unwrap();
        assert_eq!(doc.kind, WordDocKind::Odt);
        assert_eq!(doc.title, "Field Handbook");
        assert_eq!(doc.author.as_deref(), Some("Editorial Team"));
        assert_eq!(doc.sections.len(), 1);
        assert_eq!(doc.tracked_deletions, 1);
        assert!(!doc.full_markdown.contains("Deleted secret line"));
        assert!(doc.full_markdown.contains("**core**"));
        assert!(doc.full_markdown.contains("*guide*"));
        assert!(doc.full_markdown.contains("[Docs](https://example.org)"));
        assert!(doc.full_markdown.contains("- First item"));
        assert!(doc.full_markdown.contains("| Mode | Zen |"));
        assert_eq!(doc.comments.len(), 1);
        assert_eq!(doc.comments[0].text, "Double check link.");
    }
}
