//! Hierarchical Document-Order Markdown Structural Tree (`MarkdownTree`).
//!
//! Parses Markdown documents into a real AST with exact UTF-8 byte ranges and 1-based line spans:
//! - Sections (`#`..`######` ATX and `===`/`---` Setext headings) nested by heading level
//! - Document-order mixed children inside every section (intro paragraphs, lists, quotes, code
//!   blocks, pipe tables, and child subheadings all appear as siblings in exact document order)
//! - Nested lists modeled with direct item-to-subitem hierarchy (`list[1]` -> `item[1]` -> `item[2]`)
//! - Dotted hierarchical canonical addresses (`architecture.storage.list[1].item[2]`), while
//!   preserving backward-compatible lookup for legacy `#slug` and `section[slug]` queries.

use std::collections::HashMap;

use crate::structured::{MarkdownParagraph, MarkdownSentence, MarkdownWord, index_paragraph_sentences, index_sentence_words};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarkdownNodeKind {
    Section {
        level: u8,
        title: String,
        slug: String,
    },
    List {
        ordered: bool,
        index: usize,
    },
    ListItem {
        index: usize,
        marker: String,
        indent: usize,
        checked: Option<bool>,
    },
    BlockQuote {
        index: usize,
    },
    CodeBlock {
        lang: Option<String>,
        index: usize,
    },
    Table {
        index: usize,
        headers: Vec<String>,
    },
    TableRow {
        index: usize,
        is_header: bool,
    },
    Paragraph {
        index: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkdownNode {
    pub id: usize,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub kind: MarkdownNodeKind,
    /// Single path segment (e.g., `"architecture"`, `"para[1]"`, `"list[1]"`, `"item[2]"`).
    pub segment: String,
    /// Full hierarchical dotted path (e.g., `"architecture.storage.list[1].item[2]"`).
    pub path: String,
    /// Human-readable short label/preview.
    pub label: String,
    /// 1-based inclusive start line in the full document.
    pub line_start: usize,
    /// 1-based inclusive end line in the full document.
    pub line_end: usize,
    /// Exact UTF-8 byte start in the full document.
    pub byte_start: usize,
    /// Exact UTF-8 byte end in the full document (excluding trailing blank separator lines).
    pub byte_end: usize,
}

impl MarkdownNode {
    pub fn line_span_label(&self) -> String {
        if self.line_start == self.line_end {
            format!("L{}", self.line_start)
        } else {
            format!("L{}–L{}", self.line_start, self.line_end)
        }
    }

    pub fn snippet<'a>(&self, raw: &'a str) -> &'a str {
        let s = self.byte_start.min(raw.len());
        let e = self.byte_end.min(raw.len()).max(s);
        raw[s..e].trim_end_matches(['\r', '\n'])
    }

    pub fn is_section(&self) -> bool {
        matches!(self.kind, MarkdownNodeKind::Section { .. })
    }

    pub fn section_level(&self) -> Option<u8> {
        match self.kind {
            MarkdownNodeKind::Section { level, .. } => Some(level),
            _ => None,
        }
    }

    /// True when this node supports descending into `sentence[N]` -> `word[N]`
    /// (i.e., a `Paragraph` or a leaf `ListItem` with no child sub-items/blocks).
    pub fn supports_prose_descent(&self) -> bool {
        match self.kind {
            MarkdownNodeKind::Paragraph { .. } => true,
            MarkdownNodeKind::ListItem { .. } => self.children.is_empty(),
            _ => false,
        }
    }

    /// Short breadcrumb crumb label when acting as a non-leaf ancestor.
    pub fn ancestor_crumb_label(&self) -> String {
        match &self.kind {
            MarkdownNodeKind::Section { title, .. } => title.clone(),
            _ => self.segment.clone(),
        }
    }

    /// Scannable dropdown row label with visual kind prefix + line span.
    pub fn picker_label(&self) -> String {
        let span = self.line_span_label();
        match &self.kind {
            MarkdownNodeKind::Section { level, title, .. } => {
                let hashes = "#".repeat((*level as usize).clamp(1, 6));
                format!("{hashes} {title}  ({span})")
            }
            MarkdownNodeKind::Paragraph { .. } => {
                format!("¶ {} · {}  ({span})", self.segment, self.label)
            }
            MarkdownNodeKind::List { ordered, .. } => {
                let icon = if *ordered { "1." } else { "•" };
                let n = self.children.len();
                let noun = if n == 1 { "item" } else { "items" };
                format!("{icon} {} ({n} {noun})  ({span})", self.segment)
            }
            MarkdownNodeKind::ListItem { checked, .. } => {
                let icon = match checked {
                    Some(true) => "☑",
                    Some(false) => "☐",
                    None => "•",
                };
                if self.children.is_empty() {
                    format!("{icon} {} · {}  ({span})", self.segment, self.label)
                } else {
                    let n = self.children.len();
                    format!("{icon} {} · {} (+{n})  ({span})", self.segment, self.label)
                }
            }
            MarkdownNodeKind::BlockQuote { .. } => {
                format!("> {} · {}  ({span})", self.segment, self.label)
            }
            MarkdownNodeKind::CodeBlock { lang, .. } => {
                if let Some(l) = lang.as_deref().filter(|s| !s.is_empty()) {
                    format!("</> {} ({l})  ({span})", self.segment)
                } else {
                    format!("</> {}  ({span})", self.segment)
                }
            }
            MarkdownNodeKind::Table { headers, .. } => {
                let cols = headers.len();
                let rows = self.children.len();
                format!("▦ {} ({cols}×{rows})  ({span})", self.segment)
            }
            MarkdownNodeKind::TableRow { is_header, .. } => {
                let tag = if *is_header { "hdr" } else { "row" };
                format!("▦ {} ({tag}) · {}  ({span})", self.segment, self.label)
            }
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MarkdownTree {
    pub nodes: Vec<MarkdownNode>,
    pub roots: Vec<usize>,
}

impl MarkdownTree {
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn get(&self, id: usize) -> Option<&MarkdownNode> {
        self.nodes.get(id)
    }

    /// Returns the ancestor chain `[root_id, ..., node_id]` from document root down to `node_id`.
    pub fn ancestor_chain(&self, node_id: usize) -> Vec<usize> {
        if node_id >= self.nodes.len() {
            return Vec::new();
        }
        let mut chain = Vec::new();
        let mut cur = Some(node_id);
        while let Some(id) = cur {
            chain.push(id);
            cur = self.nodes.get(id).and_then(|n| n.parent);
        }
        chain.reverse();
        chain
    }

    /// Returns the direct sibling slice containing `node_id` (or `roots` when `parent == None`).
    pub fn siblings_of(&self, node_id: usize) -> &[usize] {
        match self.nodes.get(node_id).and_then(|n| n.parent) {
            Some(pid) => self
                .nodes
                .get(pid)
                .map(|p| p.children.as_slice())
                .unwrap_or(&[]),
            None => &self.roots,
        }
    }

    /// Returns the direct children of `parent_id`, or `roots` when `parent_id == None`.
    pub fn children_of(&self, parent_id: Option<usize>) -> &[usize] {
        match parent_id {
            Some(pid) => self
                .nodes
                .get(pid)
                .map(|p| p.children.as_slice())
                .unwrap_or(&[]),
            None => &self.roots,
        }
    }

    /// Returns all `Section` nodes in document order.
    pub fn sections(&self) -> impl Iterator<Item = &MarkdownNode> {
        self.nodes.iter().filter(|n| n.is_section())
    }

    /// Returns a `MarkdownParagraph`-compatible view of a leaf `Paragraph` or leaf `ListItem`
    /// so `index_paragraph_sentences` and `index_sentence_words` work seamlessly with exact
    /// document-relative UTF-8 byte offsets.
    pub fn prose_paragraph_for_node(&self, node_id: usize, raw: &str) -> Option<MarkdownParagraph> {
        let node = self.nodes.get(node_id)?;
        if !node.supports_prose_descent() {
            return None;
        }
        let mut bs = node.byte_start.min(raw.len());
        let be = node.byte_end.min(raw.len()).max(bs);
        if matches!(node.kind, MarkdownNodeKind::ListItem { .. }) {
            // Advance past leading indent + list marker + optional `[x] ` checkbox so sentence/word
            // indexing starts on the item's actual prose while keeping exact document byte offsets.
            let slice = &raw[bs..be];
            let skip = list_item_prefix_byte_len(slice);
            bs = (bs + skip).min(be);
        }
        let txt = &raw[bs..be];
        if txt.trim().is_empty() {
            return None;
        }
        Some(MarkdownParagraph {
            index: 1,
            line_start: node.line_start,
            line_end: node.line_end,
            byte_start: bs,
            byte_end: be,
            preview: compact_md_preview(txt, 56),
        })
    }

    /// Indexes sentences inside a leaf `Paragraph` or `ListItem`.
    pub fn sentences_for_node(&self, node_id: usize, raw: &str) -> Vec<MarkdownSentence> {
        self.prose_paragraph_for_node(node_id, raw)
            .map(|p| index_paragraph_sentences(raw, &p))
            .unwrap_or_default()
    }

    /// Indexes words inside a specific 1-based sentence of a leaf `Paragraph` or `ListItem`.
    pub fn words_for_node_sentence(
        &self,
        node_id: usize,
        sent_1b: usize,
        raw: &str,
    ) -> Vec<MarkdownWord> {
        let sents = self.sentences_for_node(node_id, raw);
        let Some(sent) = sents.get(sent_1b.saturating_sub(1)) else {
            return Vec::new();
        };
        index_sentence_words(raw, sent)
    }

    /// Resolves a Markdown node by:
    /// 1. Exact hierarchical dotted path (e.g. `architecture.storage.list[1].item[2]`, accepting
    ///    `paragraph[N]` as alias for `para[N]` and `section[slug]` / `#slug` segments)
    /// 2. 1-based line number (`L42`, `line 42`) — returns the deepest node containing that line
    /// 3. Legacy flat `#slug`, `section[slug]`, or bare section slug / title match
    /// 4. 1-based flat section index (`section[2]`)
    pub fn resolve(&self, query: &str) -> Option<&MarkdownNode> {
        let raw_q = query.trim();
        if raw_q.is_empty() || self.nodes.is_empty() {
            return None;
        }
        let norm_path = normalize_markdown_path_query(raw_q);

        // 1. Exact canonical dotted path match
        if let Some(n) = self
            .nodes
            .iter()
            .find(|n| n.path.eq_ignore_ascii_case(&norm_path))
        {
            return Some(n);
        }

        // 2. Line lookup (`L42` / `line 42`) -> deepest enclosing node
        let low = raw_q.to_ascii_lowercase();
        let line_num_opt = low
            .strip_prefix("line ")
            .or_else(|| low.strip_prefix('l'))
            .and_then(|rest| rest.trim().parse::<usize>().ok());
        if let Some(line_num) = line_num_opt {
            return self
                .nodes
                .iter()
                .filter(|n| line_num >= n.line_start && line_num <= n.line_end)
                .min_by_key(|n| (n.line_end.saturating_sub(n.line_start), usize::MAX - n.id));
        }

        // 3. Explicit legacy `section[N]` 1-based index
        if let Some(inner) = low
            .strip_prefix("section[")
            .and_then(|s| s.strip_suffix(']'))
            && let Ok(n1) = inner.trim().parse::<usize>()
            && n1 >= 1
        {
            return self.sections().nth(n1 - 1);
        }

        // 4. Suffix dotted path match (e.g. `storage.list[1]` when under `# Architecture`)
        let suffix_dot = format!(".{norm_path}");
        if let Some(n) = self
            .nodes
            .iter()
            .find(|n| n.path.to_ascii_lowercase().ends_with(&suffix_dot))
        {
            return Some(n);
        }

        // 5. Legacy flat `#slug` / bare slug / title match across sections
        let bare = norm_path.trim_start_matches('#');
        // Handle legacy disambiguated `#slug-2` when two sections in different subtrees share a slug
        if let Some((base_slug, nth)) = parse_trailing_dash_index(bare)
            && nth >= 2
        {
            if let Some(sec) = self
                .sections()
                .filter(|n| matches!(&n.kind, MarkdownNodeKind::Section { slug, .. } if slug == base_slug))
                .nth(nth - 1)
            {
                return Some(sec);
            }
        }
        if let Some(sec) = self.sections().find(|n| {
            matches!(&n.kind, MarkdownNodeKind::Section { slug, .. } if slug.eq_ignore_ascii_case(bare))
        }) {
            return Some(sec);
        }
        let title_slug = markdown_node_slug(raw_q.trim_start_matches('#'));
        if let Some(sec) = self.sections().find(|n| {
            matches!(&n.kind, MarkdownNodeKind::Section { slug, title, .. }
                if slug.eq_ignore_ascii_case(&title_slug) || title.eq_ignore_ascii_case(raw_q))
        }) {
            return Some(sec);
        }
        self.sections().find(|n| {
            matches!(&n.kind, MarkdownNodeKind::Section { title, .. }
                if title.to_ascii_lowercase().contains(&low))
        })
    }

    /// Resolves a Markdown path that may optionally end with `.sentence[N]` and/or `.word[N]`
    /// (or `.sentence[A..B]`, `.word[A..B]`), returning the node ID + optional sentence/word ranges.
    pub fn resolve_with_prose_tail(
        &self,
        query: &str,
    ) -> Option<(usize, Option<(usize, usize)>, Option<(usize, usize)>)> {
        let norm = normalize_markdown_path_query(query.trim());
        if norm.is_empty() {
            return None;
        }
        let parts: Vec<&str> = norm.split('.').collect();
        let mut end = parts.len();
        let mut word_range: Option<(usize, usize)> = None;
        let mut sent_range: Option<(usize, usize)> = None;
        if end > 0
            && let Some(r) = parse_indexed_range(parts[end - 1], "word")
        {
            word_range = Some(r);
            end -= 1;
        }
        if end > 0
            && let Some(r) = parse_indexed_range(parts[end - 1], "sentence")
                .or_else(|| parse_indexed_range(parts[end - 1], "sent"))
        {
            sent_range = Some(r);
            end -= 1;
        }
        if end == 0 {
            // Bare `sentence[N]` / `word[N]` without explicit block: target first prose leaf
            let first_prose = self.nodes.iter().find(|n| n.supports_prose_descent())?;
            return Some((first_prose.id, sent_range, word_range));
        }
        let node_query = parts[..end].join(".");
        let node = self.resolve(&node_query)?;
        Some((node.id, sent_range, word_range))
    }

    /// Extracts `(byte_start, byte_end, snippet)` for a node or a sentence/word range inside a
    /// leaf `Paragraph`/`ListItem`.
    pub fn slice_for_node_target(
        &self,
        node_id: usize,
        sent_range: Option<(usize, usize)>,
        word_range: Option<(usize, usize)>,
        raw: &str,
    ) -> Option<(usize, usize, String)> {
        let node = self.get(node_id)?;
        if sent_range.is_none() && word_range.is_none() {
            let bs = node.byte_start.min(raw.len());
            let be = node.byte_end.min(raw.len()).max(bs);
            return Some((bs, be, node.snippet(raw).to_string()));
        }
        let sents = self.sentences_for_node(node_id, raw);
        if sents.is_empty() {
            return None;
        }
        if let Some((w1, w2)) = word_range {
            let s_idx = sent_range.map(|(s1, _)| s1).unwrap_or(1);
            let words = self.words_for_node_sentence(node_id, s_idx, raw);
            if w1 == 0 || w2 < w1 || w2 > words.len() {
                return None;
            }
            let bs = words[w1 - 1].byte_start;
            let be = words[w2 - 1].byte_end;
            return Some((bs, be, raw.get(bs..be)?.to_string()));
        }
        if let Some((s1, s2)) = sent_range {
            if s1 == 0 || s2 < s1 || s2 > sents.len() {
                return None;
            }
            let bs = sents[s1 - 1].byte_start;
            let be = sents[s2 - 1].byte_end;
            return Some((bs, be, raw.get(bs..be)?.to_string()));
        }
        None
    }
}

/// Surgically splices an edited Markdown node (section, list, list item, paragraph, code block,
/// table, table row, blockquote, or prose sentence/word span) back into `raw` at exact UTF-8 byte
/// offsets while preserving whether the original span ended with a newline.
pub fn splice_markdown_node(
    raw: &str,
    rel_path: &str,
    byte_start: usize,
    byte_end: usize,
    replacement: &str,
) -> anyhow::Result<(String, crate::workspace::DiffSummary)> {
    if byte_start > byte_end
        || byte_end > raw.len()
        || !raw.is_char_boundary(byte_start)
        || !raw.is_char_boundary(byte_end)
    {
        return Err(anyhow::anyhow!(
            "Invalid Markdown node splice byte range {byte_start}..{byte_end} for `{rel_path}`"
        ));
    }
    let orig = &raw[byte_start..byte_end];
    let trailing_nl = if orig.ends_with("\r\n") {
        "\r\n"
    } else if orig.ends_with('\n') {
        "\n"
    } else {
        ""
    };
    let cleaned = replacement.trim_end_matches(['\r', '\n']);
    let mut next = String::with_capacity(raw.len() + cleaned.len() + trailing_nl.len());
    next.push_str(&raw[..byte_start]);
    next.push_str(cleaned);
    next.push_str(trailing_nl);
    next.push_str(&raw[byte_end..]);
    let diff = crate::workspace::unified_diff(raw, &next, rel_path);
    Ok((next, diff))
}

/// Parses a Markdown document into a true document-order hierarchical `MarkdownTree`.
pub fn parse_markdown_tree(raw: &str) -> MarkdownTree {
    if raw.is_empty() {
        return MarkdownTree::default();
    }
    let lines = split_doc_lines(raw);
    if lines.is_empty() {
        return MarkdownTree::default();
    }

    let mut builder = TreeBuilder::new(raw, &lines);
    let mut i = 0usize;

    // Skip optional YAML frontmatter (`---` on line 1 through closing `---` / `...`)
    if lines[0].text.trim() == "---" {
        if let Some(close_idx) = (1..lines.len()).find(|&k| {
            let t = lines[k].text.trim();
            t == "---" || t == "..."
        }) {
            i = close_idx + 1;
        }
    }

    builder.parse_range(i, lines.len(), None, true);
    builder.finish()
}

#[derive(Clone, Copy)]
struct DocLine<'a> {
    line_1b: usize,
    byte_start: usize,
    /// Byte end excluding trailing `\r\n` / `\n`.
    byte_end_no_nl: usize,
    /// Byte end including trailing newline (exact slice end in `raw`).
    byte_end_incl_nl: usize,
    text: &'a str,
}

fn split_doc_lines<'a>(raw: &'a str) -> Vec<DocLine<'a>> {
    let mut out = Vec::new();
    let mut offset = 0usize;
    for (idx, chunk) in raw.split_inclusive('\n').enumerate() {
        let start = offset;
        offset += chunk.len();
        let text = chunk.trim_end_matches(['\r', '\n']);
        out.push(DocLine {
            line_1b: idx + 1,
            byte_start: start,
            byte_end_no_nl: start + text.len(),
            byte_end_incl_nl: offset,
            text,
        });
    }
    out
}

#[derive(Default)]
struct SiblingCounters {
    section_slugs: HashMap<String, usize>,
    para: usize,
    list: usize,
    item: usize,
    quote: usize,
    code: usize,
    table: usize,
}

struct TreeBuilder<'a> {
    raw: &'a str,
    lines: &'a [DocLine<'a>],
    nodes: Vec<MarkdownNode>,
    roots: Vec<usize>,
    /// Open section stack `(heading_level, node_id)`.
    sec_stack: Vec<(u8, usize)>,
    /// Per-parent (`None` = doc root, `Some(id)` = parent node) sibling counters.
    counters: HashMap<Option<usize>, SiblingCounters>,
}

impl<'a> TreeBuilder<'a> {
    fn new(raw: &'a str, lines: &'a [DocLine<'a>]) -> Self {
        Self {
            raw,
            lines,
            nodes: Vec::new(),
            roots: Vec::new(),
            sec_stack: Vec::new(),
            counters: HashMap::new(),
        }
    }

    fn alloc_node(
        &mut self,
        parent: Option<usize>,
        kind: MarkdownNodeKind,
        segment: String,
        label: String,
        line_start: usize,
        line_end: usize,
        byte_start: usize,
        byte_end: usize,
    ) -> usize {
        let id = self.nodes.len();
        let path = match parent.and_then(|pid| self.nodes.get(pid)) {
            Some(p) => format!("{}.{segment}", p.path),
            None => segment.clone(),
        };
        self.nodes.push(MarkdownNode {
            id,
            parent,
            children: Vec::new(),
            kind,
            segment,
            path,
            label,
            line_start,
            line_end,
            byte_start,
            byte_end,
        });
        if let Some(pid) = parent {
            if let Some(p) = self.nodes.get_mut(pid) {
                p.children.push(id);
            }
        } else {
            self.roots.push(id);
        }
        id
    }

    fn next_section_slug(&mut self, parent: Option<usize>, title: &str) -> String {
        let base = markdown_node_slug(title);
        let ctr = self.counters.entry(parent).or_default();
        let count = ctr.section_slugs.entry(base.clone()).or_insert(0);
        *count += 1;
        if *count == 1 {
            base
        } else {
            format!("{base}-{count}")
        }
    }

    fn close_sections_at_or_below(&mut self, incoming_level: u8, end_line_excl: usize) {
        while let Some(&(top_lvl, top_id)) = self.sec_stack.last() {
            if top_lvl >= incoming_level {
                self.sec_stack.pop();
                self.finalize_section_span(top_id, end_line_excl);
            } else {
                break;
            }
        }
    }

    fn finalize_section_span(&mut self, sec_id: usize, end_line_excl: usize) {
        let start_idx = self.nodes[sec_id].line_start.saturating_sub(1);
        let mut last_idx = end_line_excl.saturating_sub(1).max(start_idx);
        while last_idx > start_idx && self.lines[last_idx].text.trim().is_empty() {
            last_idx -= 1;
        }
        self.nodes[sec_id].line_end = self.lines[last_idx].line_1b;
        self.nodes[sec_id].byte_end = self.lines[last_idx].byte_end_incl_nl;
    }

    fn current_container(&self, fixed_parent: Option<usize>) -> Option<usize> {
        if fixed_parent.is_some() {
            fixed_parent
        } else {
            self.sec_stack.last().map(|&(_, id)| id)
        }
    }

    fn parse_range(
        &mut self,
        start: usize,
        end: usize,
        fixed_parent: Option<usize>,
        allow_headings: bool,
    ) {
        let mut i = start;
        while i < end {
            let line = self.lines[i];
            let trimmed = line.text.trim_start();

            if trimmed.is_empty() {
                i += 1;
                continue;
            }

            // 1. ATX Heading (`#`..`######`)
            if allow_headings
                && let Some((lvl, title)) = parse_atx_heading_line(trimmed)
            {
                self.close_sections_at_or_below(lvl, i);
                let parent = self.sec_stack.last().map(|&(_, id)| id);
                let slug = self.next_section_slug(parent, &title);
                let id = self.alloc_node(
                    parent,
                    MarkdownNodeKind::Section {
                        level: lvl,
                        title: title.clone(),
                        slug: slug.clone(),
                    },
                    slug,
                    title,
                    line.line_1b,
                    line.line_1b,
                    line.byte_start,
                    line.byte_end_incl_nl,
                );
                self.sec_stack.push((lvl, id));
                i += 1;
                continue;
            }

            // 2. Setext Heading (`Title\n===` or `Title\n---`)
            if allow_headings
                && i + 1 < end
                && !is_thematic_break(trimmed)
                && parse_list_marker(line.text).is_none()
                && !trimmed.starts_with('>')
                && !is_fence_open(trimmed).is_some()
                && let Some(lvl) = parse_setext_underline(self.lines[i + 1].text.trim())
            {
                let title = trimmed.trim().to_string();
                if !title.is_empty() {
                    self.close_sections_at_or_below(lvl, i);
                    let parent = self.sec_stack.last().map(|&(_, id)| id);
                    let slug = self.next_section_slug(parent, &title);
                    let id = self.alloc_node(
                        parent,
                        MarkdownNodeKind::Section {
                            level: lvl,
                            title: title.clone(),
                            slug: slug.clone(),
                        },
                        slug,
                        title,
                        line.line_1b,
                        self.lines[i + 1].line_1b,
                        line.byte_start,
                        self.lines[i + 1].byte_end_incl_nl,
                    );
                    self.sec_stack.push((lvl, id));
                    i += 2;
                    continue;
                }
            }

            // 3. Thematic break (`---`, `***`, `___`) — skip as separator
            if is_thematic_break(trimmed) {
                i += 1;
                continue;
            }

            // 4. Fenced Code Block (` ``` ` / `~~~`)
            if let Some((fch, flen, lang)) = is_fence_open(trimmed) {
                let block_start = i;
                i += 1;
                while i < end {
                    let t = self.lines[i].text.trim_start();
                    let run = t.chars().take_while(|&c| c == fch).count();
                    if run >= flen && t[run..].trim().is_empty() {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                let last = i.saturating_sub(1);
                let parent = self.current_container(fixed_parent);
                let ctr = self.counters.entry(parent).or_default();
                ctr.code += 1;
                let idx = ctr.code;
                let seg = format!("code[{idx}]");
                let lbl = lang.clone().unwrap_or_else(|| "code".to_string());
                self.alloc_node(
                    parent,
                    MarkdownNodeKind::CodeBlock { lang, index: idx },
                    seg,
                    lbl,
                    self.lines[block_start].line_1b,
                    self.lines[last].line_1b,
                    self.lines[block_start].byte_start,
                    self.lines[last].byte_end_no_nl,
                );
                continue;
            }

            // 5. GFM Pipe Table (`| ... |` + delimiter line `| --- |`)
            if i + 1 < end
                && looks_like_table_row(trimmed)
                && is_table_delimiter_row(self.lines[i + 1].text.trim())
            {
                let tbl_start = i;
                let headers = split_table_cells(trimmed);
                let mut row_lines: Vec<(usize, bool)> = vec![(i, true)];
                i += 2; // skip header + delimiter
                while i < end {
                    let t = self.lines[i].text.trim();
                    if t.is_empty() || !looks_like_table_row(t) {
                        break;
                    }
                    row_lines.push((i, false));
                    i += 1;
                }
                let last = i.saturating_sub(1);
                let parent = self.current_container(fixed_parent);
                let ctr = self.counters.entry(parent).or_default();
                ctr.table += 1;
                let idx = ctr.table;
                let seg = format!("table[{idx}]");
                let lbl = headers.join(" | ");
                let tbl_id = self.alloc_node(
                    parent,
                    MarkdownNodeKind::Table {
                        index: idx,
                        headers,
                    },
                    seg,
                    compact_md_preview(&lbl, 56),
                    self.lines[tbl_start].line_1b,
                    self.lines[last].line_1b,
                    self.lines[tbl_start].byte_start,
                    self.lines[last].byte_end_no_nl,
                );
                for (r_pos, (line_idx, is_header)) in row_lines.into_iter().enumerate() {
                    let r_num = r_pos + 1;
                    let rl = self.lines[line_idx];
                    let cells_preview = split_table_cells(rl.text.trim()).join(" | ");
                    self.alloc_node(
                        Some(tbl_id),
                        MarkdownNodeKind::TableRow {
                            index: r_num,
                            is_header,
                        },
                        format!("row[{r_num}]"),
                        compact_md_preview(&cells_preview, 56),
                        rl.line_1b,
                        rl.line_1b,
                        rl.byte_start,
                        rl.byte_end_no_nl,
                    );
                }
                continue;
            }

            // 6. BlockQuote (`> ...`)
            if trimmed.starts_with('>') {
                let q_start = i;
                i += 1;
                while i < end {
                    let t = self.lines[i].text.trim_start();
                    if t.starts_with('>') {
                        i += 1;
                    } else if t.is_empty() {
                        break;
                    } else if parse_atx_heading_line(t).is_some()
                        || is_fence_open(t).is_some()
                        || parse_list_marker(self.lines[i].text).is_some()
                        || is_thematic_break(t)
                    {
                        break;
                    } else {
                        // Lazy blockquote continuation line
                        i += 1;
                    }
                }
                let last = i.saturating_sub(1);
                let parent = self.current_container(fixed_parent);
                let ctr = self.counters.entry(parent).or_default();
                ctr.quote += 1;
                let idx = ctr.quote;
                let seg = format!("quote[{idx}]");
                let raw_q = &self.raw[self.lines[q_start].byte_start..self.lines[last].byte_end_no_nl];
                let preview_text: String = raw_q
                    .lines()
                    .map(|l| l.trim_start().trim_start_matches('>').trim())
                    .collect::<Vec<_>>()
                    .join(" ");
                self.alloc_node(
                    parent,
                    MarkdownNodeKind::BlockQuote { index: idx },
                    seg,
                    compact_md_preview(&preview_text, 56),
                    self.lines[q_start].line_1b,
                    self.lines[last].line_1b,
                    self.lines[q_start].byte_start,
                    self.lines[last].byte_end_no_nl,
                );
                continue;
            }

            // 7. List (Bullet `-`/`*`/`+` or Ordered `1.`/`1)`) with direct nested item-to-subitem!
            if let Some(first_marker) = parse_list_marker(line.text) {
                let list_start = i;
                let parent = self.current_container(fixed_parent);
                let ctr = self.counters.entry(parent).or_default();
                ctr.list += 1;
                let list_idx = ctr.list;
                let list_id = self.alloc_node(
                    parent,
                    MarkdownNodeKind::List {
                        ordered: first_marker.ordered,
                        index: list_idx,
                    },
                    format!("list[{list_idx}]"),
                    String::new(),
                    line.line_1b,
                    line.line_1b,
                    line.byte_start,
                    line.byte_end_no_nl,
                );

                // Stack of active open ListItems: `(indent_cols, node_id)`.
                let mut item_stack: Vec<(usize, usize)> = Vec::new();
                let mut last_content_line = list_start;

                while i < end {
                    let cur = self.lines[i];
                    let cur_trim = cur.text.trim_start();
                    if cur_trim.is_empty() {
                        // Look ahead past blank lines: stay in list ONLY if the next non-blank line
                        // is another list item (compatible or indented) or an indented continuation!
                        let mut peek = i + 1;
                        while peek < end && self.lines[peek].text.trim().is_empty() {
                            peek += 1;
                        }
                        if peek >= end {
                            break;
                        }
                        let next_line = self.lines[peek].text;
                        let next_indent = leading_indent_cols(next_line);
                        let continues_list = if let Some(nm) = parse_list_marker(next_line) {
                            nm.indent > first_marker.indent || nm.ordered == first_marker.ordered
                        } else {
                            // Indented continuation paragraph inside an open list item
                            item_stack
                                .last()
                                .is_some_and(|&(top_ind, _)| next_indent > top_ind)
                                && parse_atx_heading_line(next_line.trim_start()).is_none()
                        };
                        if !continues_list {
                            break;
                        }
                        i = peek;
                        continue;
                    }

                    // A heading, thematic break, or top-level fence always ends the list
                    if (allow_headings && parse_atx_heading_line(cur_trim).is_some())
                        || is_thematic_break(cur_trim)
                    {
                        break;
                    }

                    if let Some(m) = parse_list_marker(cur.text) {
                        // Different list kind at root indent starts a sibling list instead
                        if m.indent <= first_marker.indent
                            && m.ordered != first_marker.ordered
                            && i > list_start
                        {
                            break;
                        }
                        while let Some(&(top_ind, _)) = item_stack.last() {
                            if top_ind >= m.indent {
                                item_stack.pop();
                            } else {
                                break;
                            }
                        }
                        let item_parent = item_stack.last().map(|&(_, id)| id).unwrap_or(list_id);
                        let ictr = self.counters.entry(Some(item_parent)).or_default();
                        ictr.item += 1;
                        let item_idx = ictr.item;
                        let rest_text = &cur.text[m.content_byte_offset.min(cur.text.len())..];
                        let item_id = self.alloc_node(
                            Some(item_parent),
                            MarkdownNodeKind::ListItem {
                                index: item_idx,
                                marker: m.marker,
                                indent: m.indent,
                                checked: m.checked,
                            },
                            format!("item[{item_idx}]"),
                            compact_md_preview(rest_text, 56),
                            cur.line_1b,
                            cur.line_1b,
                            cur.byte_start,
                            cur.byte_end_no_nl,
                        );
                        // Extend all enclosing open ListItems' spans to include this nested child
                        for &(_, anc_id) in &item_stack {
                            self.nodes[anc_id].line_end = cur.line_1b;
                            self.nodes[anc_id].byte_end = cur.byte_end_no_nl;
                        }
                        item_stack.push((m.indent, item_id));
                        last_content_line = i;
                        i += 1;
                        continue;
                    }

                    // Fenced code block indented inside a list item
                    if let Some((fch, flen, _)) = is_fence_open(cur_trim) {
                        let cur_ind = leading_indent_cols(cur.text);
                        if item_stack
                            .last()
                            .is_some_and(|&(top_ind, _)| cur_ind > top_ind)
                        {
                            i += 1;
                            while i < end {
                                let t = self.lines[i].text.trim_start();
                                let run = t.chars().take_while(|&c| c == fch).count();
                                last_content_line = i;
                                i += 1;
                                if run >= flen && t[run..].trim().is_empty() {
                                    break;
                                }
                            }
                            let end_l = self.lines[last_content_line];
                            for &(_, anc_id) in &item_stack {
                                self.nodes[anc_id].line_end = end_l.line_1b;
                                self.nodes[anc_id].byte_end = end_l.byte_end_no_nl;
                            }
                            continue;
                        } else {
                            break;
                        }
                    }

                    // Continuation line inside current list item (wrapped text or indented line)
                    let cur_ind = leading_indent_cols(cur.text);
                    let in_item = !item_stack.is_empty()
                        && (cur_ind > 0
                            || (!cur_trim.starts_with('>')
                                && !looks_like_table_row(cur_trim)));
                    if in_item {
                        for &(_, anc_id) in &item_stack {
                            self.nodes[anc_id].line_end = cur.line_1b;
                            self.nodes[anc_id].byte_end = cur.byte_end_no_nl;
                        }
                        last_content_line = i;
                        i += 1;
                        continue;
                    }
                    break;
                }

                let end_l = self.lines[last_content_line];
                self.nodes[list_id].line_end = end_l.line_1b;
                self.nodes[list_id].byte_end = end_l.byte_end_no_nl;
                let item_count = self.nodes[list_id].children.len();
                self.nodes[list_id].label = format!(
                    "{item_count} {}",
                    if item_count == 1 { "item" } else { "items" }
                );
                continue;
            }

            // 8. Prose Paragraph (consumes lines until blank line or next block opener)
            let p_start = i;
            i += 1;
            while i < end {
                let t = self.lines[i].text.trim_start();
                if t.is_empty() {
                    break;
                }
                if (allow_headings && parse_atx_heading_line(t).is_some())
                    || is_thematic_break(t)
                    || is_fence_open(t).is_some()
                    || t.starts_with('>')
                    || parse_list_marker(self.lines[i].text).is_some()
                {
                    break;
                }
                if i + 1 < end
                    && looks_like_table_row(t)
                    && is_table_delimiter_row(self.lines[i + 1].text.trim())
                {
                    break;
                }
                // Stop before a Setext heading line (so the next loop iteration parses the heading)
                if allow_headings
                    && i + 1 < end
                    && parse_setext_underline(self.lines[i + 1].text.trim()).is_some()
                {
                    break;
                }
                i += 1;
            }
            let last = i.saturating_sub(1);
            let parent = self.current_container(fixed_parent);
            let ctr = self.counters.entry(parent).or_default();
            ctr.para += 1;
            let idx = ctr.para;
            let seg = format!("para[{idx}]");
            let p_raw = &self.raw[self.lines[p_start].byte_start..self.lines[last].byte_end_no_nl];
            self.alloc_node(
                parent,
                MarkdownNodeKind::Paragraph { index: idx },
                seg,
                compact_md_preview(p_raw, 56),
                self.lines[p_start].line_1b,
                self.lines[last].line_1b,
                self.lines[p_start].byte_start,
                self.lines[last].byte_end_no_nl,
            );
        }
    }

    fn finish(mut self) -> MarkdownTree {
        let total = self.lines.len();
        self.close_sections_at_or_below(0, total);
        MarkdownTree {
            nodes: self.nodes,
            roots: self.roots,
        }
    }
}

struct ParsedListMarker {
    indent: usize,
    ordered: bool,
    marker: String,
    checked: Option<bool>,
    content_byte_offset: usize,
}

fn leading_indent_cols(line: &str) -> usize {
    let mut cols = 0usize;
    for ch in line.chars() {
        match ch {
            ' ' => cols += 1,
            '\t' => cols += 4,
            _ => break,
        }
    }
    cols
}

fn parse_list_marker(line: &str) -> Option<ParsedListMarker> {
    let bytes = line.as_bytes();
    let mut pos = 0usize;
    let mut indent = 0usize;
    while pos < bytes.len() {
        match bytes[pos] {
            b' ' => {
                indent += 1;
                pos += 1;
            }
            b'\t' => {
                indent += 4;
                pos += 1;
            }
            _ => break,
        }
    }
    if pos >= bytes.len() {
        return None;
    }
    let rest = &line[pos..];
    // Reject thematic breaks (`- - -`, `* * *`)
    if is_thematic_break(rest) {
        return None;
    }
    let (ordered, marker_len) = match bytes[pos] {
        b'-' | b'*' | b'+' => {
            if pos + 1 < bytes.len() && (bytes[pos + 1] == b' ' || bytes[pos + 1] == b'\t') {
                (false, 1)
            } else {
                return None;
            }
        }
        b'0'..=b'9' => {
            let mut d = pos;
            while d < bytes.len() && bytes[d].is_ascii_digit() && d - pos < 9 {
                d += 1;
            }
            if d > pos
                && d + 1 < bytes.len()
                && (bytes[d] == b'.' || bytes[d] == b')')
                && (bytes[d + 1] == b' ' || bytes[d + 1] == b'\t')
            {
                (true, (d + 1) - pos)
            } else {
                return None;
            }
        }
        _ => return None,
    };
    let marker = line[pos..pos + marker_len].to_string();
    let mut content_off = pos + marker_len;
    while content_off < bytes.len()
        && (bytes[content_off] == b' ' || bytes[content_off] == b'\t')
    {
        content_off += 1;
    }
    let mut checked = None;
    let after = &line[content_off..];
    if let Some(ch_rest) = after.strip_prefix("[ ]")
        && (ch_rest.is_empty() || ch_rest.starts_with(' ') || ch_rest.starts_with('\t'))
    {
        checked = Some(false);
        content_off += 3;
        while content_off < bytes.len()
            && (bytes[content_off] == b' ' || bytes[content_off] == b'\t')
        {
            content_off += 1;
        }
    } else if let Some(ch_rest) = after
        .strip_prefix("[x]")
        .or_else(|| after.strip_prefix("[X]"))
        && (ch_rest.is_empty() || ch_rest.starts_with(' ') || ch_rest.starts_with('\t'))
    {
        checked = Some(true);
        content_off += 3;
        while content_off < bytes.len()
            && (bytes[content_off] == b' ' || bytes[content_off] == b'\t')
        {
            content_off += 1;
        }
    }
    Some(ParsedListMarker {
        indent,
        ordered,
        marker,
        checked,
        content_byte_offset: content_off,
    })
}

fn list_item_prefix_byte_len(slice: &str) -> usize {
    let first_line = slice.split('\n').next().unwrap_or(slice);
    parse_list_marker(first_line)
        .map(|m| m.content_byte_offset)
        .unwrap_or(0)
}

fn parse_atx_heading_line(trimmed: &str) -> Option<(u8, String)> {
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = &trimmed[hashes..];
    if !rest.is_empty() && !rest.starts_with(' ') && !rest.starts_with('\t') {
        return None;
    }
    let mut title = rest.trim();
    if let Some(without_hashes) = title.strip_suffix('#') {
        let stripped = without_hashes.trim_end_matches('#');
        if stripped.is_empty() || stripped.ends_with(' ') || stripped.ends_with('\t') {
            title = stripped.trim();
        }
    }
    if title.is_empty() {
        return None;
    }
    Some((hashes as u8, title.to_string()))
}

fn parse_setext_underline(trimmed: &str) -> Option<u8> {
    if trimmed.len() < 2 {
        return None;
    }
    if trimmed.bytes().all(|b| b == b'=') {
        Some(1)
    } else if trimmed.bytes().all(|b| b == b'-') {
        Some(2)
    } else {
        None
    }
}

fn is_thematic_break(trimmed: &str) -> bool {
    let non_ws: Vec<u8> = trimmed
        .bytes()
        .filter(|&b| b != b' ' && b != b'\t')
        .collect();
    if non_ws.len() < 3 {
        return false;
    }
    let first = non_ws[0];
    matches!(first, b'-' | b'*' | b'_') && non_ws.iter().all(|&b| b == first)
}

fn is_fence_open(trimmed: &str) -> Option<(char, usize, Option<String>)> {
    if !trimmed.starts_with("```") && !trimmed.starts_with("~~~") {
        return None;
    }
    let fch = trimmed.chars().next()?;
    let flen = trimmed.chars().take_while(|&c| c == fch).count();
    if flen < 3 {
        return None;
    }
    let info = trimmed[flen..].trim();
    // Backtick info strings cannot contain backticks (CommonMark rule)
    if fch == '`' && info.contains('`') {
        return None;
    }
    let lang = info
        .split_whitespace()
        .next()
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    Some((fch, flen, lang))
}

fn looks_like_table_row(trimmed: &str) -> bool {
    trimmed.contains('|') && trimmed.trim_matches('|').chars().any(|c| !c.is_whitespace())
}

fn is_table_delimiter_row(trimmed: &str) -> bool {
    if !trimmed.contains('|') || !trimmed.contains('-') {
        return false;
    }
    let cells = split_table_cells(trimmed);
    !cells.is_empty()
        && cells.iter().all(|c| {
            let s = c.trim();
            !s.is_empty()
                && s.contains('-')
                && s.bytes().all(|b| matches!(b, b'-' | b':' | b' '))
        })
}

fn split_table_cells(row: &str) -> Vec<String> {
    let inner = row.trim().trim_start_matches('|').trim_end_matches('|');
    inner.split('|').map(|c| c.trim().to_string()).collect()
}

pub fn markdown_node_slug(title: &str) -> String {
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

fn compact_md_preview(text: &str, max_chars: usize) -> String {
    let collapsed: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars: Vec<char> = collapsed.chars().collect();
    if chars.len() <= max_chars {
        collapsed
    } else {
        let mut out: String = chars[..max_chars.saturating_sub(1)].iter().collect();
        out.push('…');
        out
    }
}

fn normalize_markdown_path_query(raw: &str) -> String {
    let parts: Vec<String> = raw
        .trim()
        .split('.')
        .filter(|s| !s.is_empty())
        .map(|seg| {
            let low = seg.trim().to_ascii_lowercase();
            if let Some(inner) = low
                .strip_prefix("section[")
                .and_then(|s| s.strip_suffix(']'))
            {
                inner.trim().trim_start_matches('#').to_string()
            } else if let Some(inner) = low
                .strip_prefix("paragraph[")
                .and_then(|s| s.strip_suffix(']'))
            {
                format!("para[{inner}]")
            } else if let Some(inner) = low.strip_prefix('#') {
                inner.to_string()
            } else {
                low
            }
        })
        .collect();
    parts.join(".")
}

fn parse_trailing_dash_index(s: &str) -> Option<(&str, usize)> {
    let (head, tail) = s.rsplit_once('-')?;
    let n = tail.parse::<usize>().ok()?;
    if head.is_empty() {
        None
    } else {
        Some((head, n))
    }
}

fn parse_indexed_range(seg: &str, prefix: &str) -> Option<(usize, usize)> {
    let inner = seg
        .strip_prefix(prefix)?
        .strip_prefix('[')?
        .strip_suffix(']')?
        .trim();
    if let Some((a, b)) = inner.split_once("..") {
        let a1 = a.trim().parse::<usize>().ok()?;
        let b1 = b.trim().parse::<usize>().ok()?;
        if a1 >= 1 && b1 >= a1 {
            return Some((a1, b1));
        }
        return None;
    }
    let n = inner.parse::<usize>().ok()?;
    if n >= 1 { Some((n, n)) } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RICH_DOC: &str = "\
---
title: Architecture
---

# Architecture

Intro paragraph explaining the system. It has two sentences.

- Core principles
  - Local-first privacy
  - Zero layout shift
    - Stable anchor coordinates
- Modularity

## Storage

SQLite stores sessions and turns.

### Cache

```rust
fn evict() {}
```

| Layer | Latency |
| --- | --- |
| L1 | 1ms |
| L2 | 5ms |

## UI

> Keep popovers isolated.

### Overview

UI overview notes.

# Roadmap

## Overview

Roadmap overview notes.
";

    #[test]
    fn builds_true_document_order_hierarchy_for_headings_blocks_and_nested_lists() {
        let tree = parse_markdown_tree(RICH_DOC);
        assert_eq!(tree.roots.len(), 2, "Should have 2 root H1 sections");
        let arch = tree.get(tree.roots[0]).unwrap();
        assert_eq!(arch.path, "architecture");
        assert_eq!(arch.section_level(), Some(1));

        // Direct children of # Architecture are strictly in document order:
        // [para[1], list[1], storage, ui]
        let arch_child_paths: Vec<&str> = arch
            .children
            .iter()
            .map(|&id| tree.get(id).unwrap().path.as_str())
            .collect();
        assert_eq!(
            arch_child_paths,
            vec![
                "architecture.para[1]",
                "architecture.list[1]",
                "architecture.storage",
                "architecture.ui",
            ]
        );

        // Direct item-to-subitem list nesting: list[1] -> item[1] -> item[2] -> item[1]
        let list1 = tree.resolve("architecture.list[1]").unwrap();
        assert_eq!(list1.children.len(), 2);
        let item1 = tree.resolve("architecture.list[1].item[1]").unwrap();
        assert_eq!(item1.children.len(), 2);
        let sub2 = tree.resolve("architecture.list[1].item[1].item[2]").unwrap();
        assert_eq!(sub2.children.len(), 1);
        let deep = tree
            .resolve("architecture.list[1].item[1].item[2].item[1]")
            .unwrap();
        assert!(deep.snippet(RICH_DOC).contains("Stable anchor coordinates"));
        assert!(deep.supports_prose_descent());
        // Parent list item span covers its nested sub-bullets losslessly
        assert!(item1.snippet(RICH_DOC).contains("Stable anchor coordinates"));
        assert!(!item1.snippet(RICH_DOC).contains("Modularity"));

        // Nested H2 -> H3 -> code + table -> rows
        let cache = tree.resolve("architecture.storage.cache").unwrap();
        let cache_children: Vec<&str> = cache
            .children
            .iter()
            .map(|&id| tree.get(id).unwrap().segment.as_str())
            .collect();
        assert_eq!(cache_children, vec!["code[1]", "table[1]"]);
        let row2 = tree
            .resolve("architecture.storage.cache.table[1].row[2]")
            .unwrap();
        assert_eq!(row2.snippet(RICH_DOC), "| L1 | 1ms |");

        // Duplicate heading names under DIFFERENT parents keep clean hierarchical paths (no `-2`!)
        let ui_ov = tree.resolve("architecture.ui.overview").unwrap();
        let rm_ov = tree.resolve("roadmap.overview").unwrap();
        assert_ne!(ui_ov.id, rm_ov.id);
        assert!(ui_ov.snippet(RICH_DOC).contains("UI overview notes."));
        assert!(rm_ov.snippet(RICH_DOC).contains("Roadmap overview notes."));

        // Legacy `#overview-2` still resolves to the second Overview cleanly!
        assert_eq!(tree.resolve("#overview-2").unwrap().id, rm_ov.id);
        // Legacy `section[storage]` resolves cleanly!
        assert_eq!(
            tree.resolve("section[storage]").unwrap().path,
            "architecture.storage"
        );
        // Alias `paragraph[1]` resolves to `para[1]`!
        assert_eq!(
            tree.resolve("architecture.paragraph[1]").unwrap().path,
            "architecture.para[1]"
        );

        // Prose descent into sentences & words works on both paragraphs and leaf list items
        let para1 = tree.resolve("architecture.para[1]").unwrap();
        let sents = tree.sentences_for_node(para1.id, RICH_DOC);
        assert_eq!(sents.len(), 2);
        let words = tree.words_for_node_sentence(para1.id, 2, RICH_DOC);
        assert_eq!(words[0].text, "It");

        let leaf_sents = tree.sentences_for_node(deep.id, RICH_DOC);
        assert_eq!(leaf_sents.len(), 1);
        assert_eq!(
            &RICH_DOC[leaf_sents[0].byte_start..leaf_sents[0].byte_end],
            "Stable anchor coordinates"
        );
    }

    #[test]
    fn handles_skipped_heading_levels_and_doc_without_headings() {
        let skipped = "## Intro\n\nHello.\n\n#### Deep Note\n\nDeep body.\n\n# Part 1\n\n## Sub\n";
        let tree = parse_markdown_tree(skipped);
        assert_eq!(tree.roots.len(), 2);
        assert_eq!(tree.get(tree.roots[0]).unwrap().path, "intro");
        assert_eq!(tree.get(tree.roots[1]).unwrap().path, "part-1");
        assert!(tree.resolve("intro.deep-note").is_some());
        assert!(tree.resolve("part-1.sub").is_some());

        let plain = "First para.\n\n- A\n- B\n";
        let ptree = parse_markdown_tree(plain);
        let paths: Vec<&str> = ptree
            .roots
            .iter()
            .map(|&id| ptree.get(id).unwrap().path.as_str())
            .collect();
        assert_eq!(paths, vec!["para[1]", "list[1]"]);
    }
}
