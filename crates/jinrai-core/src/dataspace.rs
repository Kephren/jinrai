//! Phase 15: Unified Dataspace Navigation Grammar (`::`, `.`, `["..."]`),
//! Sourcemap Address Translation, and Deterministic Trigger Classification.

use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::comfy::{detect_natural_render_intent, parse_image_prompt_update};
use crate::prompt_engine::parse_slash_command;
use crate::reader::is_readonly_doc_path;
use crate::workspace::{
    WorkspaceFileEntry, detect_workspace_write_intent, find_mentioned_workspace_file,
};

/// Returns `true` if `s` can be written as a bare dot identifier (no spaces, slashes, dots, or symbols).
pub fn is_bare_dataspace_ident(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Formats a structural segment name for canonical addresses & autopredict:
/// - Clean names -> `Projections`
/// - Names with spaces, `/`, `.`, or symbols -> `["Q1 / Q2 Budget"]`
pub fn format_dataspace_ident(name: &str) -> String {
    if is_bare_dataspace_ident(name) {
        name.to_string()
    } else {
        let escaped = name.replace('\\', "\\\\").replace('"', "\\\"");
        format!("[\"{escaped}\"]")
    }
}

/// Formats a child segment appended onto an existing canonical path prefix.
pub fn join_dataspace_segment(prefix: &str, name: &str) -> String {
    let seg = format_dataspace_ident(name);
    if prefix.is_empty() {
        seg
    } else if seg.starts_with('[') {
        format!("{prefix}{seg}")
    } else {
        format!("{prefix}.{seg}")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DataspaceSegment {
    /// Named key, sheet, XML element, or bare identifier (`Projections`, `["Q1 / Q2 Budget"]`).
    Ident(String),
    /// 0-based or 1-based numeric array index (`[0]`, `[1]`).
    Index(usize),
    /// Attribute filter (`[id="CUST-88"]`).
    Attr { key: String, value: String },
    /// Canonical dataspace axis (`row[2]`, `col[revenue]`, `cell[B2]`, `range[A1:D4]`,
    /// `section[opening]`, `page[3]`, `slide[2]`, `sheet[Projections]`, `line[12]`).
    Axis { name: String, arg: String },
    /// Universal line / line-range fallback (`L12`, `L12..L28`).
    LineRange { start: usize, end: usize },
}

impl DataspaceSegment {
    pub fn format_segment(&self, is_first: bool) -> String {
        match self {
            Self::Ident(s) => {
                if is_bare_dataspace_ident(s) {
                    if is_first {
                        s.clone()
                    } else {
                        format!(".{s}")
                    }
                } else {
                    format_dataspace_ident(s)
                }
            }
            Self::Index(i) => format!("[{i}]"),
            Self::Attr { key, value } => {
                let esc = value.replace('\\', "\\\\").replace('"', "\\\"");
                format!("[{key}=\"{esc}\"]")
            }
            Self::Axis { name, arg } => {
                let formatted_arg = if is_bare_dataspace_ident(arg) || arg.contains(':') || arg.contains("..") {
                    arg.clone()
                } else {
                    let esc = arg.replace('\\', "\\\\").replace('"', "\\\"");
                    format!("\"{esc}\"")
                };
                if is_first {
                    format!("{name}[{formatted_arg}]")
                } else {
                    format!(".{name}[{formatted_arg}]")
                }
            }
            Self::LineRange { start, end } => {
                let body = if start == end {
                    format!("L{start}")
                } else {
                    format!("L{start}..L{end}")
                };
                if is_first {
                    body
                } else {
                    format!(".{body}")
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataspaceAddress {
    /// Optional workspace-relative file anchor before `::` (e.g., `chapters/01.md`, `budget.xlsx`).
    pub file: Option<String>,
    pub segments: Vec<DataspaceSegment>,
}

const CANONICAL_AXES: &[&str] = &[
    "sheet",
    "row",
    "column",
    "cell",
    "range",
    "section",
    "paragraph",
    "sentence",
    "word",
    "page",
    "slide",
    "line",
];

/// Parses a 1-based single index (`"2"` -> `(2, 2)`) or inclusive range (`"2..5"`, `"2..=5"` -> `(2, 5)`).
/// Rejects 0 or non-numeric inputs.
pub fn parse_one_based_range(arg: &str) -> Option<(usize, usize)> {
    let trimmed = arg.trim().trim_matches('"').trim_matches('\'');
    if trimmed.is_empty() {
        return None;
    }
    if let Some((a_raw, b_raw)) = trimmed
        .split_once("..=")
        .or_else(|| trimmed.split_once(".."))
    {
        let a = a_raw.trim().parse::<usize>().ok()?;
        let b = b_raw.trim().parse::<usize>().ok()?;
        if a == 0 || b == 0 {
            return None;
        }
        return Some((a.min(b), a.max(b)));
    }
    let n = trimmed.parse::<usize>().ok()?;
    if n == 0 {
        return None;
    }
    Some((n, n))
}

/// Decoded Markdown / plain-text prose depth query from a `DataspaceAddress`
/// (e.g. `chapter1.md::section[intro].paragraph[2].sentence[1].word[3]`, `notes.md::paragraph[1..3]`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MarkdownProseQuery {
    pub section: Option<String>,
    pub para_range: Option<(usize, usize)>,
    pub sent_range: Option<(usize, usize)>,
    pub word_range: Option<(usize, usize)>,
    pub line_range: Option<(usize, usize)>,
}

impl MarkdownProseQuery {
    pub fn has_prose_target(&self) -> bool {
        self.para_range.is_some() || self.sent_range.is_some() || self.word_range.is_some()
    }
}

impl DataspaceAddress {
    /// Parses a canonical Phase 15 address (`file.xlsx::Projections.row[2].revenue`,
    /// `["Q1 / Q2 Budget"].col["Revenue ($)"]`, `order.customer[id="CUST-88"].name`,
    /// `slide[2]`, `page[3]`, `section[opening]`, `L12..L28`), plus clean backwards-compatible
    /// shorthands (`#opening`, `p.2`, `s.3`, `Sheet!B2`).
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw
            .trim()
            .trim_matches('`')
            .trim_matches('\'')
            .trim_end_matches(&['.', ',', ';', '?', '!'][..]);
        if trimmed.is_empty() {
            return None;
        }

        // Split optional `file::struct_path` on first unquoted `::`
        let (file, body) = if let Some(idx) = find_unquoted_double_colon(trimmed) {
            let f = trimmed[..idx].trim();
            let rest = trimmed[idx + 2..].trim();
            let file_opt = (!f.is_empty()).then(|| f.to_string());
            (file_opt, rest)
        } else {
            (None, trimmed)
        };

        if body.is_empty() {
            return file.map(|f| Self {
                file: Some(f),
                segments: Vec::new(),
            });
        }

        // Shorthand: `#slug` -> `section[slug]`
        if let Some(slug) = body.strip_prefix('#')
            && !slug.trim().is_empty()
        {
            return Some(Self {
                file,
                segments: vec![DataspaceSegment::Axis {
                    name: "section".to_string(),
                    arg: slug.trim().to_string(),
                }],
            });
        }

        // Shorthand: `p.2` / `s.3` -> `page[2]` / `slide[3]`
        let low_body = body.to_ascii_lowercase();
        if let Some(num) = low_body.strip_prefix("p.")
            && num.chars().all(|c| c.is_ascii_digit())
            && !num.is_empty()
        {
            return Some(Self {
                file,
                segments: vec![DataspaceSegment::Axis {
                    name: "page".to_string(),
                    arg: num.to_string(),
                }],
            });
        }
        if let Some(num) = low_body.strip_prefix("s.")
            && num.chars().all(|c| c.is_ascii_digit())
            && !num.is_empty()
        {
            return Some(Self {
                file,
                segments: vec![DataspaceSegment::Axis {
                    name: "slide".to_string(),
                    arg: num.to_string(),
                }],
            });
        }

        // Shorthand: `Sheet!B2` or `Sheet!A1:D4`
        if let Some((sheet_part, cell_part)) = body.split_once('!')
            && !sheet_part.trim().is_empty()
            && !cell_part.trim().is_empty()
            && !body.contains('[')
        {
            let sh = sheet_part.trim().trim_matches('"').trim_matches('\'');
            let cp = cell_part.trim();
            let axis_name = if cp.contains(':') { "range" } else { "cell" };
            return Some(Self {
                file,
                segments: vec![
                    DataspaceSegment::Ident(sh.to_string()),
                    DataspaceSegment::Axis {
                        name: axis_name.to_string(),
                        arg: cp.to_string(),
                    },
                ],
            });
        }

        // Universal line range: `L12` or `L12..L28` or `L12-28`
        if let Some((start, end)) = parse_line_range_token(body) {
            return Some(Self {
                file,
                segments: vec![DataspaceSegment::LineRange { start, end }],
            });
        }

        // Parse canonical dot + bracket grammar
        let segments = parse_canonical_segments(body)?;
        if segments.is_empty() {
            return None;
        }
        Some(Self { file, segments })
    }

    /// Formats back to canonical Phase 15 string (`file::a.b["Special Name"][0]`).
    pub fn format_canonical(&self) -> String {
        let mut body = String::new();
        for (i, seg) in self.segments.iter().enumerate() {
            body.push_str(&seg.format_segment(i == 0));
        }
        match (&self.file, body.is_empty()) {
            (Some(f), true) => f.clone(),
            (Some(f), false) => format!("{f}::{body}"),
            (None, _) => body,
        }
    }

    /// Translates into a query understood by `LoadedStructuredDoc` (JSON/YAML/TOML/XML) + line spans.
    pub fn to_structured_query(&self, is_xml: bool) -> String {
        if self.segments.len() == 1
            && let DataspaceSegment::LineRange { start, end } = self.segments[0]
        {
            return if start == end {
                format!("L{start}")
            } else {
                format!("L{start}..L{end}")
            };
        }
        if is_xml {
            if self.segments.len() == 1
                && let DataspaceSegment::Ident(s) = &self.segments[0]
                && s.starts_with('<')
                && s.ends_with('>')
            {
                return s.trim_matches(|c| c == '<' || c == '>').to_string();
            }
            let mut out = String::new();
            for seg in &self.segments {
                match seg {
                    DataspaceSegment::Ident(s) => {
                        let clean = s.trim_matches(|c| c == '<' || c == '>');
                        out.push('/');
                        out.push_str(clean);
                    }
                    DataspaceSegment::Index(i) => {
                        // XML sibling indices are 1-based (`item[2]`), while `[0]` gracefully maps to `[1]`.
                        let idx_1based = if *i == 0 { 1 } else { *i };
                        out.push_str(&format!("[{idx_1based}]"));
                    }
                    DataspaceSegment::Attr { key, value } => {
                        out.push_str(&format!("[@{key}=\"{value}\"]"));
                    }
                    DataspaceSegment::Axis { name, arg } => {
                        if name == "line" {
                            return format!("L{arg}");
                        }
                        out.push('/');
                        out.push_str(name);
                        out.push_str(&format!("[{arg}]"));
                    }
                    DataspaceSegment::LineRange { start, .. } => {
                        return format!("L{start}");
                    }
                }
            }
            out
        } else {
            let mut out = String::new();
            for (i, seg) in self.segments.iter().enumerate() {
                match seg {
                    DataspaceSegment::Ident(s) => {
                        if i > 0 {
                            out.push('.');
                        }
                        out.push_str(s);
                    }
                    DataspaceSegment::Index(idx) => {
                        out.push_str(&format!("[{idx}]"));
                    }
                    DataspaceSegment::Attr { key, value } => {
                        out.push_str(&format!("[{key}=\"{value}\"]"));
                    }
                    DataspaceSegment::Axis { name, arg } => {
                        if name == "line" {
                            return format!("L{arg}");
                        }
                        if i > 0 {
                            out.push('.');
                        }
                        out.push_str(&format!("{name}[{arg}]"));
                    }
                    DataspaceSegment::LineRange { start, .. } => {
                        return format!("L{start}");
                    }
                }
            }
            out
        }
    }

    /// Translates into a query understood by `parse_table_snippet_target` / table navigator.
    pub fn to_table_query(&self) -> String {
        let mut sheet: Option<String> = None;
        let mut rest_parts: Vec<String> = Vec::new();
        for (i, seg) in self.segments.iter().enumerate() {
            match seg {
                DataspaceSegment::Axis { name, arg } if name == "sheet" => {
                    sheet = Some(arg.clone());
                }
                DataspaceSegment::Ident(s) if i == 0 && self.segments.len() > 1 => {
                    sheet = Some(s.clone());
                }
                DataspaceSegment::Axis { name, arg } if name == "cell" || name == "range" => {
                    rest_parts.push(arg.clone());
                }
                DataspaceSegment::Axis { name, arg } if name == "row" => {
                    rest_parts.push(format!("row {arg}"));
                }
                DataspaceSegment::Axis { name, arg } if name == "column" => {
                    rest_parts.push(format!("column {arg}"));
                }
                DataspaceSegment::Axis { arg, .. } => {
                    rest_parts.push(arg.clone());
                }
                DataspaceSegment::Ident(s) => {
                    rest_parts.push(s.clone());
                }
                DataspaceSegment::Index(idx) => {
                    rest_parts.push(format!("row {}", idx + 1));
                }
                DataspaceSegment::LineRange { start, .. } => {
                    rest_parts.push(format!("L{start}"));
                }
                DataspaceSegment::Attr { key, value } => {
                    rest_parts.push(format!("{key}={value}"));
                }
            }
        }
        match (sheet, rest_parts.is_empty()) {
            (Some(sh), true) => sh,
            (Some(sh), false) => format!("{sh}!{}", rest_parts.join("/")),
            (None, _) => rest_parts.join("/"),
        }
    }

    /// Translates into a Markdown / HTML section query.
    pub fn to_section_query(&self) -> String {
        for seg in &self.segments {
            match seg {
                DataspaceSegment::Axis { name, arg } if name == "section" => {
                    return format!("#{arg}");
                }
                DataspaceSegment::LineRange { start, .. } => {
                    return format!("L{start}");
                }
                DataspaceSegment::Ident(s) => return s.clone(),
                _ => {}
            }
        }
        String::new()
    }

    /// Translates into a structured Markdown/plain-text prose query supporting
    /// `section[slug]`, `paragraph[N]`, `paragraph[A..B]`, `sentence[N]`, `sentence[A..B]`,
    /// `word[N]`, `word[A..B]`, and `L1..L5`.
    pub fn to_markdown_prose_query(&self) -> MarkdownProseQuery {
        let mut q = MarkdownProseQuery::default();
        for seg in &self.segments {
            match seg {
                DataspaceSegment::Axis { name, arg } if name == "section" => {
                    q.section = Some(format!("#{arg}"));
                }
                DataspaceSegment::Axis { name, arg } if name == "paragraph" => {
                    q.para_range = parse_one_based_range(arg);
                }
                DataspaceSegment::Axis { name, arg } if name == "sentence" => {
                    q.sent_range = parse_one_based_range(arg);
                }
                DataspaceSegment::Axis { name, arg } if name == "word" => {
                    q.word_range = parse_one_based_range(arg);
                }
                DataspaceSegment::LineRange { start, end } => {
                    q.line_range = Some((*start, *end));
                }
                DataspaceSegment::Ident(s) if q.section.is_none() => {
                    q.section = Some(s.clone());
                }
                _ => {}
            }
        }
        q
    }

    /// Translates into a PDF page or Slide Deck slide query.
    pub fn to_page_or_slide_query(&self) -> String {
        for seg in &self.segments {
            match seg {
                DataspaceSegment::Axis { name, arg } if name == "page" || name == "slide" => {
                    return arg.clone();
                }
                DataspaceSegment::Index(idx) => return (idx + 1).to_string(),
                DataspaceSegment::Ident(s) => return s.clone(),
                _ => {}
            }
        }
        String::new()
    }
}

fn find_unquoted_double_colon(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut in_quote = false;
    let mut i = 0usize;
    while i + 1 < bytes.len() {
        if bytes[i] == b'"' && (i == 0 || bytes[i - 1] != b'\\') {
            in_quote = !in_quote;
        } else if !in_quote && bytes[i] == b':' && bytes[i + 1] == b':' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn parse_line_range_token(s: &str) -> Option<(usize, usize)> {
    static LINE_RE: OnceLock<Regex> = OnceLock::new();
    let re = LINE_RE.get_or_init(|| {
        Regex::new(r"^(?i)L(\d{1,7})(?:(?:\.\.|-)(?:L)?(\d{1,7}))?$").unwrap()
    });
    let cap = re.captures(s.trim())?;
    let a: usize = cap[1].parse().ok()?;
    let b: usize = cap
        .get(2)
        .and_then(|m| m.as_str().parse().ok())
        .unwrap_or(a);
    if a == 0 || b == 0 {
        return None;
    }
    Some((a.min(b), a.max(b)))
}

fn parse_canonical_segments(input: &str) -> Option<Vec<DataspaceSegment>> {
    let mut out = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0usize;
    let len = chars.len();

    while i < len {
        // Skip leading dot between segments
        if chars[i] == '.' {
            i += 1;
            if i >= len {
                break;
            }
        }

        if chars[i] == '[' {
            // Bracketed segment: `["quoted name"]`, `[0]`, or `[key="value"]`
            let (seg, next_i) = parse_bracket_segment(&chars, i)?;
            out.push(seg);
            i = next_i;
            continue;
        }

        // Bare identifier (possibly followed immediately by `[arg]` for a canonical axis like `row[2]`)
        let start = i;
        while i < len && chars[i] != '.' && chars[i] != '[' {
            i += 1;
        }
        let token: String = chars[start..i].iter().collect();
        let tok_trim = token.trim();
        if tok_trim.is_empty() {
            continue;
        }
        if let Some((a, b)) = parse_line_range_token(tok_trim) {
            out.push(DataspaceSegment::LineRange { start: a, end: b });
            continue;
        }

        let tok_low = tok_trim.to_ascii_lowercase();
        if i < len && chars[i] == '[' && CANONICAL_AXES.contains(&tok_low.as_str()) {
            let (raw_arg, next_i) = read_bracket_inner(&chars, i)?;
            let unquoted = unquote_inner(&raw_arg);
            out.push(DataspaceSegment::Axis {
                name: tok_low,
                arg: unquoted,
            });
            i = next_i;
        } else {
            out.push(DataspaceSegment::Ident(tok_trim.to_string()));
        }
    }

    Some(out)
}

fn read_bracket_inner(chars: &[char], open_idx: usize) -> Option<(String, usize)> {
    if chars.get(open_idx) != Some(&'[') {
        return None;
    }
    let mut i = open_idx + 1;
    let mut in_quote = false;
    let mut esc = false;
    let mut buf = String::new();
    while i < chars.len() {
        let ch = chars[i];
        if esc {
            buf.push(ch);
            esc = false;
            i += 1;
            continue;
        }
        if ch == '\\' && in_quote {
            esc = true;
            i += 1;
            continue;
        }
        if ch == '"' {
            in_quote = !in_quote;
            buf.push(ch);
            i += 1;
            continue;
        }
        if ch == ']' && !in_quote {
            return Some((buf.trim().to_string(), i + 1));
        }
        buf.push(ch);
        i += 1;
    }
    None
}

fn unquote_inner(s: &str) -> String {
    let t = s.trim();
    if t.len() >= 2 && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\''))) {
        t[1..t.len() - 1].to_string()
    } else {
        t.to_string()
    }
}

fn parse_bracket_segment(chars: &[char], open_idx: usize) -> Option<(DataspaceSegment, usize)> {
    let (inner, next_i) = read_bracket_inner(chars, open_idx)?;
    if inner.is_empty() {
        return None;
    }
    // Quoted identifier `["Q1 / Q2 Budget"]`
    if (inner.starts_with('"') && inner.ends_with('"'))
        || (inner.starts_with('\'') && inner.ends_with('\''))
    {
        return Some((DataspaceSegment::Ident(unquote_inner(&inner)), next_i));
    }
    // Pure integer index `[0]`
    if let Ok(idx) = inner.parse::<usize>() {
        return Some((DataspaceSegment::Index(idx), next_i));
    }
    // Attribute match `[id="CUST-88"]` or `[@id="CUST-88"]`
    if let Some((k, v)) = inner.split_once('=') {
        let key = k.trim().trim_start_matches('@').to_string();
        let value = unquote_inner(v);
        if !key.is_empty() {
            return Some((DataspaceSegment::Attr { key, value }, next_i));
        }
    }
    Some((DataspaceSegment::Ident(inner), next_i))
}

/// Strips any leading `<file>::` anchor (respecting quoted segments) and returns the structural tail.
pub fn strip_file_anchor(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(pos) = find_unquoted_double_colon(trimmed) {
        trimmed[pos + 2..].trim()
    } else {
        trimmed
    }
}

/// Extracts canonical `file::...` or axis-addressed tokens (`row[2]`, `slide[2]`, `tiers[1].price`,
/// `order.customer[id="CUST-81"].name`, `budget.xlsx::["Q1 / Q2 Budget"]["Revenue ($)"]`)
/// from a natural-language prompt for deterministic targeting.
pub fn extract_dataspace_addresses(prompt: &str) -> Vec<DataspaceAddress> {
    static ADDR_RE: OnceLock<Regex> = OnceLock::new();
    let re = ADDR_RE.get_or_init(|| {
        Regex::new(
            r#"(?:[\w./-]+\.[A-Za-z0-9]{1,8}::(?:[^"\s,;]|"[^"]*")+|\b(?:sheet|row|column|col|cell|range|section|paragraph|sentence|word|page|slide|line)\[(?:[^"\]]|"[^"]*")+\](?:\.[\w-]+|\["[^"]+"\]|\[\d+\])*|\b[A-Za-z_][\w-]*(?:\.[A-Za-z_][\w-]*)*\[(?:\d+|@?[\w-]+="[^"]*")\](?:\.[\w-]+|\["[^"]+"\]|\[\d+\])*)"#,
        )
        .unwrap()
    });
    let mut out = Vec::new();
    for m in re.find_iter(prompt) {
        let mut s = m.as_str();
        while s.ends_with(['.', ',', ';', '?', '!', ')']) {
            s = &s[..s.len() - 1];
        }
        if let Some(addr) = DataspaceAddress::parse(s) {
            out.push(addr);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Deterministic Trigger Classifier (Variant A: Question Guard + Intent Pill)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IntentOverride {
    #[default]
    Auto,
    Chat,
    Edit,
    Render,
    Web,
}

impl IntentOverride {
    pub fn cycle_next(self, has_ws_doc: bool, diffusion_enabled: bool, online_enabled: bool) -> Self {
        let mut seq = vec![Self::Auto, Self::Chat];
        if has_ws_doc {
            seq.push(Self::Edit);
        }
        if diffusion_enabled {
            seq.push(Self::Render);
        }
        if online_enabled {
            seq.push(Self::Web);
        }
        let pos = seq.iter().position(|&x| x == self).unwrap_or(0);
        seq[(pos + 1) % seq.len()]
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptIntent {
    Command { cmd: String, arg: String },
    Chat,
    WorkspaceEdit { target_file: Option<String> },
    ComfyRender { target_image: Option<String> },
    WebSearch,
}

impl PromptIntent {
    /// Compact label for the Live Pre-Send Intent Pill beside the Send button.
    pub fn pill_label(&self, forced: bool) -> String {
        let lock = if forced { " (locked)" } else { "" };
        match self {
            Self::Command { cmd, .. } => format!("⌘ {cmd}"),
            Self::Chat => format!("▸ Chat{lock}"),
            Self::WorkspaceEdit { target_file } => match target_file.as_deref() {
                Some(f) => format!("✎ Edit {f}{lock}"),
                None => format!("✎ Edit Doc{lock}"),
            },
            Self::ComfyRender { target_image } => match target_image.as_deref() {
                Some(img) => format!("◈ Re-render {img}{lock}"),
                None => format!("◈ Render{lock}"),
            },
            Self::WebSearch => format!("⊕ Web Search{lock}"),
        }
    }
}

/// Strict Question Guard: brainstorming/explanatory questions NEVER auto-arm file writes or renders!
pub fn is_question_prompt(prompt: &str) -> bool {
    let trimmed = prompt.trim();
    if trimmed.is_empty() || trimmed.starts_with('/') {
        return false;
    }
    if trimmed.ends_with('?') {
        return true;
    }
    let low = trimmed.to_ascii_lowercase();
    for prefix in [
        "how ",
        "how's ",
        "why ",
        "what ",
        "what's ",
        "when ",
        "where ",
        "who ",
        "which ",
        "should i ",
        "should we ",
        "would you ",
        "could we ",
        "can you explain",
        "tell me about",
        "explain ",
        "describe ",
        "what if ",
    ] {
        if low.starts_with(prefix) {
            return true;
        }
    }
    false
}

/// Detects explicit natural-language web-search requests (e.g. `"do a web search for..."`,
/// `"search the web for..."`, `"look up ... online"`, `"search online for..."`) so the FSM
/// can route them cleanly to `PromptIntent::WebSearch` when Search is enabled and suppress
/// image-prompt rewriting on all turns asking for web research.
pub fn detect_natural_web_search_intent(prompt: &str) -> bool {
    static WEB_SEARCH_RE: OnceLock<Regex> = OnceLock::new();
    let trimmed = prompt.trim();
    if trimmed.is_empty() || trimmed.starts_with('/') {
        return false;
    }
    let re = WEB_SEARCH_RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b(?:(?:do|run|perform|make)\s+(?:a\s+)?web\s*search|web\s*search(?:\s+for|\s*:)?|search\s+(?:the\s+)?(?:web|internet|online)\b|look\s+(?:this\s+|that\s+|it\s+)?up\s+online\b|look\s+up\s+.{1,60}\s+online\b|check\s+online\s+for\b|browse\s+the\s+web\b|search\s+google\b|google\s+(?:for|this|that)\b)",
        )
        .unwrap()
    });
    re.is_match(trimmed)
}

/// Detects when a conversational turn is genuinely about drafting or refining an image prompt
/// (so Diffusion skills like `moss` / `qwen-image` / `comfyui` and `active_comfy_prompt` are
/// injected ONLY when relevant, never hijacking ordinary chat, web searches, or document edits).
pub fn detect_image_prompt_context_intent(prompt: &str, has_active_prompt: bool) -> bool {
    static EXPLICIT_IMAGE_PROMPT_RE: OnceLock<Regex> = OnceLock::new();
    static FOLLOWUP_VISUAL_RE: OnceLock<Regex> = OnceLock::new();
    static NON_VISUAL_IDIOM_RE: OnceLock<Regex> = OnceLock::new();

    let trimmed = prompt.trim();
    if trimmed.is_empty()
        || detect_natural_web_search_intent(trimmed)
        || crate::router::is_non_visual_false_positive_phrase(trimmed)
    {
        return false;
    }
    let non_visual_re = NON_VISUAL_IDIOM_RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b(?:draw\s+up\b|paint\s+(?:me\s+)?a\s+(?:mental\s+)?picture\s+(?:in\s+words\s+)?of\s+(?:how|what|why|daily|life)\b|(?:draw|sketch|paint|render)\b.{0,50}\b(?:comparison|parallel|conclusion|distinction|architecture|schema|outline|roadmap|database|markdown|html|json|yaml|toml|xml|csv|table|flowchart|mermaid|code|function|component|template)\b)",
        )
        .unwrap()
    });
    if non_visual_re.is_match(trimmed) {
        return false;
    }
    let explicit_re = EXPLICIT_IMAGE_PROMPT_RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b(?:image\s+prompt|photo\s+prompt|diffusion\s+prompt|negative\s+prompt|prompt\s+card|comfy(?:ui)?|(?:write|draft|craft|refine|enhance|improve|rewrite|tweak|adjust)\s+(?:an?\s+|the\s+|this\s+|that\s+|my\s+)?(?:image\s+|visual\s+|photo\s+)?prompt|aspect\s+ratio|same\s+seed|re-?roll|upscale|inpaint|controlnet|lora|comfy\s+workflow|generate\s+(?:an?\s+)?(?:image|picture|photo|illustration)|draw\s+|paint\s+|render\s+)\b",
        )
        .unwrap()
    });
    if explicit_re.is_match(trimmed) {
        return true;
    }
    if has_active_prompt {
        let followup_re = FOLLOWUP_VISUAL_RE.get_or_init(|| {
            Regex::new(
                r"(?i)\b(?:(?:the|this|that)\s+(?:image|picture|photo|render|illustration|shot|scene|artwork|portrait|lighting|background|foreground|composition|camera|framing|palette|style)|make\s+(?:it|the\s+scene|the\s+lighting)\s+(?:more|less|brighter|darker|warmer|cooler|wider|closer|cinematic|moodier)|(?:wider|closer|close-?up|aerial|low-angle|overhead)\s+shot|zoom\s+(?:in|out)|change\s+(?:the\s+)?(?:background|lighting|outfit|pose|hair|colors?|weather|time\s+of\s+day|style|lens))\b",
            )
            .unwrap()
        });
        if followup_re.is_match(trimmed) {
            return true;
        }
    }
    false
}

/// Classifies a prompt deterministically in strict priority order:
/// 1. Explicit `/command`
/// 2. User Intent Pill override (`IntentOverride != Auto`)
/// 3. Strict Question Guard -> `Chat`
/// 4. Canonical `DataspaceAddress` + action verb -> `WorkspaceEdit`
/// 5. Tight write / ComfyUI intent (respecting active toggles & read-only guards)
/// 6. Fallback -> `Chat`
#[allow(clippy::too_many_arguments)]
pub fn classify_prompt_intent(
    prompt: &str,
    override_mode: IntentOverride,
    doc_col_open: bool,
    active_doc: Option<&str>,
    workspace_files: &[WorkspaceFileEntry],
    diffusion_enabled: bool,
    online_enabled: bool,
    known_comfy_images: &[String],
) -> PromptIntent {
    let trimmed = prompt.trim();
    if trimmed.is_empty() {
        return match override_mode {
            IntentOverride::Edit => PromptIntent::WorkspaceEdit {
                target_file: active_doc.map(ToString::to_string),
            },
            IntentOverride::Render if diffusion_enabled => {
                PromptIntent::ComfyRender { target_image: None }
            }
            IntentOverride::Web if online_enabled => PromptIntent::WebSearch,
            _ => PromptIntent::Chat,
        };
    }

    // 1. Explicit `/command` ALWAYS wins deterministically
    if let Some((spec, arg)) = parse_slash_command(trimmed) {
        return PromptIntent::Command {
            cmd: spec.cmd.to_string(),
            arg,
        };
    }

    // Resolve mentioned or addressed file if any
    let addrs = extract_dataspace_addresses(trimmed);
    let addr_file = addrs.iter().find_map(|a| a.file.clone());
    let mentioned_file = addr_file.or_else(|| find_mentioned_workspace_file(trimmed, workspace_files));
    let has_mentioned_file = mentioned_file.is_some();
    let target_file = mentioned_file.or_else(|| active_doc.map(ToString::to_string));
    let target_is_readonly = target_file
        .as_deref()
        .is_some_and(|f| is_readonly_doc_path(Path::new(f)));

    // 2. Explicit user Intent Pill override
    match override_mode {
        IntentOverride::Chat => return PromptIntent::Chat,
        IntentOverride::Edit => {
            return PromptIntent::WorkspaceEdit { target_file };
        }
        IntentOverride::Render if diffusion_enabled => {
            return PromptIntent::ComfyRender { target_image: None };
        }
        IntentOverride::Web if online_enabled => {
            return PromptIntent::WebSearch;
        }
        _ => {}
    }

    // 2b. Natural-language Web Search intent when the session Search toggle is ON
    // (checked before Question Guard so "can you search the web for X?" still routes to WebSearch)
    if online_enabled && detect_natural_web_search_intent(trimmed) {
        return PromptIntent::WebSearch;
    }

    // 3. Strict Question Guard — questions NEVER auto-trigger writes or renders!
    if is_question_prompt(trimmed) {
        return PromptIntent::Chat;
    }

    // 4. Explicit image asset prompt update when Diffusion is ON
    if diffusion_enabled
        && let Some((img, _)) = parse_image_prompt_update(trimmed, known_comfy_images)
    {
        return PromptIntent::ComfyRender {
            target_image: Some(img),
        };
    }

    // 5. Canonical `DataspaceAddress` + action verb -> High-confidence WorkspaceEdit
    static ACTION_VERB_RE: OnceLock<Regex> = OnceLock::new();
    let verb_re = ACTION_VERB_RE.get_or_init(|| {
        Regex::new(r"(?i)\b(update|edit|change|set|replace|rename|remove|delete|insert|add|fix|adjust|bump|increase|decrease|rewrite|clear|sort)\b").unwrap()
    });
    if !addrs.is_empty() && !target_is_readonly && verb_re.is_match(trimmed) {
        return PromptIntent::WorkspaceEdit { target_file };
    }

    // 5b. Leading natural ComfyUI render intent (`render ...`, `draw ...`) wins over implicit
    // Workspace write heuristics when Diffusion is ON and no workspace file/address was named!
    if diffusion_enabled
        && !has_mentioned_file
        && addrs.is_empty()
        && detect_natural_render_intent(trimmed)
    {
        return PromptIntent::ComfyRender { target_image: None };
    }

    // 6. Tight Workspace write intent (blocked on read-only PDF/HTML/PPTX/ODP unless creating another file)
    let write_armed = detect_workspace_write_intent(
        trimmed,
        doc_col_open,
        target_file.as_deref(),
    );
    if write_armed && (!target_is_readonly || trimmed.to_ascii_lowercase().contains("create ")) {
        return PromptIntent::WorkspaceEdit { target_file };
    }

    // 7. Natural ComfyUI render intent when Diffusion is ON
    if diffusion_enabled && detect_natural_render_intent(trimmed) {
        return PromptIntent::ComfyRender { target_image: None };
    }

    PromptIntent::Chat
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_formats_unified_dataspace_addresses_and_escaping() {
        // 1. Multi-level Excel address with :: boundary
        let a1 = DataspaceAddress::parse("budget.xlsx::Projections.row[2].revenue").unwrap();
        assert_eq!(a1.file.as_deref(), Some("budget.xlsx"));
        assert_eq!(
            a1.format_canonical(),
            "budget.xlsx::Projections.row[2].revenue"
        );
        assert_eq!(a1.to_table_query(), "Projections!row 2/revenue");

        // 2. Special characters (slashes, spaces, symbols) bracket-quoted without / ambiguity
        let a2 = DataspaceAddress::parse(
            r#"q1.xlsx::["Q1 / Q2 Budget"].column["Revenue ($)"]"#,
        )
        .unwrap();
        assert_eq!(a2.file.as_deref(), Some("q1.xlsx"));
        assert_eq!(
            a2.format_canonical(),
            r#"q1.xlsx::["Q1 / Q2 Budget"].column["Revenue ($)"]"#
        );
        assert_eq!(a2.to_table_query(), "Q1 / Q2 Budget!column Revenue ($)");

        // 3. XML attribute addressing without leading `/`
        let a3 = DataspaceAddress::parse(r#"order.xml::order.customer[id="CUST-88"].name"#).unwrap();
        assert_eq!(
            a3.to_structured_query(true),
            r#"/order/customer[@id="CUST-88"]/name"#
        );

        // 4. Markdown section, Slide deck, PDF page, and Line range
        let a4 = DataspaceAddress::parse("chapters/01.md::section[opening]").unwrap();
        assert_eq!(a4.file.as_deref(), Some("chapters/01.md"));
        assert_eq!(a4.to_section_query(), "#opening");

        let a5 = DataspaceAddress::parse("investor_deck.pptx::slide[2]").unwrap();
        assert_eq!(a5.to_page_or_slide_query(), "2");

        let a6 = DataspaceAddress::parse("L12..L28").unwrap();
        assert_eq!(a6.to_structured_query(false), "L12..L28");

        // 5. Escaping helper for autopredict
        assert_eq!(format_dataspace_ident("Projections"), "Projections");
        assert_eq!(
            format_dataspace_ident("Q1 / Q2 Budget"),
            "[\"Q1 / Q2 Budget\"]"
        );
        assert_eq!(
            join_dataspace_segment("Projections", "Revenue ($)"),
            "Projections[\"Revenue ($)\"]"
        );
    }

    #[test]
    fn trigger_classifier_enforces_question_guard_canonical_addresses_and_overrides() {
        let files = vec![
            WorkspaceFileEntry {
                rel: "budget.csv".into(),
                size_bytes: 200,
                est_tokens: 50,
            },
            WorkspaceFileEntry {
                rel: "investor_deck.pptx".into(),
                size_bytes: 5000,
                est_tokens: 1200,
            },
        ];

        // 1. Question Guard blocks accidental file-write arming during brainstorming!
        assert_eq!(
            classify_prompt_intent(
                "How should we update our revenue projections?",
                IntentOverride::Auto,
                true,
                Some("budget.csv"),
                &files,
                false,
                false,
                &[],
            ),
            PromptIntent::Chat
        );
        assert_eq!(
            classify_prompt_intent(
                "Can you explain why row 2 revenue changed",
                IntentOverride::Auto,
                true,
                Some("budget.csv"),
                &files,
                false,
                false,
                &[],
            ),
            PromptIntent::Chat
        );

        // 2. Canonical :: address + action verb deterministically arms WorkspaceEdit!
        assert_eq!(
            classify_prompt_intent(
                "Set budget.csv::Sheet1.cell[B2] to 55000",
                IntentOverride::Auto,
                true,
                Some("investor_deck.pptx"),
                &files,
                false,
                false,
                &[],
            ),
            PromptIntent::WorkspaceEdit {
                target_file: Some("budget.csv".into())
            }
        );

        // 3. Read-only active file does NOT falsely arm WorkspaceEdit
        assert_eq!(
            classify_prompt_intent(
                "Tighten slide 2 bullet points",
                IntentOverride::Auto,
                true,
                Some("investor_deck.pptx"),
                &files,
                false,
                false,
                &[],
            ),
            PromptIntent::Chat
        );

        // 4. Explicit Intent Pill override forces Chat even on imperative phrasing
        assert_eq!(
            classify_prompt_intent(
                "Update budget.csv::Sheet1.cell[B2] to 55000",
                IntentOverride::Chat,
                true,
                Some("budget.csv"),
                &files,
                false,
                false,
                &[],
            ),
            PromptIntent::Chat
        );

        // 5. Explicit `/go` command always classifies as Command
        assert_eq!(
            classify_prompt_intent(
                "/go budget.csv::Sheet1.row[2]",
                IntentOverride::Auto,
                true,
                Some("budget.csv"),
                &files,
                false,
                false,
                &[],
            ),
            PromptIntent::Command {
                cmd: "/go".into(),
                arg: "budget.csv::Sheet1.row[2]".into(),
            }
        );

        // 6. Natural-language Web Search intent when Search is ON (including questions!)
        //    never gets hijacked by Diffusion, and falls back to Chat when Search is OFF.
        assert!(detect_natural_web_search_intent("Do a web search for Rust 1.85 release notes"));
        assert!(detect_natural_web_search_intent("Can you search the web for ComfyUI flux?"));
        assert!(!detect_natural_web_search_intent("Draw a sunset over a misty mountain lake"));
        assert_eq!(
            classify_prompt_intent(
                "Can you do a web search for the latest ComfyUI nodes?",
                IntentOverride::Auto,
                false,
                None,
                &[],
                true,
                true,
                &[],
            ),
            PromptIntent::WebSearch
        );
        assert_eq!(
            classify_prompt_intent(
                "Do a web search for Rust release notes",
                IntentOverride::Auto,
                false,
                None,
                &[],
                true,
                false,
                &[],
            ),
            PromptIntent::Chat
        );

        // 7. Image prompt context detector stays false for ordinary chat & web searches,
        //    and activates for explicit image prompt / visual refinement requests.
        assert!(!detect_image_prompt_context_intent("Do a web search for weather in Austin", true));
        assert!(!detect_image_prompt_context_intent("Explain how SQLite FTS5 works", true));
        assert!(detect_image_prompt_context_intent("Refine the image prompt for moody rim lighting", false));
        assert!(detect_image_prompt_context_intent("Make the lighting warmer and change the background", true));
        assert!(!detect_image_prompt_context_intent("Make the lighting warmer", false));
    }

    #[test]
    fn dataspace_v2_parses_para_sent_and_range_addresses() {
        assert_eq!(parse_one_based_range("2"), Some((2, 2)));
        assert_eq!(parse_one_based_range("2..5"), Some((2, 5)));
        assert_eq!(parse_one_based_range("5..=2"), Some((2, 5)));
        assert_eq!(parse_one_based_range("0"), None);

        // Strictly full-word canonical axes (`paragraph`, `sentence`, `word`, `column`)
        let a = DataspaceAddress::parse("chapters/01.md::section[opening].paragraph[2].sentence[1].word[3]").unwrap();
        assert_eq!(a.file.as_deref(), Some("chapters/01.md"));
        assert_eq!(
            a.format_canonical(),
            "chapters/01.md::section[opening].paragraph[2].sentence[1].word[3]"
        );
        let pq = a.to_markdown_prose_query();
        assert_eq!(pq.section.as_deref(), Some("#opening"));
        assert_eq!(pq.para_range, Some((2, 2)));
        assert_eq!(pq.sent_range, Some((1, 1)));
        assert_eq!(pq.word_range, Some((3, 3)));

        let r = DataspaceAddress::parse("notes.md::paragraph[1..3]").unwrap();
        assert_eq!(r.format_canonical(), "notes.md::paragraph[1..3]");
        let pq_r = r.to_markdown_prose_query();
        assert_eq!(pq_r.section, None);
        assert_eq!(pq_r.para_range, Some((1, 3)));
        assert_eq!(pq_r.sent_range, None);

        let tr = DataspaceAddress::parse("budget.csv::row[2..5]").unwrap();
        assert_eq!(tr.format_canonical(), "budget.csv::row[2..5]");
        assert_eq!(tr.to_table_query(), "row 2..5");

        let tc = DataspaceAddress::parse("budget.xlsx::Projections.column[1..3]").unwrap();
        assert_eq!(tc.format_canonical(), "budget.xlsx::Projections.column[1..3]");
        assert_eq!(tc.to_table_query(), "Projections!column 1..3");
    }
}
