use std::collections::HashMap;
use std::io::Cursor;
use std::path::Path;
use std::sync::OnceLock;
use std::time::Instant;

use anyhow::{Result, anyhow};
use quick_xml::events::Event;
use quick_xml::{Reader as XmlReader, Writer as XmlWriter};
use regex::Regex;
use serde::{Deserialize, Serialize};
use yaml_rust2::{YamlEmitter, YamlLoader};

use crate::workspace::{DiffSummary, unified_diff};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StructuredFormat {
    Json,
    Yaml,
    Toml,
    Xml,
}

impl StructuredFormat {
    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "json" => Some(Self::Json),
            "yaml" | "yml" => Some(Self::Yaml),
            "toml" => Some(Self::Toml),
            "xml" => Some(Self::Xml),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Json => "JSON",
            Self::Yaml => "YAML",
            Self::Toml => "TOML",
            Self::Xml => "XML",
        }
    }

    pub fn fence_lang(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::Yaml => "yaml",
            Self::Toml => "toml",
            Self::Xml => "xml",
        }
    }
}

pub fn is_structured_path(path: &Path) -> bool {
    StructuredFormat::from_path(path).is_some()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NodeKind {
    Object,
    Array,
    Element,
    Section,
    Scalar,
}

impl NodeKind {
    pub fn badge(self) -> &'static str {
        match self {
            Self::Object => "{}",
            Self::Array => "[]",
            Self::Element => "<>",
            Self::Section => "[]",
            Self::Scalar => "•",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructuralNode {
    pub path: String,
    pub alt_path: Option<String>,
    pub key: String,
    pub kind: NodeKind,
    pub depth: usize,
    /// Full entry byte span (for JSON object properties includes `"key": `, for XML/YAML/TOML equals full node span).
    pub entry_start: usize,
    /// Value byte span (for JSON object properties starts at the value token; for others equals `entry_start`).
    pub value_start: usize,
    pub byte_end: usize,
    pub line_start: usize,
    pub line_end: usize,
    pub col_start: usize,
    pub preview: String,
}

impl StructuralNode {
    pub fn line_span_label(&self) -> String {
        if self.line_start == self.line_end {
            format!("L{}", self.line_start)
        } else {
            format!("L{}–L{}", self.line_start, self.line_end)
        }
    }

    pub fn picker_label(&self) -> String {
        let span = self.line_span_label();
        if self.preview.is_empty() {
            format!("{}  ({span})", self.path)
        } else {
            format!("{}  ({span} • {})", self.path, self.preview)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StructuredValidation {
    Valid {
        nodes: usize,
        max_depth: usize,
        lines: usize,
    },
    Invalid {
        line: usize,
        col: usize,
        message: String,
    },
}

impl StructuredValidation {
    pub fn is_valid(&self) -> bool {
        matches!(self, Self::Valid { .. })
    }

    pub fn badge(&self, format: StructuredFormat) -> String {
        match self {
            Self::Valid { .. } => format!("Valid {} ✓", format.label()),
            Self::Invalid { line, col, .. } => {
                format!("{} error at L{line}:{col}", format.label())
            }
        }
    }

    pub fn error_line(&self) -> Option<usize> {
        match self {
            Self::Invalid { line, .. } => Some(*line),
            Self::Valid { .. } => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LineIndex {
    line_starts: Vec<usize>,
    total_len: usize,
}

impl LineIndex {
    pub fn new(text: &str) -> Self {
        let mut starts = Vec::with_capacity(text.len() / 32 + 2);
        starts.push(0);
        for (i, b) in text.bytes().enumerate() {
            if b == b'\n' && i + 1 <= text.len() {
                starts.push(i + 1);
            }
        }
        Self {
            line_starts: starts,
            total_len: text.len(),
        }
    }

    pub fn line_count(&self) -> usize {
        if self.total_len == 0 {
            0
        } else {
            self.line_starts.len()
        }
    }

    /// Converts a UTF-8 byte offset to 1-based `(line, col)`.
    pub fn byte_to_line_col(&self, byte_offset: usize) -> (usize, usize) {
        let clamped = byte_offset.min(self.total_len);
        let idx = match self.line_starts.binary_search(&clamped) {
            Ok(i) => i,
            Err(ins) => ins.saturating_sub(1),
        };
        let line_start = self.line_starts.get(idx).copied().unwrap_or(0);
        (idx + 1, clamped.saturating_sub(line_start) + 1)
    }

    /// Returns exact byte range `(start, end)` covering 1-based inclusive `[line_start..=line_end]`.
    pub fn line_range_to_bytes(&self, line_start: usize, line_end: usize) -> Option<(usize, usize)> {
        if self.line_starts.is_empty() || line_start == 0 || line_end < line_start {
            return None;
        }
        let s_idx = (line_start - 1).min(self.line_starts.len() - 1);
        let e_idx = (line_end - 1).min(self.line_starts.len() - 1);
        let start = self.line_starts[s_idx];
        let end = if e_idx + 1 < self.line_starts.len() {
            self.line_starts[e_idx + 1]
        } else {
            self.total_len
        };
        Some((start, end))
    }
}

#[derive(Debug, Clone)]
pub struct LoadedStructuredDoc {
    pub rel_path: String,
    pub format: StructuredFormat,
    pub raw: String,
    pub line_index: LineIndex,
    pub validation: StructuredValidation,
    pub nodes: Vec<StructuralNode>,
    pub parse_ms: f32,
}

impl LoadedStructuredDoc {
    /// Returns the deepest (most specific) indexed structural node covering a 1-based line number.
    pub fn innermost_node_at_line(&self, line_1based: usize) -> Option<usize> {
        let mut best: Option<(usize, usize, usize)> = None; // (idx, depth, span_len)
        for (i, n) in self.nodes.iter().enumerate() {
            if line_1based >= n.line_start && line_1based <= n.line_end {
                let span = n.line_end.saturating_sub(n.line_start);
                let better = match best {
                    None => true,
                    Some((_, bd, bs)) => n.depth > bd || (n.depth == bd && span < bs),
                };
                if better {
                    best = Some((i, n.depth, span));
                }
            }
        }
        best.map(|(i, _, _)| i)
    }

    /// Resolves a path, canonical Phase 15 address (`file::...`, XML dot/attr paths, `L42`),
    /// XPath, XML tag (`<shipping>`), or bare key name to an indexed node.
    pub fn find_node_by_target(&self, raw_target: &str) -> Option<&StructuralNode> {
        let stripped_anchor = crate::dataspace::strip_file_anchor(raw_target);
        let pre = stripped_anchor
            .trim()
            .trim_matches('`')
            .trim_matches('"')
            .trim_matches('\'')
            .trim_end_matches('/')
            .trim();
        if pre.is_empty() {
            return None;
        }
        // Strip leading `/` before `<tag>` so both `<shipping>` and `/<shipping>` resolve cleanly!
        let cleaned = if let Some(after_slash) = pre.strip_prefix('/')
            && after_slash.starts_with('<')
            && after_slash.ends_with('>')
        {
            after_slash
                .trim_start_matches('<')
                .trim_end_matches('>')
                .trim()
        } else {
            pre.trim_start_matches('<').trim_end_matches('>').trim()
        };
        if cleaned.is_empty() {
            return None;
        }
        // Line-number resolution (`L15`, `line[15]`) -> innermost node covering that line
        if let Some(line_num) = parse_target_line_num(cleaned) {
            return self
                .innermost_node_at_line(line_num)
                .and_then(|i| self.nodes.get(i));
        }
        // If this is XML and the caller passed a canonical Phase 15 dot/attr path
        // (e.g. `order.customer[id="CUST-81"].name`, `order.items.item[2].title`),
        // translate it to canonical XPath too.
        let xml_translated = if self.format == StructuredFormat::Xml && !cleaned.starts_with('/') {
            crate::dataspace::DataspaceAddress::parse(cleaned)
                .filter(|a| !a.segments.is_empty())
                .map(|a| a.to_structured_query(true))
                .filter(|q| !q.is_empty() && q != cleaned)
        } else {
            None
        };
        let lookup_key = xml_translated.as_deref().unwrap_or(cleaned);
        let low = lookup_key.to_ascii_lowercase();

        // 1. Exact path or alt_path match (case-sensitive, then case-insensitive)
        if let Some(n) = self.nodes.iter().find(|n| {
            n.path == lookup_key
                || n.alt_path.as_deref() == Some(lookup_key)
                || n.path == cleaned
                || n.alt_path.as_deref() == Some(cleaned)
        }) {
            return Some(n);
        }
        if let Some(n) = self.nodes.iter().find(|n| {
            n.path.eq_ignore_ascii_case(lookup_key)
                || n.alt_path
                    .as_deref()
                    .is_some_and(|a| a.eq_ignore_ascii_case(lookup_key))
                || n.path.eq_ignore_ascii_case(cleaned)
                || n.alt_path
                    .as_deref()
                    .is_some_and(|a| a.eq_ignore_ascii_case(cleaned))
        }) {
            return Some(n);
        }
        // Normalize single quotes to double quotes in XPath predicates (e.g. `[@id='CUST-88']`)
        if lookup_key.contains('\'') || cleaned.contains('\'') {
            let norm_q = lookup_key.replace('\'', "\"");
            if let Some(n) = self.nodes.iter().find(|n| {
                n.path.eq_ignore_ascii_case(&norm_q)
                    || n.alt_path
                        .as_deref()
                        .is_some_and(|a| a.eq_ignore_ascii_case(&norm_q))
            }) {
                return Some(n);
            }
        }

        // 1.5. Flexible segment-by-segment XML XPath match: allows mixing plain tags, `[1]`
        // first-child indices, and `[@attr="val"]` predicates across ancestors
        // (e.g. `/order/customer[@id="CUST-81"]/name` matches node with path `/order/customer/name`
        // and alt_path `/order[@id="ORD-402"]/customer[@id="CUST-81"]/name`, and `item[1]` == `item`).
        if self.format == StructuredFormat::Xml {
            let norm_lookup = lookup_key.replace('\'', "\"");
            let q_segs: Vec<&str> = norm_lookup
                .trim_start_matches('/')
                .split('/')
                .filter(|s| !s.is_empty())
                .collect();
            if !q_segs.is_empty() {
                let seg_eq = |a: &str, b: &str| -> bool {
                    let a_norm = a.strip_suffix("[1]").unwrap_or(a);
                    let b_norm = b.strip_suffix("[1]").unwrap_or(b);
                    a_norm.eq_ignore_ascii_case(b_norm)
                };
                if let Some(n) = self.nodes.iter().find(|n| {
                    let p_segs: Vec<&str> = n
                        .path
                        .trim_start_matches('/')
                        .split('/')
                        .filter(|s| !s.is_empty())
                        .collect();
                    if p_segs.len() != q_segs.len() {
                        return false;
                    }
                    let alt_segs: Option<Vec<&str>> = n.alt_path.as_deref().map(|ap| {
                        ap.trim_start_matches('/')
                            .split('/')
                            .filter(|s| !s.is_empty())
                            .collect()
                    });
                    q_segs.iter().enumerate().all(|(i, qs)| {
                        seg_eq(qs, p_segs[i])
                            || alt_segs
                                .as_ref()
                                .and_then(|asg| asg.get(i))
                                .is_some_and(|as_| seg_eq(qs, as_))
                    })
                }) {
                    return Some(n);
                }
            }
        }

        // 2. Suffix path match (e.g. "tiers[1].annual" matches "pricing.tiers[1].annual", "item/price" matches "/catalog/item/price")
        if let Some(n) = self.nodes.iter().find(|n| {
            let pl = n.path.to_ascii_lowercase();
            pl.ends_with(&format!(".{low}")) || pl.ends_with(&format!("/{low}"))
        }) {
            return Some(n);
        }

        // 3. Exact leaf key / XML tag match (also stripping inline XML attributes like `customer id="CUST-88"`)
        let tag_key = cleaned.split_whitespace().next().unwrap_or(cleaned);
        let mut key_hits: Vec<&StructuralNode> = self
            .nodes
            .iter()
            .filter(|n| n.key.eq_ignore_ascii_case(tag_key))
            .collect();
        key_hits.sort_by_key(|n| (matches!(n.kind, NodeKind::Scalar), n.depth, n.line_start));
        key_hits.into_iter().next()
    }
}

fn parse_target_line_num(s: &str) -> Option<usize> {
    let t = s.trim();
    if let Some(rest) = t.strip_prefix('L').or_else(|| t.strip_prefix('l'))
        && !rest.is_empty()
        && rest.bytes().all(|b| b.is_ascii_digit())
    {
        return rest.parse::<usize>().ok().filter(|&n| n >= 1);
    }
    let low = t.to_ascii_lowercase();
    if let Some(inner) = low.strip_prefix("line[").and_then(|r| r.strip_suffix(']')) {
        return inner.trim().parse::<usize>().ok().filter(|&n| n >= 1);
    }
    None
}

/// Parses, validates, and builds a `<1 ms` Structural Address Index for JSON, YAML, TOML, or XML.
pub fn analyze_structured_doc(
    rel_path: &str,
    raw: &str,
    format: StructuredFormat,
) -> LoadedStructuredDoc {
    let t0 = Instant::now();
    let line_index = LineIndex::new(raw);

    let nodes = match format {
        StructuredFormat::Json => scan_json_nodes(raw, &line_index),
        StructuredFormat::Xml => scan_xml_nodes(raw, &line_index),
        StructuredFormat::Yaml => scan_yaml_nodes(raw, &line_index),
        StructuredFormat::Toml => scan_toml_nodes(raw, &line_index),
    };

    let max_depth = nodes.iter().map(|n| n.depth).max().unwrap_or(0);
    let validation = validate_structured(raw, format, &line_index, nodes.len(), max_depth);

    LoadedStructuredDoc {
        rel_path: rel_path.to_string(),
        format,
        raw: raw.to_string(),
        line_index,
        validation,
        nodes,
        parse_ms: t0.elapsed().as_secs_f32() * 1000.0,
    }
}

fn validate_structured(
    raw: &str,
    format: StructuredFormat,
    line_index: &LineIndex,
    nodes: usize,
    max_depth: usize,
) -> StructuredValidation {
    let lines = line_index.line_count();
    if raw.trim().is_empty() {
        return StructuredValidation::Valid {
            nodes: 0,
            max_depth: 0,
            lines,
        };
    }

    match format {
        StructuredFormat::Json => match serde_json::from_str::<serde_json::Value>(raw) {
            Ok(_) => StructuredValidation::Valid {
                nodes,
                max_depth,
                lines,
            },
            Err(err) => StructuredValidation::Invalid {
                line: err.line().max(1),
                col: err.column().max(1),
                message: err.to_string(),
            },
        },
        StructuredFormat::Toml => match toml::from_str::<toml::Value>(raw) {
            Ok(_) => StructuredValidation::Valid {
                nodes,
                max_depth,
                lines,
            },
            Err(err) => {
                let (line, col) = err
                    .span()
                    .map(|sp| line_index.byte_to_line_col(sp.start))
                    .unwrap_or((1, 1));
                StructuredValidation::Invalid {
                    line,
                    col,
                    message: err.message().to_string(),
                }
            }
        },
        StructuredFormat::Yaml => match YamlLoader::load_from_str(raw) {
            Ok(_) => StructuredValidation::Valid {
                nodes,
                max_depth,
                lines,
            },
            Err(err) => {
                let m = err.marker();
                StructuredValidation::Invalid {
                    line: m.line().max(1),
                    col: m.col() + 1,
                    message: err.info().to_string(),
                }
            }
        },
        StructuredFormat::Xml => {
            let mut reader = XmlReader::from_str(raw);
            reader.config_mut().trim_text(false);
            let mut buf = Vec::new();
            let mut root_elements = 0usize;
            loop {
                match reader.read_event_into(&mut buf) {
                    Ok(Event::Start(_)) | Ok(Event::Empty(_)) => {
                        root_elements += 1;
                    }
                    Ok(Event::Eof) => break,
                    Err(err) => {
                        let pos = reader.error_position() as usize;
                        let (line, col) = line_index.byte_to_line_col(pos);
                        return StructuredValidation::Invalid {
                            line,
                            col,
                            message: err.to_string(),
                        };
                    }
                    _ => {}
                }
                buf.clear();
            }
            if root_elements == 0 {
                return StructuredValidation::Invalid {
                    line: 1,
                    col: 1,
                    message: "XML document contains no elements".to_string(),
                };
            }
            StructuredValidation::Valid {
                nodes,
                max_depth,
                lines,
            }
        }
    }
}

/// Pretty-formats a valid JSON, TOML, XML, or YAML document cleanly.
pub fn format_structured_document(raw: &str, format: StructuredFormat) -> Result<String> {
    match format {
        StructuredFormat::Json => {
            let val: serde_json::Value = serde_json::from_str(raw)
                .map_err(|e| anyhow!("JSON syntax error at L{}:{}: {e}", e.line(), e.column()))?;
            let mut out = serde_json::to_string_pretty(&val)?;
            out.push('\n');
            Ok(out)
        }
        StructuredFormat::Toml => {
            let val: toml::Value =
                toml::from_str(raw).map_err(|e| anyhow!("TOML syntax error: {}", e.message()))?;
            let mut out = toml::to_string_pretty(&val)?;
            if !out.ends_with('\n') {
                out.push('\n');
            }
            Ok(out)
        }
        StructuredFormat::Yaml => {
            let docs = YamlLoader::load_from_str(raw).map_err(|e| {
                anyhow!(
                    "YAML syntax error at L{}:{}: {}",
                    e.marker().line(),
                    e.marker().col() + 1,
                    e.info()
                )
            })?;
            let mut out = String::new();
            for (idx, doc) in docs.iter().enumerate() {
                if idx > 0 {
                    out.push_str("\n---\n");
                }
                let mut buf = String::new();
                let mut emitter = YamlEmitter::new(&mut buf);
                emitter.dump(doc)?;
                let stripped = buf.strip_prefix("---\n").unwrap_or(&buf);
                out.push_str(stripped);
            }
            if !out.ends_with('\n') {
                out.push('\n');
            }
            Ok(out)
        }
        StructuredFormat::Xml => {
            let mut reader = XmlReader::from_str(raw);
            reader.config_mut().trim_text(true);
            let mut writer = XmlWriter::new_with_indent(Cursor::new(Vec::new()), b' ', 2);
            let mut buf = Vec::new();
            loop {
                match reader.read_event_into(&mut buf) {
                    Ok(Event::Eof) => break,
                    Ok(ev) => {
                        writer.write_event(ev.into_owned())?;
                    }
                    Err(err) => {
                        let li = LineIndex::new(raw);
                        let (l, c) = li.byte_to_line_col(reader.error_position() as usize);
                        return Err(anyhow!("XML syntax error at L{l}:{c}: {err}"));
                    }
                }
                buf.clear();
            }
            let mut out = String::from_utf8(writer.into_inner().into_inner())?;
            if !out.ends_with('\n') {
                out.push('\n');
            }
            Ok(out)
        }
    }
}

// ---------------------------------------------------------------------------
// Fast <1ms Structural Index Scanners (JSON, XML, YAML, TOML)
// ---------------------------------------------------------------------------

struct JsonScanner<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    li: &'a LineIndex,
    nodes: Vec<StructuralNode>,
}

impl<'a> JsonScanner<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn scan_string(&mut self) -> Option<String> {
        if self.peek() != Some(b'"') {
            return None;
        }
        let start = self.pos;
        self.pos += 1;
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b'\\' => {
                    self.pos = (self.pos + 2).min(self.bytes.len());
                }
                b'"' => {
                    self.pos += 1;
                    let slice = &self.src[start..self.pos];
                    return serde_json::from_str::<String>(slice)
                        .ok()
                        .or_else(|| Some(slice.trim_matches('"').to_string()));
                }
                _ => self.pos += 1,
            }
        }
        None
    }

    fn scan_value(
        &mut self,
        path: &str,
        key: &str,
        depth: usize,
        entry_start: Option<usize>,
    ) -> Option<(NodeKind, usize, usize, String)> {
        self.skip_ws();
        let val_start = self.pos;
        let b = self.peek()?;
        match b {
            b'{' => {
                self.pos += 1;
                let node_idx = if !path.is_empty() && self.nodes.len() < 4000 {
                    let e_start = entry_start.unwrap_or(val_start);
                    let (ls, cs) = self.li.byte_to_line_col(e_start);
                    self.nodes.push(StructuralNode {
                        path: path.to_string(),
                        alt_path: None,
                        key: key.to_string(),
                        kind: NodeKind::Object,
                        depth,
                        entry_start: e_start,
                        value_start: val_start,
                        byte_end: val_start,
                        line_start: ls,
                        line_end: ls,
                        col_start: cs,
                        preview: String::new(),
                    });
                    Some(self.nodes.len() - 1)
                } else {
                    None
                };
                let mut child_count = 0usize;
                loop {
                    self.skip_ws();
                    if self.peek() == Some(b'}') {
                        self.pos += 1;
                        break;
                    }
                    let prop_start = self.pos;
                    let Some(k) = self.scan_string() else {
                        break;
                    };
                    self.skip_ws();
                    if self.peek() != Some(b':') {
                        break;
                    }
                    self.pos += 1;
                    let child_path = if path.is_empty() {
                        format_json_key_segment(&k, true)
                    } else {
                        format!("{path}{}", format_json_key_segment(&k, false))
                    };
                    let _ = self.scan_value(&child_path, &k, depth + 1, Some(prop_start));
                    child_count += 1;
                    self.skip_ws();
                    if self.peek() == Some(b',') {
                        self.pos += 1;
                    } else if self.peek() == Some(b'}') {
                        self.pos += 1;
                        break;
                    } else {
                        break;
                    }
                }
                let val_end = self.pos;
                let preview = format!("{{ {child_count} keys }}");
                if let Some(idx) = node_idx {
                    let (le, _) = self.li.byte_to_line_col(val_end.saturating_sub(1));
                    self.nodes[idx].byte_end = val_end;
                    self.nodes[idx].line_end = le.max(self.nodes[idx].line_start);
                    self.nodes[idx].preview = preview.clone();
                }
                Some((NodeKind::Object, val_start, val_end, preview))
            }
            b'[' => {
                self.pos += 1;
                let node_idx = if !path.is_empty() && self.nodes.len() < 4000 {
                    let e_start = entry_start.unwrap_or(val_start);
                    let (ls, cs) = self.li.byte_to_line_col(e_start);
                    self.nodes.push(StructuralNode {
                        path: path.to_string(),
                        alt_path: None,
                        key: key.to_string(),
                        kind: NodeKind::Array,
                        depth,
                        entry_start: e_start,
                        value_start: val_start,
                        byte_end: val_start,
                        line_start: ls,
                        line_end: ls,
                        col_start: cs,
                        preview: String::new(),
                    });
                    Some(self.nodes.len() - 1)
                } else {
                    None
                };
                let mut item_idx = 0usize;
                loop {
                    self.skip_ws();
                    if self.peek() == Some(b']') {
                        self.pos += 1;
                        break;
                    }
                    let elem_path = if path.is_empty() {
                        format!("[{item_idx}]")
                    } else {
                        format!("{path}[{item_idx}]")
                    };
                    let elem_key = format!("[{item_idx}]");
                    if self
                        .scan_value(&elem_path, &elem_key, depth + 1, None)
                        .is_none()
                    {
                        break;
                    }
                    item_idx += 1;
                    self.skip_ws();
                    if self.peek() == Some(b',') {
                        self.pos += 1;
                    } else if self.peek() == Some(b']') {
                        self.pos += 1;
                        break;
                    } else {
                        break;
                    }
                }
                let val_end = self.pos;
                let preview = format!("[ {item_idx} items ]");
                if let Some(idx) = node_idx {
                    let (le, _) = self.li.byte_to_line_col(val_end.saturating_sub(1));
                    self.nodes[idx].byte_end = val_end;
                    self.nodes[idx].line_end = le.max(self.nodes[idx].line_start);
                    self.nodes[idx].preview = preview.clone();
                }
                Some((NodeKind::Array, val_start, val_end, preview))
            }
            b'"' => {
                let s = self.scan_string()?;
                let val_end = self.pos;
                let preview = truncate_preview(&format!("\"{s}\""), 36);
                if !path.is_empty() && self.nodes.len() < 4000 {
                    let e_start = entry_start.unwrap_or(val_start);
                    let (ls, cs) = self.li.byte_to_line_col(e_start);
                    let (le, _) = self.li.byte_to_line_col(val_end.saturating_sub(1));
                    self.nodes.push(StructuralNode {
                        path: path.to_string(),
                        alt_path: None,
                        key: key.to_string(),
                        kind: NodeKind::Scalar,
                        depth,
                        entry_start: e_start,
                        value_start: val_start,
                        byte_end: val_end,
                        line_start: ls,
                        line_end: le.max(ls),
                        col_start: cs,
                        preview: preview.clone(),
                    });
                }
                Some((NodeKind::Scalar, val_start, val_end, preview))
            }
            _ => {
                while self.pos < self.bytes.len() {
                    let ch = self.bytes[self.pos];
                    if ch.is_ascii_whitespace() || matches!(ch, b',' | b'}' | b']') {
                        break;
                    }
                    self.pos += 1;
                }
                if self.pos == val_start {
                    return None;
                }
                let val_end = self.pos;
                let preview = truncate_preview(&self.src[val_start..val_end], 36);
                if !path.is_empty() && self.nodes.len() < 4000 {
                    let e_start = entry_start.unwrap_or(val_start);
                    let (ls, cs) = self.li.byte_to_line_col(e_start);
                    let (le, _) = self.li.byte_to_line_col(val_end.saturating_sub(1));
                    self.nodes.push(StructuralNode {
                        path: path.to_string(),
                        alt_path: None,
                        key: key.to_string(),
                        kind: NodeKind::Scalar,
                        depth,
                        entry_start: e_start,
                        value_start: val_start,
                        byte_end: val_end,
                        line_start: ls,
                        line_end: le.max(ls),
                        col_start: cs,
                        preview: preview.clone(),
                    });
                }
                Some((NodeKind::Scalar, val_start, val_end, preview))
            }
        }
    }
}

fn format_json_key_segment(key: &str, is_root: bool) -> String {
    let simple = !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if simple {
        if is_root {
            key.to_string()
        } else {
            format!(".{key}")
        }
    } else {
        format!("[\"{key}\"]")
    }
}

fn scan_json_nodes(raw: &str, li: &LineIndex) -> Vec<StructuralNode> {
    let mut sc = JsonScanner {
        src: raw,
        bytes: raw.as_bytes(),
        pos: 0,
        li,
        nodes: Vec::new(),
    };
    let _ = sc.scan_value("", "", 0, None);
    sc.nodes
}

fn scan_xml_nodes(raw: &str, li: &LineIndex) -> Vec<StructuralNode> {
    let mut reader = XmlReader::from_str(raw);
    reader.config_mut().trim_text(false);
    let mut buf = Vec::new();
    let mut nodes: Vec<StructuralNode> = Vec::new();

    struct OpenFrame {
        node_idx: usize,
        path: String,
        alt_path: Option<String>,
        child_counts: HashMap<String, usize>,
        text_preview: String,
    }
    let mut stack: Vec<OpenFrame> = Vec::new();
    let mut root_counts: HashMap<String, usize> = HashMap::new();

    loop {
        let pos_before = reader.buffer_position() as usize;
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let tag = e.name().as_ref().to_string();
                let elem_start = raw[pos_before..]
                    .find('<')
                    .map(|off| pos_before + off)
                    .unwrap_or(pos_before);
                let attr_hint = extract_xml_id_attr(&e);

                let sib_map = stack
                    .last_mut()
                    .map(|f| &mut f.child_counts)
                    .unwrap_or(&mut root_counts);
                let count = sib_map.entry(tag.clone()).or_insert(0);
                *count += 1;
                let idx_1based = *count;

                let parent_path = stack.last().map(|f| f.path.as_str()).unwrap_or("");
                let parent_alt = stack
                    .last()
                    .and_then(|f| f.alt_path.as_deref())
                    .unwrap_or(parent_path);

                let seg = if idx_1based == 1 {
                    tag.clone()
                } else {
                    format!("{tag}[{idx_1based}]")
                };
                let path = format!("{parent_path}/{seg}");
                let alt_path = attr_hint
                    .map(|(ak, av)| format!("{parent_alt}/{tag}[@{ak}=\"{av}\"]"))
                    .or_else(|| {
                        if parent_alt != parent_path {
                            Some(format!("{parent_alt}/{seg}"))
                        } else {
                            None
                        }
                    });

                let depth = stack.len() + 1;
                let (ls, cs) = li.byte_to_line_col(elem_start);
                let node_idx = nodes.len();
                if nodes.len() < 4000 {
                    nodes.push(StructuralNode {
                        path: path.clone(),
                        alt_path: alt_path.clone(),
                        key: tag,
                        kind: NodeKind::Element,
                        depth,
                        entry_start: elem_start,
                        value_start: elem_start,
                        byte_end: reader.buffer_position() as usize,
                        line_start: ls,
                        line_end: ls,
                        col_start: cs,
                        preview: String::new(),
                    });
                }
                stack.push(OpenFrame {
                    node_idx,
                    path,
                    alt_path,
                    child_counts: HashMap::new(),
                    text_preview: String::new(),
                });
            }
            Ok(Event::Empty(e)) => {
                let tag = e.name().as_ref().to_string();
                let elem_start = raw[pos_before..]
                    .find('<')
                    .map(|off| pos_before + off)
                    .unwrap_or(pos_before);
                let elem_end = reader.buffer_position() as usize;
                let attr_hint = extract_xml_id_attr(&e);

                let sib_map = stack
                    .last_mut()
                    .map(|f| &mut f.child_counts)
                    .unwrap_or(&mut root_counts);
                let count = sib_map.entry(tag.clone()).or_insert(0);
                *count += 1;
                let idx_1based = *count;

                let parent_path = stack.last().map(|f| f.path.as_str()).unwrap_or("");
                let parent_alt = stack
                    .last()
                    .and_then(|f| f.alt_path.as_deref())
                    .unwrap_or(parent_path);

                let seg = if idx_1based == 1 {
                    tag.clone()
                } else {
                    format!("{tag}[{idx_1based}]")
                };
                let path = format!("{parent_path}/{seg}");
                let alt_path = attr_hint.map(|(ak, av)| format!("{parent_alt}/{tag}[@{ak}=\"{av}\"]"));
                let depth = stack.len() + 1;
                let (ls, cs) = li.byte_to_line_col(elem_start);
                let (le, _) = li.byte_to_line_col(elem_end.saturating_sub(1));
                if nodes.len() < 4000 {
                    nodes.push(StructuralNode {
                        path,
                        alt_path,
                        key: tag.clone(),
                        kind: NodeKind::Element,
                        depth,
                        entry_start: elem_start,
                        value_start: elem_start,
                        byte_end: elem_end,
                        line_start: ls,
                        line_end: le.max(ls),
                        col_start: cs,
                        preview: format!("<{tag}/>"),
                    });
                }
            }
            Ok(Event::Text(t)) => {
                if let Some(top) = stack.last_mut()
                    && top.text_preview.is_empty()
                {
                    let txt = t.as_ref().trim().to_string();
                    if !txt.is_empty() {
                        top.text_preview = truncate_preview(&txt, 36);
                    }
                }
            }
            Ok(Event::End(_)) => {
                let elem_end = reader.buffer_position() as usize;
                if let Some(frame) = stack.pop()
                    && frame.node_idx < nodes.len()
                {
                    let (le, _) = li.byte_to_line_col(elem_end.saturating_sub(1));
                    let total_children: usize = frame.child_counts.values().sum();
                    nodes[frame.node_idx].byte_end = elem_end;
                    nodes[frame.node_idx].line_end = le.max(nodes[frame.node_idx].line_start);
                    nodes[frame.node_idx].preview = if total_children > 0 {
                        format!("{total_children} child(ren)")
                    } else {
                        frame.text_preview
                    };
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    nodes
}

fn extract_xml_id_attr(e: &quick_xml::events::BytesStart<'_>) -> Option<(String, String)> {
    for attr in e.attributes().flatten() {
        let k = attr.key.as_ref().to_string();
        if matches!(
            k.to_ascii_lowercase().as_str(),
            "id" | "sku" | "name" | "key" | "code"
        ) {
            let v = attr.value.to_string();
            if !v.is_empty() && v.len() <= 32 {
                return Some((k, v));
            }
        }
    }
    None
}

fn scan_yaml_nodes(raw: &str, li: &LineIndex) -> Vec<StructuralNode> {
    let mut nodes: Vec<StructuralNode> = Vec::new();
    // Stack of (indent_spaces, path, node_idx, seq_counter)
    let mut stack: Vec<(usize, String, usize, usize)> = Vec::new();
    let mut root_seq = 0usize;

    let mut offset = 0usize;
    let mut in_block_scalar_indent: Option<usize> = None;

    for (line_idx, raw_line) in raw.split_inclusive('\n').enumerate() {
        let line_start_byte = offset;
        let line_len = raw_line.len();
        offset += line_len;
        let line = raw_line.trim_end_matches(&['\r', '\n'][..]);
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed == "---" || trimmed == "..." {
            continue;
        }
        let indent = line.bytes().take_while(|&b| b == b' ').count();

        if let Some(bs_indent) = in_block_scalar_indent {
            if indent > bs_indent {
                continue;
            }
            in_block_scalar_indent = None;
        }

        // Close any frames with indent >= current indent
        while let Some(&(top_indent, _, top_idx, _)) = stack.last() {
            if top_indent >= indent {
                close_line_node(raw, &mut nodes, top_idx, line_start_byte, li);
                stack.pop();
            } else {
                break;
            }
        }

        let line_num = line_idx + 1;
        if let Some(after_dash) = trimmed.strip_prefix("- ").or_else(|| (trimmed == "-").then_some("")) {
            let seq_idx = if let Some(top) = stack.last_mut() {
                let idx = top.3;
                top.3 += 1;
                idx
            } else {
                let idx = root_seq;
                root_seq += 1;
                idx
            };
            let parent_path = stack.last().map(|s| s.1.as_str()).unwrap_or("");
            let item_path = if parent_path.is_empty() {
                format!("[{seq_idx}]")
            } else {
                format!("{parent_path}[{seq_idx}]")
            };
            let depth = stack.len() + 1;
            let item_node_idx = nodes.len();
            let val_preview = truncate_preview(after_dash.trim(), 36);
            if nodes.len() < 4000 {
                nodes.push(StructuralNode {
                    path: item_path.clone(),
                    alt_path: None,
                    key: format!("[{seq_idx}]"),
                    kind: if after_dash.contains(':') || after_dash.trim().is_empty() {
                        NodeKind::Object
                    } else {
                        NodeKind::Scalar
                    },
                    depth,
                    entry_start: line_start_byte,
                    value_start: line_start_byte + indent,
                    byte_end: line_start_byte + line_len,
                    line_start: line_num,
                    line_end: line_num,
                    col_start: indent + 1,
                    preview: val_preview,
                });
            }
            stack.push((indent, item_path.clone(), item_node_idx, 0));

            // Also index inline mapping key on the `- key: value` line!
            if let Some((k, v)) = split_yaml_mapping_kv(after_dash) {
                let k_path = format!("{item_path}.{}", k);
                let v_trim = v.trim();
                let is_block = v_trim.is_empty() || v_trim == "|" || v_trim == ">" || v_trim == "|-" || v_trim == ">-";
                if matches!(v_trim, "|" | ">" | "|-" | ">-") {
                    in_block_scalar_indent = Some(indent + 2);
                }
                let k_idx = nodes.len();
                if nodes.len() < 4000 {
                    nodes.push(StructuralNode {
                        path: k_path.clone(),
                        alt_path: None,
                        key: k.to_string(),
                        kind: if is_block { NodeKind::Object } else { NodeKind::Scalar },
                        depth: depth + 1,
                        entry_start: line_start_byte + indent + 2,
                        value_start: line_start_byte + indent + 2,
                        byte_end: line_start_byte + line_len,
                        line_start: line_num,
                        line_end: line_num,
                        col_start: indent + 3,
                        preview: truncate_preview(v_trim, 36),
                    });
                }
                if is_block {
                    stack.push((indent + 2, k_path, k_idx, 0));
                }
            }
        } else if let Some((k, v)) = split_yaml_mapping_kv(trimmed) {
            let parent_path = stack.last().map(|s| s.1.as_str()).unwrap_or("");
            let full_path = if parent_path.is_empty() {
                k.to_string()
            } else {
                format!("{parent_path}.{k}")
            };
            let v_trim = v.trim();
            let is_container = v_trim.is_empty();
            let is_block_scalar = matches!(v_trim, "|" | ">" | "|-" | ">-" | "|+" | ">+");
            if is_block_scalar {
                in_block_scalar_indent = Some(indent);
            }
            let kind = if is_container {
                NodeKind::Object
            } else if v_trim.starts_with('[') {
                NodeKind::Array
            } else {
                NodeKind::Scalar
            };
            let depth = stack.len() + 1;
            let node_idx = nodes.len();
            if nodes.len() < 4000 {
                nodes.push(StructuralNode {
                    path: full_path.clone(),
                    alt_path: None,
                    key: k.to_string(),
                    kind,
                    depth,
                    entry_start: line_start_byte,
                    value_start: line_start_byte + indent,
                    byte_end: line_start_byte + line_len,
                    line_start: line_num,
                    line_end: line_num,
                    col_start: indent + 1,
                    preview: truncate_preview(v_trim, 36),
                });
            }
            if is_container || is_block_scalar {
                stack.push((indent, full_path, node_idx, 0));
            }
        }
    }

    // Close all remaining open YAML blocks at EOF
    while let Some((_, _, top_idx, _)) = stack.pop() {
        close_line_node(raw, &mut nodes, top_idx, raw.len(), li);
    }
    nodes
}

fn close_line_node(
    raw: &str,
    nodes: &mut [StructuralNode],
    idx: usize,
    next_byte: usize,
    li: &LineIndex,
) {
    if let Some(n) = nodes.get_mut(idx) {
        let mut end = next_byte.min(raw.len()).max(n.entry_start);
        // Never swallow trailing blank or whitespace-only separator lines between YAML/TOML blocks.
        while end > n.entry_start {
            let slice = &raw[n.entry_start..end];
            let without_last_nl = slice.strip_suffix('\n').unwrap_or(slice);
            let line_start_rel = without_last_nl.rfind('\n').map_or(0, |p| p + 1);
            let last_line = &without_last_nl[line_start_rel..];
            if last_line.trim().is_empty() && line_start_rel > 0 {
                end = n.entry_start + line_start_rel;
            } else {
                break;
            }
        }
        n.byte_end = end;
        let last_content_byte = end.saturating_sub(1).max(n.entry_start);
        let (end_line, _) = li.byte_to_line_col(last_content_byte);
        n.line_end = end_line.max(n.line_start);
    }
}

fn split_yaml_mapping_kv(trimmed: &str) -> Option<(&str, &str)> {
    // Find `:` followed by whitespace or end-of-line, outside quotes
    let bytes = trimmed.as_bytes();
    let mut in_single = false;
    let mut in_double = false;
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'\'' if !in_double => in_single = !in_single,
            b'"' if !in_single => in_double = !in_double,
            b':' if !in_single && !in_double => {
                let next_ok = i + 1 == bytes.len() || bytes[i + 1].is_ascii_whitespace();
                if next_ok {
                    let key = trimmed[..i].trim().trim_matches('"').trim_matches('\'');
                    if !key.is_empty() {
                        return Some((key, &trimmed[i + 1..]));
                    }
                }
            }
            _ => {}
        }
    }
    None
}

fn scan_toml_nodes(raw: &str, li: &LineIndex) -> Vec<StructuralNode> {
    let mut nodes: Vec<StructuralNode> = Vec::new();
    let mut active_section_path = String::new();
    let mut active_section_idx: Option<usize> = None;
    let mut aot_counts: HashMap<String, usize> = HashMap::new();

    let mut offset = 0usize;
    let mut multiline_delim: Option<&'static str> = None;

    for (line_idx, raw_line) in raw.split_inclusive('\n').enumerate() {
        let line_start_byte = offset;
        let line_len = raw_line.len();
        offset += line_len;
        let line = raw_line.trim_end_matches(&['\r', '\n'][..]);
        let trimmed = line.trim();
        let line_num = line_idx + 1;

        if let Some(delim) = multiline_delim {
            if trimmed.contains(delim) {
                multiline_delim = None;
                if let Some(last) = nodes.last_mut() {
                    last.byte_end = line_start_byte + line_len;
                    last.line_end = line_num;
                }
            }
            continue;
        }
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        if trimmed.starts_with("[[") && trimmed.ends_with("]]") && trimmed.len() > 4 {
            if let Some(prev_idx) = active_section_idx {
                close_line_node(raw, &mut nodes, prev_idx, line_start_byte, li);
            }
            let base = trimmed[2..trimmed.len() - 2].trim().to_string();
            let cnt = aot_counts.entry(base.clone()).or_insert(0);
            let idx = *cnt;
            *cnt += 1;
            let full = format!("{base}[{idx}]");
            let leaf = base.rsplit('.').next().unwrap_or(&base).to_string();
            let depth = base.matches('.').count() + 1;
            let node_idx = nodes.len();
            if nodes.len() < 4000 {
                nodes.push(StructuralNode {
                    path: full.clone(),
                    alt_path: Some(base),
                    key: leaf,
                    kind: NodeKind::Section,
                    depth,
                    entry_start: line_start_byte,
                    value_start: line_start_byte,
                    byte_end: line_start_byte + line_len,
                    line_start: line_num,
                    line_end: line_num,
                    col_start: 1,
                    preview: format!("[[{full}]]"),
                });
            }
            active_section_path = full;
            active_section_idx = Some(node_idx);
        } else if trimmed.starts_with('[') && trimmed.ends_with(']') && trimmed.len() > 2 {
            if let Some(prev_idx) = active_section_idx {
                close_line_node(raw, &mut nodes, prev_idx, line_start_byte, li);
            }
            let sec = trimmed[1..trimmed.len() - 1].trim().to_string();
            let leaf = sec.rsplit('.').next().unwrap_or(&sec).to_string();
            let depth = sec.matches('.').count() + 1;
            let node_idx = nodes.len();
            if nodes.len() < 4000 {
                nodes.push(StructuralNode {
                    path: sec.clone(),
                    alt_path: None,
                    key: leaf,
                    kind: NodeKind::Section,
                    depth,
                    entry_start: line_start_byte,
                    value_start: line_start_byte,
                    byte_end: line_start_byte + line_len,
                    line_start: line_num,
                    line_end: line_num,
                    col_start: 1,
                    preview: format!("[{sec}]"),
                });
            }
            active_section_path = sec;
            active_section_idx = Some(node_idx);
        } else if let Some(eq_pos) = trimmed.find('=') {
            let k = trimmed[..eq_pos].trim().trim_matches('"').trim_matches('\'');
            let v = trimmed[eq_pos + 1..].trim();
            if !k.is_empty() {
                let full_path = if active_section_path.is_empty() {
                    k.to_string()
                } else {
                    format!("{active_section_path}.{k}")
                };
                let depth = full_path.matches('.').count() + 1;
                let kind = if v.starts_with('{') {
                    NodeKind::Object
                } else if v.starts_with('[') {
                    NodeKind::Array
                } else {
                    NodeKind::Scalar
                };
                if (v.starts_with("\"\"\"") && v.matches("\"\"\"").count() == 1)
                    || (v.starts_with("'''") && v.matches("'''").count() == 1)
                {
                    multiline_delim = Some(if v.starts_with("\"\"\"") { "\"\"\"" } else { "'''" });
                }
                if nodes.len() < 4000 {
                    nodes.push(StructuralNode {
                        path: full_path,
                        alt_path: None,
                        key: k.to_string(),
                        kind,
                        depth,
                        entry_start: line_start_byte,
                        value_start: line_start_byte,
                        byte_end: line_start_byte + line_len,
                        line_start: line_num,
                        line_end: line_num,
                        col_start: 1,
                        preview: truncate_preview(v, 36),
                    });
                }
            }
        }
    }

    if let Some(prev_idx) = active_section_idx {
        close_line_node(raw, &mut nodes, prev_idx, raw.len(), li);
    }
    nodes
}

// ---------------------------------------------------------------------------
// Multidimensional Target Resolution, Budgeted LLM Context & Surgical Splicing
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub enum StructuredTargetSlice {
    Node(StructuralNode),
    LineRange { start_line: usize, end_line: usize },
}

/// Resolves prompt mentions of paths (`pricing.tiers[1]`), XML tags (`<shipping>`),
/// bare keys, or line ranges (`L15-L30`, `lines 10..25`, `line 42`) into exact slices!
pub fn resolve_structured_targets(
    doc: &LoadedStructuredDoc,
    prompt: &str,
) -> Vec<StructuredTargetSlice> {
    static LINE_RANGE_RE: OnceLock<Regex> = OnceLock::new();
    static SINGLE_LINE_RE: OnceLock<Regex> = OnceLock::new();
    static TAG_RE: OnceLock<Regex> = OnceLock::new();
    static PATH_RE: OnceLock<Regex> = OnceLock::new();

    let line_range_re = LINE_RANGE_RE.get_or_init(|| {
        Regex::new(r"(?i)(?:\blines?\s+(\d{1,6})\s*(?:\.\.|-|to|through)\s*(\d{1,6})\b|\bL(\d{1,6})\s*(?:\.\.|-|–)\s*L?(\d{1,6})\b)").unwrap()
    });
    let single_line_re = SINGLE_LINE_RE.get_or_init(|| {
        Regex::new(r"(?i)(?:\bline\s+(\d{1,6})\b|\bL(\d{1,6})\b)").unwrap()
    });
    let tag_re = TAG_RE.get_or_init(|| Regex::new(r"<([A-Za-z_][A-Za-z0-9_.:-]*)>").unwrap());
    let path_re = PATH_RE.get_or_init(|| {
        Regex::new(r#"(/[^\s`'",;)]+|[A-Za-z_][A-Za-z0-9_-]*(?:\.[A-Za-z0-9_-]+|\[\d+\])+)"#).unwrap()
    });

    let mut out: Vec<StructuredTargetSlice> = Vec::new();
    let mut seen_paths: Vec<String> = Vec::new();

    // 0. Canonical Phase 15 DataspaceAddress tokens (`file::pricing.tiers[1]`, `order.customer[id="CUST-81"].name`, `L10..L25`)
    let doc_basename = std::path::Path::new(&doc.rel_path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&doc.rel_path);
    for addr in crate::dataspace::extract_dataspace_addresses(prompt) {
        if let Some(ref f) = addr.file {
            let f_base = std::path::Path::new(f)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(f);
            if !f.eq_ignore_ascii_case(&doc.rel_path)
                && !f_base.eq_ignore_ascii_case(doc_basename)
            {
                continue;
            }
        }
        if addr.segments.len() == 1
            && let crate::dataspace::DataspaceSegment::LineRange { start, end } = addr.segments[0]
        {
            out.push(StructuredTargetSlice::LineRange {
                start_line: start,
                end_line: end,
            });
            continue;
        }
        let q = addr.to_structured_query(doc.format == StructuredFormat::Xml);
        if !q.is_empty()
            && let Some(node) = doc.find_node_by_target(&q)
            && !seen_paths.contains(&node.path)
        {
            seen_paths.push(node.path.clone());
            out.push(StructuredTargetSlice::Node(node.clone()));
        }
    }

    // 1. Explicit line ranges (`lines 10..25`, `L10-L25`)
    for cap in line_range_re.captures_iter(prompt) {
        let a: usize = cap
            .get(1)
            .or_else(|| cap.get(3))
            .and_then(|m| m.as_str().parse().ok())
            .unwrap_or(0);
        let b: usize = cap
            .get(2)
            .or_else(|| cap.get(4))
            .and_then(|m| m.as_str().parse().ok())
            .unwrap_or(0);
        if a >= 1 && b >= 1 {
            out.push(StructuredTargetSlice::LineRange {
                start_line: a.min(b),
                end_line: a.max(b),
            });
        }
    }

    // 2. Explicit XML `<tag>` mentions
    for cap in tag_re.captures_iter(prompt) {
        if let Some(node) = doc.find_node_by_target(&cap[1])
            && !seen_paths.contains(&node.path)
        {
            seen_paths.push(node.path.clone());
            out.push(StructuredTargetSlice::Node(node.clone()));
        }
    }

    // 3. Explicit dotted/indexed/XPath expressions in prompt
    for cap in path_re.captures_iter(prompt) {
        let candidate = cap[1].trim_end_matches(&['.', ',', ':', ';', ')', ']'][..]);
        let candidate = if cap[1].ends_with(']') {
            cap[1].trim_end_matches(&['.', ',', ':', ';', ')'][..])
        } else {
            candidate
        };
        if let Some(node) = doc.find_node_by_target(candidate)
            && !seen_paths.contains(&node.path)
        {
            seen_paths.push(node.path.clone());
            out.push(StructuredTargetSlice::Node(node.clone()));
        }
    }

    // 4. Single line mentions (`line 42`, `L42`) if no range matched
    if out.is_empty() {
        for cap in single_line_re.captures_iter(prompt) {
            let l: usize = cap
                .get(1)
                .or_else(|| cap.get(2))
                .and_then(|m| m.as_str().parse().ok())
                .unwrap_or(0);
            if l >= 1 {
                if let Some(idx) = doc.innermost_node_at_line(l) {
                    let node = &doc.nodes[idx];
                    if !seen_paths.contains(&node.path) {
                        seen_paths.push(node.path.clone());
                        out.push(StructuredTargetSlice::Node(node.clone()));
                    }
                } else {
                    out.push(StructuredTargetSlice::LineRange {
                        start_line: l.saturating_sub(5).max(1),
                        end_line: l + 5,
                    });
                }
            }
        }
    }

    // 5. Bare field/key matches mentioned cleanly as whole words in prompt (e.g. "update shipping" or "change annual")
    if out.is_empty() {
        let prompt_low = prompt.to_ascii_lowercase();
        let words: Vec<&str> = prompt_low
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-')
            .filter(|w| w.len() >= 3)
            .collect();
        for w in words {
            if matches!(
                w,
                "the" | "and" | "for" | "with" | "from" | "this" | "that" | "into" | "update"
                    | "edit" | "change" | "fix" | "clean" | "file" | "json" | "yaml" | "toml"
                    | "xml" | "line" | "lines" | "key" | "field" | "value" | "section"
            ) {
                continue;
            }
            if let Some(node) = doc.find_node_by_target(w)
                && !seen_paths.contains(&node.path)
            {
                seen_paths.push(node.path.clone());
                out.push(StructuredTargetSlice::Node(node.clone()));
                if out.len() >= 3 {
                    break;
                }
            }
        }
    }

    out.truncate(4);
    out
}

/// Builds a razor-tight, line-numbered LLM context for JSON/YAML/TOML/XML.
/// When the prompt resolves explicit target(s) (path, `<tag>`, or line range), sends ONLY the
/// targeted snippet(s) (even on compact files!) so the local LLM stays fast, focused, and concise.
pub fn build_structured_context_for_llm(
    doc: &LoadedStructuredDoc,
    prompt: &str,
    selected_node_idx: Option<usize>,
    write_armed: bool,
) -> String {
    let mut ctx = String::new();
    let total_lines = doc.line_index.line_count();
    ctx.push_str(&format!(
        "### Active Structured File: `{}` ({} • {} lines • {})\n",
        doc.rel_path,
        doc.format.label(),
        total_lines,
        doc.validation.badge(doc.format)
    ));
    if let StructuredValidation::Invalid { line, col, message } = &doc.validation {
        ctx.push_str(&format!("- Validation Error: L{line}:{col} — {message}\n"));
    }
    ctx.push_str(
        "AUTHORITATIVE LIVE ON-DISK STATE: The content below was just read from disk right now and supersedes any earlier chat turns (which may have been rejected, approved, or edited externally).\n",
    );

    let targets = resolve_structured_targets(doc, prompt);
    let compact_full = total_lines <= 120 && doc.raw.len() <= 6_000;

    if !targets.is_empty() {
        // True snippet-only mode: send ONLY the addressed target snippet(s) + minimal surrounding context!
        ctx.push_str("\n#### Targeted Snippet(s) (live on disk):\n");
        for slice in &targets {
            match slice {
                StructuredTargetSlice::Node(n) => {
                    let exact_slice = &doc.raw[n.entry_start..n.byte_end];
                    let ctx_start = n.line_start.saturating_sub(2).max(1);
                    let ctx_end = (n.line_end + 2).min(total_lines);
                    let show_context = n.line_end - n.line_start <= 4 && (ctx_start < n.line_start || ctx_end > n.line_end);
                    ctx.push_str(&format!(
                        "\nTarget `{}` ({}, exact live text: `{}`):\n",
                        n.path,
                        n.line_span_label(),
                        truncate_preview(exact_slice.trim(), 120)
                    ));
                    if show_context {
                        ctx.push_str(&format!(
                            "Surrounding context (L{ctx_start}–L{ctx_end}):\n```{}\n{}\n```\n",
                            doc.format.fence_lang(),
                            render_numbered_lines(&doc.raw, ctx_start, ctx_end)
                        ));
                    } else {
                        ctx.push_str(&format!(
                            "```{}\n{}\n```\n",
                            doc.format.fence_lang(),
                            render_numbered_lines(&doc.raw, n.line_start, n.line_end)
                        ));
                    }
                }
                StructuredTargetSlice::LineRange {
                    start_line,
                    end_line,
                } => {
                    let clamped_end = (*end_line).min(start_line + 79).min(total_lines);
                    ctx.push_str(&format!(
                        "\nTarget lines L{start_line}–L{clamped_end}:\n```{}\n{}\n```\n",
                        doc.format.fence_lang(),
                        render_numbered_lines(&doc.raw, *start_line, clamped_end)
                    ));
                }
            }
        }
    } else if compact_full {
        if !doc.nodes.is_empty() {
            ctx.push_str("\n#### Structural Outline (addressable paths & line spans):\n");
            for node in doc.nodes.iter().filter(|n| n.depth <= 2).take(30) {
                let alt = node
                    .alt_path
                    .as_deref()
                    .map(|a| format!(" (alias: `{a}`)"))
                    .unwrap_or_default();
                ctx.push_str(&format!(
                    "- `{}`{alt} [{} • {}]: {}\n",
                    node.path,
                    node.kind.badge(),
                    node.line_span_label(),
                    node.preview
                ));
            }
        }
        ctx.push_str(&format!(
            "\n#### Full File (`{}` with line numbers):\n```{}\n{}\n```\n",
            doc.rel_path,
            doc.format.fence_lang(),
            render_numbered_lines(&doc.raw, 1, total_lines)
        ));
    } else {
        if !doc.nodes.is_empty() {
            ctx.push_str("\n#### Structural Outline (addressable paths & line spans):\n");
            for node in doc.nodes.iter().filter(|n| n.depth <= 2).take(30) {
                let alt = node
                    .alt_path
                    .as_deref()
                    .map(|a| format!(" (alias: `{a}`)"))
                    .unwrap_or_default();
                ctx.push_str(&format!(
                    "- `{}`{alt} [{} • {}]: {}\n",
                    node.path,
                    node.kind.badge(),
                    node.line_span_label(),
                    node.preview
                ));
            }
        }
        if let Some(sel) = selected_node_idx.and_then(|i| doc.nodes.get(i)) {
            ctx.push_str(&format!(
                "\n#### Active Selected Node `{}` ({}):\n```{}\n{}\n```\n",
                sel.path,
                sel.line_span_label(),
                doc.format.fence_lang(),
                render_numbered_lines(&doc.raw, sel.line_start, sel.line_end.min(sel.line_start + 80))
            ));
        } else {
            let preview_end = total_lines.min(60);
            ctx.push_str(&format!(
                "\n#### Preview (lines 1–{preview_end} of {total_lines}):\n```{}\n{}\n```\n",
                doc.format.fence_lang(),
                render_numbered_lines(&doc.raw, 1, preview_end)
            ));
        }
    }

    if write_armed {
        let example_target = targets
            .first()
            .and_then(|t| match t {
                StructuredTargetSlice::Node(n) => Some(n.path.as_str()),
                StructuredTargetSlice::LineRange { .. } => None,
            })
            .unwrap_or("<exact.path.or.tag>");
        ctx.push_str(&format!(
            "\n#### Surgical Edit Rules (be direct & concise — do not debate unrelated fields):\n\
1. If the LIVE ON-DISK SNIPPET above ALREADY matches the requested change, reply in one short sentence saying it is already set and DO NOT emit any code block.\n\
2. Otherwise, emit ONLY a 1-line summary and a single `jinrai-splice` block containing the exact replacement for the target (preserving indentation, with NO line-number prefixes):\n\
```jinrai-splice path=\"{}\" target=\"{}\"\n\
<replacement for target ONLY>\n\
```\n\
(Or use `lines=\"start-end\"` when editing by line range. Do NOT rewrite the whole file.)\n",
            doc.rel_path, example_target
        ));
    } else {
        ctx.push_str(&format!(
            "\nIf the user asks to edit `{}`, never claim you edited it without emitting a surgical ` ```jinrai-splice path=\"{}\" target=\"<exact.path.or.tag>\" ` block (with NO line-number prefixes) so Jinrai can show the Approval/Diff queue.\n",
            doc.rel_path, doc.rel_path
        ));
    }
    ctx
}

fn render_numbered_lines(raw: &str, start_1based: usize, end_1based: usize) -> String {
    let lines: Vec<&str> = raw.lines().collect();
    if lines.is_empty() {
        return String::new();
    }
    let s = start_1based.saturating_sub(1).min(lines.len());
    let e = end_1based.min(lines.len()).max(s);
    let mut out = String::new();
    for (idx, line) in lines[s..e].iter().enumerate() {
        let lnum = s + idx + 1;
        out.push_str(&format!("{lnum:>4} | {line}\n"));
    }
    if out.ends_with('\n') {
        out.pop();
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposedStructuredSplice {
    pub rel_path: String,
    pub target: Option<String>,
    pub line_range: Option<(usize, usize)>,
    pub replacement: String,
}

/// Extracts all ```` ```jinrai-splice path="..." [target="..."] [lines="..."] ```` blocks from an LLM reply.
pub fn extract_structured_splices(
    reply: &str,
    default_rel: Option<&str>,
) -> Vec<ProposedStructuredSplice> {
    static PATH_RE: OnceLock<Regex> = OnceLock::new();
    static TARGET_RE: OnceLock<Regex> = OnceLock::new();
    static LINES_RE: OnceLock<Regex> = OnceLock::new();

    let path_re = PATH_RE
        .get_or_init(|| Regex::new(r#"(?:path|file)\s*=\s*(?:"([^"]+)"|'([^']+)'|([^\s`]+))"#).unwrap());
    let target_re = TARGET_RE
        .get_or_init(|| Regex::new(r#"(?:target|key|node)\s*=\s*(?:"([^"]+)"|'([^']+)'|([^\s`]+))"#).unwrap());
    let lines_re = LINES_RE
        .get_or_init(|| Regex::new(r#"lines?\s*=\s*["']?(\d+)(?:\s*(?:-|\.\.)\s*(\d+))?["']?"#).unwrap());

    let mut out = Vec::new();
    for (info, body) in crate::workspace::scan_fenced_blocks(reply) {
        let Some(meta) = info.trim().strip_prefix("jinrai-splice") else {
            continue;
        };
        let rel_path = path_re
            .captures(meta)
            .and_then(|c| c.get(1).or_else(|| c.get(2)).or_else(|| c.get(3)))
            .map(|m| m.as_str().trim().to_string())
            .or_else(|| default_rel.map(str::to_string));
        let Some(rel_path) = rel_path else {
            continue;
        };
        let target = target_re
            .captures(meta)
            .and_then(|c| c.get(1).or_else(|| c.get(2)).or_else(|| c.get(3)))
            .map(|m| m.as_str().trim().to_string());
        let line_range = lines_re.captures(meta).and_then(|c| {
            let a: usize = c[1].parse().ok()?;
            let b: usize = c.get(2).and_then(|m| m.as_str().parse().ok()).unwrap_or(a);
            (a >= 1 && b >= 1).then_some((a.min(b), a.max(b)))
        });
        if target.is_some() || line_range.is_some() {
            out.push(ProposedStructuredSplice {
                rel_path,
                target,
                line_range,
                replacement: body,
            });
        }
    }
    out
}

/// Applies a surgical subtree splice into exact byte spans, validates the resulting document locally,
/// and returns `(new_full_text, DiffSummary)` ready for the Approval Queue!
pub fn apply_structured_splice(
    doc: &LoadedStructuredDoc,
    splice: &ProposedStructuredSplice,
) -> Result<(String, DiffSummary)> {
    let raw = &doc.raw;
    let repl_trimmed = if splice.target.is_some() {
        trim_trailing_blank_lines(&splice.replacement)
    } else {
        splice.replacement.trim_end_matches('\n')
    };

    let mut target_scalar_key: Option<String> = None;
    let (byte_start, byte_end, base_indent, trailing_newline) =
        if let Some(ref tgt) = splice.target {
            let node = doc
                .find_node_by_target(tgt)
                .ok_or_else(|| anyhow!("target path/key not found in {}: '{tgt}'", doc.rel_path))?;
            let line_byte_start = doc
                .line_index
                .line_range_to_bytes(node.line_start, node.line_start)
                .map(|(s, _)| s)
                .unwrap_or(0);
            let indent = leading_whitespace(&raw[line_byte_start..]);
            if node.kind == NodeKind::Scalar && node.line_start == node.line_end {
                target_scalar_key = Some(node.key.clone());
            }

            if doc.format == StructuredFormat::Json {
                // If LLM included `"key": ...`, splice into entry_start; otherwise splice cleanly into value_start!
                let includes_key = node.entry_start < node.value_start
                    && repl_trimmed
                        .trim_start()
                        .starts_with(&format!("\"{}\"", node.key));
                let start = if includes_key {
                    node.entry_start
                } else {
                    node.value_start
                };
                (start, node.byte_end, indent, false)
            } else {
                let ends_nl = raw[node.entry_start..node.byte_end].ends_with('\n');
                (node.entry_start, node.byte_end, indent, ends_nl)
            }
        } else if let Some((l1, l2)) = splice.line_range {
            let (s, e) = doc
                .line_index
                .line_range_to_bytes(l1, l2)
                .ok_or_else(|| anyhow!("invalid line range L{l1}–L{l2}"))?;
            let ends_nl = raw[s..e].ends_with('\n');
            (s, e, "", ends_nl)
        } else {
            return Err(anyhow!("splice requires either `target` or `lines`"));
        };

    let formatted_repl = if doc.format == StructuredFormat::Json && !base_indent.is_empty() {
        reindent_multiline_after_first(repl_trimmed, base_indent)
    } else if doc.format == StructuredFormat::Xml && !base_indent.is_empty() {
        reindent_block_if_unindented(repl_trimmed, base_indent)
    } else if doc.format == StructuredFormat::Yaml
        && let Some(ref key) = target_scalar_key
        && !repl_trimmed.contains('\n')
    {
        let trimmed = repl_trimmed.trim();
        let key_prefix = format!("{key}:");
        let list_key_prefix = format!("- {key}:");
        if trimmed.starts_with(&key_prefix) || trimmed.starts_with(&list_key_prefix) {
            if repl_trimmed.starts_with(base_indent) {
                repl_trimmed.to_string()
            } else {
                format!("{base_indent}{trimmed}")
            }
        } else {
            // LLM emitted value-only scalar (e.g. `56`) — preserve exact original key & indentation!
            let orig_line = raw[byte_start..byte_end].trim_end_matches('\n');
            let orig_lead = if orig_line.trim_start().starts_with("- ") {
                format!("{base_indent}- {key}: ")
            } else {
                format!("{base_indent}{key}: ")
            };
            format!("{orig_lead}{trimmed}")
        }
    } else if doc.format == StructuredFormat::Toml
        && let Some(ref key) = target_scalar_key
        && !repl_trimmed.contains('\n')
    {
        let trimmed = repl_trimmed.trim();
        let has_eq_key = trimmed
            .strip_prefix(key.as_str())
            .is_some_and(|rest| rest.trim_start().starts_with('='));
        if has_eq_key {
            if repl_trimmed.starts_with(base_indent) {
                repl_trimmed.to_string()
            } else {
                format!("{base_indent}{trimmed}")
            }
        } else {
            format!("{base_indent}{key} = {trimmed}")
        }
    } else {
        repl_trimmed.to_string()
    };

    let mut next = String::with_capacity(raw.len() + formatted_repl.len());
    next.push_str(&raw[..byte_start]);
    next.push_str(&formatted_repl);
    if trailing_newline && !formatted_repl.ends_with('\n') {
        next.push('\n');
    }
    next.push_str(&raw[byte_end..]);

    // Validate resulting document locally BEFORE showing in Approval Queue!
    let rechecked = analyze_structured_doc(&doc.rel_path, &next, doc.format);
    if let StructuredValidation::Invalid { line, col, message } = &rechecked.validation {
        return Err(anyhow!(
            "spliced {} failed validation at L{line}:{col}: {message}",
            doc.format.label()
        ));
    }

    let diff = unified_diff(raw, &next, &doc.rel_path);
    Ok((next, diff))
}

fn leading_whitespace(line: &str) -> &str {
    let n = line
        .bytes()
        .take_while(|&b| b == b' ' || b == b'\t')
        .count();
    &line[..n]
}

/// Strips trailing newlines AND trailing whitespace-only lines from a node replacement
/// so accidental blank/indented lines at the bottom of a plucked snippet can never accumulate.
fn trim_trailing_blank_lines(text: &str) -> &str {
    let mut end = text.len();
    while end > 0 {
        let without_nl = text[..end].trim_end_matches(['\r', '\n']);
        end = without_nl.len();
        let line_start = text[..end].rfind('\n').map_or(0, |p| p + 1);
        if text[line_start..end].trim().is_empty() && line_start > 0 {
            end = line_start;
        } else {
            break;
        }
    }
    text[..end].trim_end_matches(['\r', '\n'])
}

fn reindent_multiline_after_first(text: &str, base_indent: &str) -> String {
    let mut out = String::with_capacity(text.len() + 32);
    for (i, line) in text.lines().enumerate() {
        if i > 0 {
            out.push('\n');
            if !line.trim().is_empty() {
                out.push_str(base_indent);
            }
        }
        out.push_str(line);
    }
    out
}

fn reindent_block_if_unindented(text: &str, base_indent: &str) -> String {
    let first_has_indent = text
        .lines()
        .next()
        .is_some_and(|l| l.starts_with(base_indent));
    let tail_already_indented = text
        .lines()
        .skip(1)
        .filter(|l| !l.trim().is_empty())
        .any(|l| l.starts_with(base_indent));
    if first_has_indent || tail_already_indented {
        return text.to_string();
    }
    reindent_multiline_after_first(text, base_indent)
}

fn truncate_preview(s: &str, max_chars: usize) -> String {
    let single: String = s
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if single.chars().count() <= max_chars {
        single
    } else {
        let mut out: String = single.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

/// An indexed Markdown ATX heading section (`#`, `##`, ..., `######`) with exact line & byte spans.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkdownSection {
    pub index: usize,
    pub level: usize,
    pub title: String,
    pub slug: String,
    pub line_start: usize,
    pub line_end: usize,
    pub byte_start: usize,
    pub byte_end: usize,
}

impl MarkdownSection {
    pub fn line_span_label(&self) -> String {
        if self.line_start == self.line_end {
            format!("L{}", self.line_start)
        } else {
            format!("L{}–L{}", self.line_start, self.line_end)
        }
    }

    pub fn picker_label(&self) -> String {
        let hashes = "#".repeat(self.level.clamp(1, 6));
        format!("{hashes} {}  ({})", self.title, self.line_span_label())
    }

    pub fn snippet<'a>(&self, raw: &'a str) -> &'a str {
        let start = self.byte_start.min(raw.len());
        let end = self.byte_end.min(raw.len()).max(start);
        raw[start..end].trim_end_matches(['\r', '\n'])
    }
}

/// Indexes ATX Markdown headings (`#`..`######`) while ignoring headings inside fenced code blocks.
/// Each section spans until the next heading of equal or higher level (`level <= cur.level`),
/// excluding trailing blank separator lines so splice-back never drops or duplicates spacing.
pub fn index_markdown_sections(raw: &str) -> Vec<MarkdownSection> {
    if raw.is_empty() {
        return Vec::new();
    }
    let mut lines: Vec<(usize, usize, &str)> = Vec::new(); // (byte_start, byte_end_excl_nl, text)
    let mut offset = 0usize;
    for chunk in raw.split_inclusive('\n') {
        let start = offset;
        offset += chunk.len();
        let text = chunk.trim_end_matches(['\r', '\n']);
        lines.push((start, offset, text));
    }
    if lines.is_empty() {
        return Vec::new();
    }

    struct RawHeading {
        line_idx: usize,
        level: usize,
        title: String,
        slug: String,
    }

    let mut headings: Vec<RawHeading> = Vec::new();
    let mut seen_slugs: HashMap<String, usize> = HashMap::new();
    let mut in_fence: Option<(char, usize)> = None;

    for (idx, &(_, _, text)) in lines.iter().enumerate() {
        let trimmed = text.trim_start();
        if let Some((fch, flen)) = in_fence {
            let run = trimmed.chars().take_while(|&c| c == fch).count();
            if run >= flen && trimmed[run..].trim().is_empty() {
                in_fence = None;
            }
            continue;
        }
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            let fch = trimmed.chars().next().unwrap();
            let flen = trimmed.chars().take_while(|&c| c == fch).count();
            if flen >= 3 {
                in_fence = Some((fch, flen));
                continue;
            }
        }
        if let Some((level, title)) = parse_atx_heading(trimmed) {
            let base = markdown_heading_slug(&title);
            let count = seen_slugs.entry(base.clone()).or_insert(0);
            *count += 1;
            let slug = if *count == 1 {
                format!("#{base}")
            } else {
                format!("#{base}-{count}")
            };
            headings.push(RawHeading {
                line_idx: idx,
                level,
                title,
                slug,
            });
        }
    }

    let mut sections = Vec::with_capacity(headings.len());
    for (i, h) in headings.iter().enumerate() {
        let end_line_excl = headings[i + 1..]
            .iter()
            .find(|next| next.level <= h.level)
            .map_or(lines.len(), |next| next.line_idx);
        let mut last_line_idx = end_line_excl.saturating_sub(1);
        while last_line_idx > h.line_idx && lines[last_line_idx].2.trim().is_empty() {
            last_line_idx -= 1;
        }
        let byte_start = lines[h.line_idx].0;
        let byte_end = lines[last_line_idx].1;
        sections.push(MarkdownSection {
            index: i,
            level: h.level,
            title: h.title.clone(),
            slug: h.slug.clone(),
            line_start: h.line_idx + 1,
            line_end: last_line_idx + 1,
            byte_start,
            byte_end,
        });
    }
    sections
}

fn parse_atx_heading(trimmed: &str) -> Option<(usize, String)> {
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = &trimmed[hashes..];
    if !rest.is_empty() && !rest.starts_with(' ') && !rest.starts_with('\t') {
        return None;
    }
    let mut title = rest.trim();
    // Strip optional closing ` ###` sequence per CommonMark
    if let Some(without_hashes) = title.strip_suffix('#') {
        let stripped = without_hashes.trim_end_matches('#');
        if stripped.is_empty() || stripped.ends_with(' ') || stripped.ends_with('\t') {
            title = stripped.trim();
        }
    }
    if title.is_empty() {
        return None;
    }
    Some((hashes, title.to_string()))
}

fn markdown_heading_slug(title: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = true;
    for ch in title.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash {
            slug.push('-');
            prev_dash = true;
        }
    }
    let trimmed = slug.trim_end_matches('-');
    if trimmed.is_empty() {
        "section".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Resolves a Markdown section by `#slug`, bare slug, title (exact or substring), or line number (`L42`, `line 42`).
pub fn find_markdown_section<'a>(
    sections: &'a [MarkdownSection],
    query: &str,
) -> Option<&'a MarkdownSection> {
    let raw_q = crate::dataspace::strip_file_anchor(query).trim();
    // Unwrap canonical Phase 15 `section[slug]` syntax seamlessly
    let unwrapped = if raw_q.len() >= 10
        && raw_q[..8].eq_ignore_ascii_case("section[")
        && raw_q.ends_with(']')
    {
        raw_q[8..raw_q.len() - 1]
            .trim()
            .trim_matches('"')
            .trim_matches('\'')
    } else {
        raw_q
    };
    let q = unwrapped.trim();
    if q.is_empty() || sections.is_empty() {
        return None;
    }
    let low = q.to_ascii_lowercase();
    // Line number query (`L12`, `line 12`, `12`)
    let line_num = low
        .strip_prefix("line ")
        .or_else(|| low.strip_prefix('l'))
        .unwrap_or(&low)
        .trim()
        .parse::<usize>()
        .ok();
    if let Some(lnum) = line_num
        && lnum >= 1
    {
        // Pick the deepest / most specific section containing `lnum`
        if let Some(sec) = sections
            .iter()
            .filter(|s| lnum >= s.line_start && lnum <= s.line_end)
            .max_by_key(|s| (s.line_start, s.level))
        {
            return Some(sec);
        }
    }

    let q_no_hash = low.trim_start_matches('#').trim();
    let q_slug = format!("#{}", markdown_heading_slug(q_no_hash));

    // 1. Exact slug match
    if let Some(s) = sections
        .iter()
        .find(|s| s.slug.eq_ignore_ascii_case(&low) || s.slug.eq_ignore_ascii_case(&q_slug))
    {
        return Some(s);
    }
    // 2. Exact title match
    if let Some(s) = sections
        .iter()
        .find(|s| s.title.eq_ignore_ascii_case(q_no_hash))
    {
        return Some(s);
    }
    // 3. Prefix match on slug or title
    if let Some(s) = sections.iter().find(|s| {
        s.slug.trim_start_matches('#').starts_with(q_no_hash)
            || s.title.to_ascii_lowercase().starts_with(q_no_hash)
    }) {
        return Some(s);
    }
    // 4. Substring match on slug or title
    sections.iter().find(|s| {
        s.slug.to_ascii_lowercase().contains(q_no_hash)
            || s.title.to_ascii_lowercase().contains(q_no_hash)
    })
}

/// Splices an edited Markdown section back into `raw`, preserving surrounding sections and blank separators.
pub fn splice_markdown_section(
    raw: &str,
    rel_path: &str,
    section: &MarkdownSection,
    replacement: &str,
) -> Result<(String, DiffSummary)> {
    let start = section.byte_start.min(raw.len());
    let end = section.byte_end.min(raw.len()).max(start);
    let ends_nl = raw[start..end].ends_with('\n');
    let cleaned = trim_trailing_blank_lines(replacement);

    let mut next = String::with_capacity(raw.len() + cleaned.len());
    next.push_str(&raw[..start]);
    next.push_str(cleaned);
    if ends_nl && !cleaned.ends_with('\n') {
        next.push('\n');
    }
    next.push_str(&raw[end..]);

    let diff = unified_diff(raw, &next, rel_path);
    Ok((next, diff))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexes_validates_slices_and_splices_json_surgically() {
        let json = r#"{
  "product": "Jinrai",
  "pricing": {
    "currency": "USD",
    "tiers": [
      { "name": "Starter", "annual": 190 },
      { "name": "Pro", "annual": 490 }
    ]
  }
}
"#;
        let doc = analyze_structured_doc("model.json", json, StructuredFormat::Json);
        assert!(doc.validation.is_valid());
        let tier1 = doc.find_node_by_target("pricing.tiers[1]").unwrap();
        assert_eq!(tier1.line_start, 7);
        let annual = doc.find_node_by_target("pricing.tiers[1].annual").unwrap();
        assert_eq!(annual.preview, "490");

        // Prompt target resolution + budgeted context
        let ctx = build_structured_context_for_llm(
            &doc,
            "Update pricing.tiers[1] in model.json to 590 annual",
            None,
            true,
        );
        assert!(ctx.contains("Valid JSON ✓"));
        assert!(ctx.contains("jinrai-splice"));
        assert!(ctx.contains("pricing.tiers[1]"));

        // Surgical splice replaces ONLY pricing.tiers[1] and keeps the rest intact!
        let reply = r#"```jinrai-splice path="model.json" target="pricing.tiers[1]"
{ "name": "Pro", "annual": 590 }
```"#;
        let splices = extract_structured_splices(reply, Some("model.json"));
        assert_eq!(splices.len(), 1);
        let (updated, diff) = apply_structured_splice(&doc, &splices[0]).unwrap();
        assert_eq!(diff.added, 1);
        assert_eq!(diff.removed, 1);
        assert!(updated.contains("\"annual\": 590"));
        assert!(updated.contains("\"Starter\""));

        // Invalid JSON reports exact line & column
        let bad = "{\n  \"a\": 1,\n  \"b\": ,\n}\n";
        let bad_doc = analyze_structured_doc("bad.json", bad, StructuredFormat::Json);
        assert!(matches!(
            bad_doc.validation,
            StructuredValidation::Invalid { line: 3, .. }
        ));
    }

    #[test]
    fn indexes_xml_xpath_attributes_and_splices_shipping_element() {
        let xml = r#"<order id="ORD-9">
  <customer>
    <name>Mara</name>
  </customer>
  <shipping>
    <carrier>UPS</carrier>
    <cost>12.50</cost>
  </shipping>
  <items>
    <item sku="A1"><price>29</price></item>
    <item sku="B2"><price>49</price></item>
  </items>
</order>
"#;
        let doc = analyze_structured_doc("order.xml", xml, StructuredFormat::Xml);
        assert!(doc.validation.is_valid());
        assert!(doc.find_node_by_target("<shipping>").is_some());
        let b2_price = doc
            .find_node_by_target(r#"/order[@id="ORD-9"]/items/item[@sku="B2"]/price"#)
            .unwrap();
        assert_eq!(b2_price.preview, "49");

        let reply = r#"```jinrai-splice path="order.xml" target="<shipping>"
<shipping>
    <carrier>FedEx</carrier>
    <cost>18.00</cost>
  </shipping>
```"#;
        let splices = extract_structured_splices(reply, Some("order.xml"));
        let (updated, diff) = apply_structured_splice(&doc, &splices[0]).unwrap();
        assert!(diff.added >= 1);
        assert!(updated.contains("<carrier>FedEx</carrier>"));
        assert!(updated.contains("<name>Mara</name>"));

        let pretty = format_structured_document(&updated, StructuredFormat::Xml).unwrap();
        assert!(pretty.contains("<order id=\"ORD-9\">"));
    }

    #[test]
    fn indexes_validates_and_formats_yaml_and_toml() {
        let yaml = "product: Jinrai\npricing:\n  tiers:\n    - name: Pro\n      annual: 490\n";
        let ydoc = analyze_structured_doc("assumptions.yaml", yaml, StructuredFormat::Yaml);
        assert!(ydoc.validation.is_valid());
        assert!(ydoc.find_node_by_target("pricing.tiers").is_some());
        let yfmt = format_structured_document(yaml, StructuredFormat::Yaml).unwrap();
        assert!(yfmt.contains("product: Jinrai"));

        let toml_src = "[server]\nhost = \"127.0.0.1\"\nport = 8080\n\n[[workers]]\nname = \"alpha\"\n";
        let tdoc = analyze_structured_doc("config.toml", toml_src, StructuredFormat::Toml);
        assert!(tdoc.validation.is_valid());
        assert!(tdoc.find_node_by_target("server.port").is_some());
        assert!(tdoc.find_node_by_target("workers[0].name").is_some());
        let tfmt = format_structured_document(toml_src, StructuredFormat::Toml).unwrap();
        assert!(tfmt.contains("port = 8080"));
    }

    #[test]
    fn targeted_yaml_uses_snippet_only_context_and_preserves_scalar_indent() {
        let yaml = "\
company:
  name: Aether
  city: Portland
channels:
  - name: DTC
    share_pct: 55
  - name: Wholesale
    share_pct: 35
milestones:
  q4:
    peak: 138500
";
        let doc = analyze_structured_doc("assumptions.yaml", yaml, StructuredFormat::Yaml);
        let ctx = build_structured_context_for_llm(
            &doc,
            "Update channels[1].share_pct to 56",
            None,
            true,
        );
        // Must use tight snippet-only mode even on compact files (no full-file dump or unrelated milestones!)
        assert!(ctx.contains("AUTHORITATIVE LIVE ON-DISK STATE"));
        assert!(ctx.contains("Target `channels[1].share_pct`"));
        assert!(ctx.contains("DO NOT emit any code block"));
        assert!(!ctx.contains("#### Full File"));
        assert!(!ctx.contains("peak: 138500"));

        // Value-only scalar splice (`56`) must preserve `    share_pct: ` indentation!
        let val_only = ProposedStructuredSplice {
            rel_path: "assumptions.yaml".into(),
            target: Some("channels[1].share_pct".into()),
            line_range: None,
            replacement: "56".into(),
        };
        let (out1, diff1) = apply_structured_splice(&doc, &val_only).unwrap();
        assert_eq!(diff1.added, 1);
        assert!(out1.contains("    share_pct: 56\n"));
        assert!(out1.contains("    share_pct: 55\n"));

        // Unindented `share_pct: 56` must ALSO preserve `    ` indentation!
        let unindented = ProposedStructuredSplice {
            rel_path: "assumptions.yaml".into(),
            target: Some("channels[1].share_pct".into()),
            line_range: None,
            replacement: "share_pct: 56".into(),
        };
        let (out2, _) = apply_structured_splice(&doc, &unindented).unwrap();
        assert_eq!(out1, out2);

        // Blank separator lines between YAML/TOML sections MUST be preserved across pluck & splice!
        let yaml_with_blanks = "company:\n  name: Aether\n\nunit_economics:\n  margin: 68.4\n\nchannels:\n  - name: DTC\n";
        let bdoc = analyze_structured_doc("assumptions.yaml", yaml_with_blanks, StructuredFormat::Yaml);
        let ue = bdoc.find_node_by_target("unit_economics").unwrap();
        assert_eq!(ue.line_start, 4);
        assert_eq!(ue.line_end, 5);
        let plucked = bdoc.raw[ue.entry_start..ue.byte_end]
            .strip_suffix('\n')
            .unwrap();
        let edited = plucked.replace("68.4", "70.0");
        let (spliced, _) = apply_structured_splice(
            &bdoc,
            &ProposedStructuredSplice {
                rel_path: "assumptions.yaml".into(),
                target: Some("unit_economics".into()),
                line_range: None,
                replacement: edited.clone(),
            },
        )
        .unwrap();
        assert_eq!(
            spliced,
            "company:\n  name: Aether\n\nunit_economics:\n  margin: 70.0\n\nchannels:\n  - name: DTC\n"
        );

        // Trailing blank/whitespace-only lines typed in a plucked snippet MUST NOT accumulate!
        let noisy_edit = format!("{edited}\n    \n\n  \n");
        let (spliced_clean, _) = apply_structured_splice(
            &bdoc,
            &ProposedStructuredSplice {
                rel_path: "assumptions.yaml".into(),
                target: Some("unit_economics".into()),
                line_range: None,
                replacement: noisy_edit,
            },
        )
        .unwrap();
        assert_eq!(spliced_clean, spliced);
    }

    #[test]
    fn indexes_finds_and_splices_markdown_sections_ignoring_code_fences() {
        let md = "\
# Design Concept

Intro paragraph.

## Visual Themes

Palette notes here.

```bash
# not a heading inside code fence
echo ok
```

### Dark Mode

Deep navy surfaces.

## Roadmap

Launch Q3.
";
        let sections = index_markdown_sections(md);
        assert_eq!(sections.len(), 4);
        assert_eq!(sections[0].slug, "#design-concept");
        assert_eq!(sections[1].slug, "#visual-themes");
        assert_eq!(sections[1].line_start, 5);
        assert_eq!(sections[1].line_end, 16);
        assert_eq!(sections[2].slug, "#dark-mode");
        assert_eq!(sections[2].line_start, 14);
        assert_eq!(sections[2].line_end, 16);
        assert_eq!(sections[3].slug, "#roadmap");
        assert_eq!(sections[3].line_start, 18);
        assert_eq!(sections[3].line_end, 20);

        // Slug, bare slug, title, and line queries all resolve cleanly
        assert_eq!(
            find_markdown_section(&sections, "#dark-mode").unwrap().title,
            "Dark Mode"
        );
        assert_eq!(
            find_markdown_section(&sections, "visual-themes").unwrap().slug,
            "#visual-themes"
        );
        assert_eq!(
            find_markdown_section(&sections, "L15").unwrap().slug,
            "#dark-mode"
        );

        // Splice Dark Mode while preserving surrounding sections and blank separators!
        let dark = find_markdown_section(&sections, "#dark-mode").unwrap();
        assert_eq!(dark.snippet(md), "### Dark Mode\n\nDeep navy surfaces.");
        let (updated, diff) = splice_markdown_section(
            md,
            "design_concept.md",
            dark,
            "### Dark Mode\n\nObsidian surfaces with cyan accents.\n\n  \n",
        )
        .unwrap();
        assert!(diff.added > 0 && diff.removed > 0);
        assert!(updated.contains("Obsidian surfaces with cyan accents.\n\n## Roadmap\n"));
        assert!(updated.contains("# not a heading inside code fence"));
    }
}
