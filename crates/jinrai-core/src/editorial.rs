//! Phase 30B Editorial Craft Essentials (100% offline, zero-token):
//! - #2 Real-Time Consistency Linter (in-doc + cross-workspace variant & quote-style drift)
//! - #4 Confusable-Word & Homophone Context Guard (`form/from`, `defiantly/definitely`, `pubic/public`, etc.)
//! - #7 Inline Echo & Proximity Radar (unintentional content-word echoes within 40 words + Lexicon jump)
//! - #14 Local Voice Fingerprint & Personal Crutch-Word Analytics (crutch scanner + formatting)
//! - #17 Opt-In Inline Safe Auto-Correct (unambiguous typos + double-caps + learned personal pairs)

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::ops::Range;
use std::path::Path;

use crate::grammar::{GrammarDialect, GrammarIssue, GrammarMode, GrammarSeverity, GrammarSuggestion};
use crate::spell::ProjectTerm;
use crate::workspace::list_workspace_files;

/// Rule names emitted by Jinrai's native editorial craft passes (all individually muteable via
/// `grammar_ignored_rules`).
pub const RULE_STYLE_CONSISTENCY: &str = "StyleConsistency";
pub const RULE_CONFUSABLE_WORD: &str = "ConfusableWord";
pub const RULE_WORD_ECHO: &str = "WordEcho";
pub const RULE_STYLE_GUIDE: &str = "StyleGuide";
pub const RULE_ACRONYM_FIRST_USE: &str = "AcronymFirstUse";
pub const RULE_CLARITY_BLOAT: &str = "ClarityBloat";
pub const RULE_MARKDOWN_STRUCTURE: &str = "MarkdownStructure";
pub const RULE_PROJECT_TYPO: &str = "ProjectTypo";

/// Curated spelling / style variant pairs `(variant_a, variant_b)` tracked by the Consistency Linter.
pub const CONSISTENCY_PAIRS: &[(&str, &str)] = &[
    ("gray", "grey"),
    ("color", "colour"),
    ("colors", "colours"),
    ("colored", "coloured"),
    ("favorite", "favourite"),
    ("favor", "favour"),
    ("honor", "honour"),
    ("labor", "labour"),
    ("humor", "humour"),
    ("neighbor", "neighbour"),
    ("neighbors", "neighbours"),
    ("behavior", "behaviour"),
    ("flavor", "flavour"),
    ("center", "centre"),
    ("theater", "theatre"),
    ("meter", "metre"),
    ("fiber", "fibre"),
    ("defense", "defence"),
    ("offense", "offence"),
    ("license", "licence"),
    ("catalog", "catalogue"),
    ("dialog", "dialogue"),
    ("analog", "analogue"),
    ("program", "programme"),
    ("canceled", "cancelled"),
    ("canceling", "cancelling"),
    ("traveling", "travelling"),
    ("traveled", "travelled"),
    ("modeling", "modelling"),
    ("modeled", "modelled"),
    ("labeled", "labelled"),
    ("labeling", "labelling"),
    ("focused", "focussed"),
    ("judgment", "judgement"),
    ("acknowledgment", "acknowledgement"),
    ("advisor", "adviser"),
    ("toward", "towards"),
    ("forward", "forwards"),
    ("backward", "backwards"),
    ("among", "amongst"),
    ("while", "whilst"),
    ("realize", "realise"),
    ("realized", "realised"),
    ("organize", "organise"),
    ("organized", "organised"),
    ("analyze", "analyse"),
    ("analyzed", "analysed"),
    ("optimize", "optimise"),
    ("optimized", "optimised"),
    ("customize", "customise"),
    ("apologize", "apologise"),
    ("recognize", "recognise"),
    ("email", "e-mail"),
    ("ok", "okay"),
    ("cooperate", "co-operate"),
    ("coexist", "co-exist"),
    ("naive", "naïve"),
    ("resume", "résumé"),
];

/// Workspace-wide variant counts aggregated across prose files (`.md`, `.txt`) so even a single
/// stray variant in the current document is caught against the project's established convention.
#[derive(Debug, Clone, Default)]
pub struct WorkspaceStyleBaseline {
    /// Pair index in `CONSISTENCY_PAIRS` -> `(count_a, count_b)` across workspace files.
    pub pair_counts: HashMap<usize, (usize, usize)>,
    pub straight_quotes: usize,
    pub curly_quotes: usize,
    pub files_scanned: usize,
}

impl WorkspaceStyleBaseline {
    pub fn is_empty(&self) -> bool {
        self.pair_counts.is_empty() && self.straight_quotes == 0 && self.curly_quotes == 0
    }
}

/// Scans up to 80 prose files (`.md`, `.txt`) in `workspace_root` (excluding `skip_rel_path`,
/// which is counted live from the active buffer) to build a fast cross-document style baseline.
pub fn build_workspace_style_baseline(
    workspace_root: &Path,
    skip_rel_path: Option<&str>,
) -> WorkspaceStyleBaseline {
    let mut base = WorkspaceStyleBaseline::default();
    let Ok(files) = list_workspace_files(workspace_root, 200) else {
        return base;
    };
    let lookup = build_pair_lookup();
    let skip_norm = skip_rel_path.map(|s| s.trim().replace('\\', "/"));

    for entry in files.into_iter().filter(|f| {
        let low = f.rel.to_ascii_lowercase();
        (low.ends_with(".md") || low.ends_with(".txt")) && f.size_bytes <= 512_000
    }).take(80) {
        if skip_norm
            .as_deref()
            .is_some_and(|sk| sk.eq_ignore_ascii_case(&entry.rel))
        {
            continue;
        }
        let full = workspace_root.join(&entry.rel);
        let Ok(content) = std::fs::read_to_string(&full) else {
            continue;
        };
        base.files_scanned += 1;
        let masked = compute_prose_mask(&content);
        for tok in tokenize_prose_words(&content, &masked) {
            let low = tok.text.to_ascii_lowercase();
            if let Some(&(pair_idx, side)) = lookup.get(low.as_str()) {
                let entry = base.pair_counts.entry(pair_idx).or_insert((0, 0));
                if side == 0 {
                    entry.0 += 1;
                } else {
                    entry.1 += 1;
                }
            }
        }
        let (sq, cq) = count_quote_styles(&content, &masked);
        base.straight_quotes += sq;
        base.curly_quotes += cq;
    }
    base
}

fn build_pair_lookup() -> HashMap<&'static str, (usize, u8)> {
    let mut map = HashMap::with_capacity(CONSISTENCY_PAIRS.len() * 2);
    for (idx, &(a, b)) in CONSISTENCY_PAIRS.iter().enumerate() {
        map.insert(a, (idx, 0));
        map.insert(b, (idx, 1));
    }
    map
}

/// Computes a byte mask (`true` = prose, `false` = fenced code, inline code, URL, `@file` ref,
/// or slash/Ex command line) so editorial linters never nag on code or Jinrai syntax.
pub fn compute_prose_mask(text: &str) -> Vec<bool> {
    compute_prose_mask_for_file(text, None)
}

/// Format-aware prose mask (`#20`): masks fenced/inline code, URLs, `@file::node` refs, Markdown
/// link destinations, spreadsheet `=FORMULA` expressions, and (when `file_path` is YAML/JSON/TOML/XML)
/// structural keys and XML tags so spellcheck & grammar check ONLY human prose!
pub fn compute_prose_mask_for_file(text: &str, file_path: Option<&str>) -> Vec<bool> {
    let ext = file_path
        .and_then(|p| Path::new(p).extension())
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase());
    let is_yaml = matches!(ext.as_deref(), Some("yaml" | "yml"));
    let is_toml = matches!(ext.as_deref(), Some("toml"));
    let is_json = matches!(ext.as_deref(), Some("json"));
    let is_xml = matches!(ext.as_deref(), Some("xml" | "html" | "htm" | "svg"));

    let bytes = text.as_bytes();
    let mut mask = vec![true; bytes.len()];
    let mut in_fence = false;
    let mut offset = 0usize;

    for raw_line in text.split_inclusive('\n') {
        let trimmed = raw_line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            for b in &mut mask[offset..offset + raw_line.len()] {
                *b = false;
            }
            offset += raw_line.len();
            continue;
        }
        if in_fence
            || trimmed.starts_with('/')
            || trimmed.starts_with(':')
            || (trimmed.starts_with('=')
                && trimmed[1..]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphabetic() || c == '('))
        {
            for b in &mut mask[offset..offset + raw_line.len()] {
                *b = false;
            }
            offset += raw_line.len();
            continue;
        }

        // Mask YAML keys (`key_name: value`) and TOML keys (`key_name = "value"` / `[section]`)
        if is_yaml {
            let lead = raw_line.len() - trimmed.len();
            if trimmed.starts_with('#') {
                // Keep comment prose readable, skip leading `#`
                mask[offset + lead] = false;
            } else if let Some(colon_rel) = trimmed.find(':') {
                let lhs = &trimmed[..colon_rel];
                let after = trimmed.as_bytes().get(colon_rel + 1).copied();
                if !lhs.contains(' ')
                    || lhs
                        .trim_start_matches(['-', ' '])
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
                {
                    if matches!(after, None | Some(b' ' | b'\t' | b'\r' | b'\n')) {
                        for b in &mut mask[offset + lead..offset + lead + colon_rel + 1] {
                            *b = false;
                        }
                    }
                }
            }
        } else if is_toml {
            let lead = raw_line.len() - trimmed.len();
            if trimmed.starts_with('[') && trimmed.trim_end().ends_with(']') {
                for b in &mut mask[offset..offset + raw_line.len()] {
                    *b = false;
                }
                offset += raw_line.len();
                continue;
            }
            if let Some(eq_rel) = trimmed.find('=') {
                for b in &mut mask[offset + lead..offset + lead + eq_rel + 1] {
                    *b = false;
                }
            }
        } else if is_json {
            // Mask `"key":` tokens on JSON lines so only string values are checked
            let lb = raw_line.as_bytes();
            let mut j = 0usize;
            while j < lb.len() {
                if lb[j] == b'"' {
                    let qs = j;
                    j += 1;
                    while j < lb.len() {
                        if lb[j] == b'\\' && j + 1 < lb.len() {
                            j += 2;
                            continue;
                        }
                        if lb[j] == b'"' {
                            j += 1;
                            break;
                        }
                        j += 1;
                    }
                    let mut k = j;
                    while k < lb.len() && lb[k].is_ascii_whitespace() {
                        k += 1;
                    }
                    if k < lb.len() && lb[k] == b':' {
                        for b in &mut mask[offset + qs..offset + k + 1] {
                            *b = false;
                        }
                    }
                    continue;
                }
                j += 1;
            }
        }

        // Mask XML / HTML tags (`<tag attr="val">`, `</tag>`)
        if is_xml {
            let lb = raw_line.as_bytes();
            let mut j = 0usize;
            while j < lb.len() {
                if lb[j] == b'<' {
                    let ts = j;
                    while j < lb.len() && lb[j] != b'>' {
                        j += 1;
                    }
                    let te = if j < lb.len() { j + 1 } else { j };
                    for b in &mut mask[offset + ts..offset + te] {
                        *b = false;
                    }
                    j = te;
                    continue;
                }
                j += 1;
            }
        }

        // Mask inline code `` `...` `` and template placeholders like `{SUBJECT}`, `{CHAR}`, `{BG}`
        let line_bytes = raw_line.as_bytes();
        let mut i = 0usize;
        while i < line_bytes.len() {
            if line_bytes[i] == b'`' {
                let start = i;
                i += 1;
                while i < line_bytes.len() && line_bytes[i] != b'`' {
                    i += 1;
                }
                let end = if i < line_bytes.len() { i + 1 } else { i };
                for b in &mut mask[offset + start..offset + end] {
                    *b = false;
                }
                i = end;
                continue;
            }
            if line_bytes[i] == b'{' {
                let start = i;
                let mut j = i + 1;
                while j < line_bytes.len()
                    && (line_bytes[j].is_ascii_alphanumeric() || line_bytes[j] == b'_')
                {
                    j += 1;
                }
                if j > start + 1 && j < line_bytes.len() && line_bytes[j] == b'}' {
                    for b in &mut mask[offset + start..=offset + j] {
                        *b = false;
                    }
                    i = j + 1;
                    continue;
                }
            }
            i += 1;
        }

        // Mask URLs, `@file::node` refs, spreadsheet formulas (`=SUM(...)`), and Markdown link destinations `](...)`
        let mut search_from = 0usize;
        while let Some(rel) = raw_line[search_from..].find("](") {
            let dest_start = search_from + rel + 2;
            if let Some(close_rel) = raw_line[dest_start..].find(')') {
                let dest_end = dest_start + close_rel;
                for b in &mut mask[offset + dest_start..offset + dest_end] {
                    *b = false;
                }
                search_from = dest_end + 1;
            } else {
                break;
            }
        }
        for tok in raw_line.split_whitespace() {
            let tok_off = tok.as_ptr() as usize - raw_line.as_ptr() as usize;
            if tok.contains("://")
                || tok.starts_with("www.")
                || tok.starts_with('@')
                || tok.contains("::")
                || (tok.starts_with('=') && tok.len() >= 3 && tok.contains('('))
                || (tok.contains('/') && !tok.starts_with('"') && !tok.starts_with('“'))
            {
                for b in &mut mask[offset + tok_off..offset + tok_off + tok.len()] {
                    *b = false;
                }
            }
        }

        offset += raw_line.len();
    }
    mask
}

#[derive(Debug, Clone)]
struct ProseToken<'a> {
    text: &'a str,
    range: Range<usize>,
    sentence_idx: usize,
}

/// Tokenizes prose words (preserving internal hyphens & apostrophes like `e-mail`, `don't`, `it's`).
fn tokenize_prose_words<'a>(text: &'a str, mask: &[bool]) -> Vec<ProseToken<'a>> {
    let mut out = Vec::new();
    let mut sentence_idx = 0usize;
    let mut iter = text.char_indices().peekable();

    while let Some(&(start, ch)) = iter.peek() {
        if !mask.get(start).copied().unwrap_or(false) {
            iter.next();
            continue;
        }
        if matches!(ch, '.' | '!' | '?' | '\n') {
            sentence_idx += 1;
            iter.next();
            continue;
        }
        if ch.is_alphabetic() {
            let mut end = start + ch.len_utf8();
            iter.next();
            while let Some(&(idx, c)) = iter.peek() {
                if !mask.get(idx).copied().unwrap_or(false) {
                    break;
                }
                if c.is_alphanumeric() {
                    end = idx + c.len_utf8();
                    iter.next();
                } else if matches!(c, '\'' | '’' | '-') {
                    // Only include internal apostrophe/hyphen if followed by a letter
                    let next_byte = idx + c.len_utf8();
                    if text[next_byte..]
                        .chars()
                        .next()
                        .is_some_and(char::is_alphabetic)
                        && mask.get(next_byte).copied().unwrap_or(false)
                    {
                        end = idx + c.len_utf8();
                        iter.next();
                    } else {
                        break;
                    }
                } else {
                    break;
                }
            }
            out.push(ProseToken {
                text: &text[start..end],
                range: start..end,
                sentence_idx,
            });
        } else {
            iter.next();
        }
    }
    out
}

fn count_quote_styles(text: &str, mask: &[bool]) -> (usize, usize) {
    let mut straight = 0usize;
    let mut curly = 0usize;
    for (idx, ch) in text.char_indices() {
        if !mask.get(idx).copied().unwrap_or(false) {
            continue;
        }
        match ch {
            '"' => straight += 1,
            '“' | '”' => curly += 1,
            _ => {}
        }
    }
    (straight, curly)
}

/// Preserves original capitalization (`Gray` -> `Grey`, `GRAY` -> `GREY`, `gray` -> `grey`).
pub fn match_replacement_case(original: &str, replacement: &str) -> String {
    if original.is_empty() || replacement.is_empty() {
        return replacement.to_string();
    }
    let letters: Vec<char> = original.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.is_empty() {
        return replacement.to_string();
    }
    if letters.len() > 1 && letters.iter().all(|c| c.is_uppercase()) {
        return replacement.to_uppercase();
    }
    if original.chars().next().is_some_and(|c| c.is_uppercase()) {
        let mut chars = replacement.chars();
        if let Some(first) = chars.next() {
            let mut out = String::new();
            for uc in first.to_uppercase() {
                out.push(uc);
            }
            out.push_str(chars.as_str());
            return out;
        }
    }
    replacement.to_string()
}

fn build_line_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0usize];
    for (idx, ch) in text.char_indices() {
        if ch == '\n' {
            starts.push(idx + 1);
        }
    }
    starts
}

fn byte_to_line_col(line_starts: &[usize], text: &str, byte_offset: usize) -> (usize, usize) {
    let line_idx = match line_starts.binary_search(&byte_offset) {
        Ok(i) => i,
        Err(i) => i.saturating_sub(1),
    };
    let line_start = line_starts[line_idx];
    let col = text[line_start..byte_offset.min(text.len())].chars().count() + 1;
    (line_idx + 1, col)
}

fn extract_snippet(text: &str, range: &Range<usize>) -> String {
    let mut s = range.start.saturating_sub(24);
    while s > 0 && !text.is_char_boundary(s) {
        s -= 1;
    }
    let mut e = (range.end + 24).min(text.len());
    while e < text.len() && !text.is_char_boundary(e) {
        e += 1;
    }
    let prefix = if s > 0 { "…" } else { "" };
    let suffix = if e < text.len() { "…" } else { "" };
    let body = text[s..e].replace('\n', " ");
    format!("{prefix}{body}{suffix}")
}

fn cursor_touches(cursor_quiet: Option<&Range<usize>>, range: &Range<usize>) -> bool {
    cursor_quiet.is_some_and(|q| range.start <= q.end && q.start <= range.end)
}

fn active_word_window(text: &str, cursor: usize) -> Range<usize> {
    let cur = cursor.min(text.len());
    let mut start = cur;
    for (idx, ch) in text[..cur].char_indices().rev() {
        if ch.is_alphanumeric() || matches!(ch, '_' | '\'' | '’' | '-') {
            start = idx;
        } else {
            break;
        }
    }
    let mut end = cur;
    for (rel, ch) in text[cur..].char_indices() {
        if ch.is_alphanumeric() || matches!(ch, '_' | '\'' | '’' | '-') {
            end = cur + rel + ch.len_utf8();
        } else {
            break;
        }
    }
    start..end
}

/// #2: Real-Time Consistency Linter (in-doc + optional cross-workspace baseline).
pub fn check_consistency_issues(
    text: &str,
    workspace_baseline: Option<&WorkspaceStyleBaseline>,
    ignored_rules: &[String],
    active_cursor: Option<usize>,
) -> Vec<GrammarIssue> {
    if text.trim().is_empty()
        || ignored_rules
            .iter()
            .any(|r| r.trim().eq_ignore_ascii_case(RULE_STYLE_CONSISTENCY))
    {
        return Vec::new();
    }

    let mask = compute_prose_mask(text);
    let tokens = tokenize_prose_words(text, &mask);
    let lookup = build_pair_lookup();
    let line_starts = build_line_starts(text);
    let quiet = active_cursor.map(|c| active_word_window(text, c));

    // Count local occurrences & track each token's span per pair/side.
    let mut local_counts: HashMap<usize, (usize, usize)> = HashMap::new();
    let mut occurrences: HashMap<usize, Vec<(u8, usize)>> = HashMap::new();
    for (ti, tok) in tokens.iter().enumerate() {
        let low = tok.text.to_ascii_lowercase();
        if let Some(&(pair_idx, side)) = lookup.get(low.as_str()) {
            let entry = local_counts.entry(pair_idx).or_insert((0, 0));
            if side == 0 {
                entry.0 += 1;
            } else {
                entry.1 += 1;
            }
            occurrences.entry(pair_idx).or_default().push((side, ti));
        }
    }

    let mut out = Vec::new();
    for (pair_idx, occs) in occurrences {
        let (la, lb) = local_counts.get(&pair_idx).copied().unwrap_or((0, 0));
        let (wa, wb) = workspace_baseline
            .and_then(|b| b.pair_counts.get(&pair_idx).copied())
            .unwrap_or((0, 0));
        let total_a = la + wa;
        let total_b = lb + wb;
        if total_a == 0 || total_b == 0 {
            continue;
        }
        // Decide majority side (tie-break: first variant used in this document).
        let first_side = occs.first().map(|(s, _)| *s).unwrap_or(0);
        let majority_side = if total_a > total_b {
            0
        } else if total_b > total_a {
            1
        } else {
            first_side
        };
        let minority_side = 1 - majority_side;
        let (var_a, var_b) = CONSISTENCY_PAIRS[pair_idx];
        let (maj_word, maj_cnt, min_cnt) = if majority_side == 0 {
            (var_a, total_a, total_b)
        } else {
            (var_b, total_b, total_a)
        };
        let scope_lbl = if wa > 0 || wb > 0 {
            "workspace majority"
        } else {
            "earlier usage"
        };

        for (side, ti) in occs {
            if side != minority_side {
                continue;
            }
            let tok = &tokens[ti];
            if cursor_touches(quiet.as_ref(), &tok.range) {
                continue;
            }
            let repl = match_replacement_case(tok.text, maj_word);
            let (line, col) = byte_to_line_col(&line_starts, text, tok.range.start);
            out.push(GrammarIssue {
                byte_range: tok.range.clone(),
                line,
                col,
                rule_name: RULE_STYLE_CONSISTENCY.to_string(),
                kind_label: "consistency".to_string(),
                severity: GrammarSeverity::Style,
                message: format!(
                    "Style drift: “{}” vs {scope_lbl} “{maj_word}” ({maj_cnt} vs {min_cnt})",
                    tok.text
                ),
                snippet: extract_snippet(text, &tok.range),
                suggestions: vec![GrammarSuggestion {
                    label: format!("Standardize to “{repl}”"),
                    replacement: repl,
                }],
            });
        }
    }

    // Also flag mixed straight (`"`) vs curly (`“”`) quotes within the same document
    let (sq, cq) = count_quote_styles(text, &mask);
    let (wsq, wcq) = workspace_baseline
        .map(|b| (b.straight_quotes, b.curly_quotes))
        .unwrap_or((0, 0));
    if sq > 0 && cq > 0 {
        let total_s = sq + wsq;
        let total_c = cq + wcq;
        let prefer_curly = total_c > total_s;
        let mut open_toggle = true;
        for (idx, ch) in text.char_indices() {
            if !mask.get(idx).copied().unwrap_or(false) {
                continue;
            }
            let range = idx..idx + ch.len_utf8();
            if cursor_touches(quiet.as_ref(), &range) {
                if ch == '"' {
                    open_toggle = !open_toggle;
                }
                continue;
            }
            if prefer_curly && ch == '"' {
                let repl = if open_toggle { "“" } else { "”" };
                open_toggle = !open_toggle;
                let (line, col) = byte_to_line_col(&line_starts, text, idx);
                out.push(GrammarIssue {
                    byte_range: range.clone(),
                    line,
                    col,
                    rule_name: RULE_STYLE_CONSISTENCY.to_string(),
                    kind_label: "consistency".to_string(),
                    severity: GrammarSeverity::Style,
                    message: format!(
                        "Quote style drift: straight quote vs majority curly quotes ({total_c} vs {total_s})"
                    ),
                    snippet: extract_snippet(text, &range),
                    suggestions: vec![GrammarSuggestion {
                        label: format!("Replace with “{repl}”"),
                        replacement: repl.to_string(),
                    }],
                });
            } else if !prefer_curly && matches!(ch, '“' | '”') {
                let (line, col) = byte_to_line_col(&line_starts, text, idx);
                out.push(GrammarIssue {
                    byte_range: range.clone(),
                    line,
                    col,
                    rule_name: RULE_STYLE_CONSISTENCY.to_string(),
                    kind_label: "consistency".to_string(),
                    severity: GrammarSeverity::Style,
                    message: format!(
                        "Quote style drift: curly quote vs majority straight quotes ({total_s} vs {total_c})"
                    ),
                    snippet: extract_snippet(text, &range),
                    suggestions: vec![GrammarSuggestion {
                        label: "Replace with straight quote `\"`".to_string(),
                        replacement: "\"".to_string(),
                    }],
                });
            }
        }
    }

    out.sort_by_key(|i| (i.byte_range.start, i.byte_range.end));
    out
}

/// #4: Confusable-Word & Homophone Context Guard.
/// High-precision syntactic trigram checks catching valid English words used wrongly.
pub fn check_confusable_issues(
    text: &str,
    ignored_rules: &[String],
    active_cursor: Option<usize>,
) -> Vec<GrammarIssue> {
    if text.trim().is_empty()
        || ignored_rules
            .iter()
            .any(|r| r.trim().eq_ignore_ascii_case(RULE_CONFUSABLE_WORD))
    {
        return Vec::new();
    }

    let mask = compute_prose_mask(text);
    let tokens = tokenize_prose_words(text, &mask);
    if tokens.len() < 2 {
        return Vec::new();
    }
    let line_starts = build_line_starts(text);
    let quiet = active_cursor.map(|c| active_word_window(text, c));
    let lowers: Vec<String> = tokens
        .iter()
        .map(|t| t.text.replace('’', "'").to_ascii_lowercase())
        .collect();

    let mut out = Vec::new();
    let mut emit = |range: Range<usize>, orig: &str, repl_base: &str, msg: &str| {
        if cursor_touches(quiet.as_ref(), &range) {
            return;
        }
        let repl = match_replacement_case(orig, repl_base);
        let (line, col) = byte_to_line_col(&line_starts, text, range.start);
        out.push(GrammarIssue {
            byte_range: range.clone(),
            line,
            col,
            rule_name: RULE_CONFUSABLE_WORD.to_string(),
            kind_label: "confusable".to_string(),
            severity: GrammarSeverity::Grammar,
            message: msg.to_string(),
            snippet: extract_snippet(text, &range),
            suggestions: vec![GrammarSuggestion {
                label: format!("Replace with “{repl}”"),
                replacement: repl,
            }],
        });
    };

    for i in 0..tokens.len() {
        let cur = lowers[i].as_str();
        let prev = if i > 0 && tokens[i - 1].sentence_idx == tokens[i].sentence_idx {
            Some(lowers[i - 1].as_str())
        } else {
            None
        };
        let prev2 = if i > 1 && tokens[i - 2].sentence_idx == tokens[i].sentence_idx {
            Some(lowers[i - 2].as_str())
        } else {
            None
        };
        let next = if i + 1 < tokens.len() && tokens[i + 1].sentence_idx == tokens[i].sentence_idx
        {
            Some(lowers[i + 1].as_str())
        } else {
            None
        };

        match cur {
            // `form` vs `from`
            "form"
                if matches!(
                    prev,
                    Some(
                        "come"
                            | "comes"
                            | "came"
                            | "coming"
                            | "back"
                            | "away"
                            | "far"
                            | "different"
                            | "made"
                            | "hear"
                            | "heard"
                            | "sent"
                            | "letter"
                            | "message"
                            | "email"
                            | "results"
                            | "apart"
                            | "aside"
                            | "extract"
                            | "extracted"
                            | "imported"
                            | "copied"
                            | "learned"
                            | "derived"
                    )
                ) =>
            {
                emit(
                    tokens[i].range.clone(),
                    tokens[i].text,
                    "from",
                    "Confusable word: “form” here is likely “from”.",
                );
            }
            "from"
                if matches!(
                    (prev2, prev),
                    (Some("fill"), Some("the"))
                        | (Some("submit"), Some("the"))
                        | (Some("out"), Some("the"))
                ) =>
            {
                emit(
                    tokens[i].range.clone(),
                    tokens[i].text,
                    "form",
                    "Confusable word: “from” here is likely “form”.",
                );
            }

            // `defiantly` vs `definitely`
            "defiantly"
                if matches!(
                    prev,
                    Some(
                        "will"
                            | "would"
                            | "should"
                            | "is"
                            | "was"
                            | "are"
                            | "were"
                            | "i"
                            | "we"
                            | "you"
                            | "it's"
                            | "that's"
                            | "he's"
                            | "she's"
                            | "they're"
                    )
                ) =>
            {
                emit(
                    tokens[i].range.clone(),
                    tokens[i].text,
                    "definitely",
                    "Confusable word: did you mean “definitely” instead of “defiantly”?",
                );
            }

            // `pubic` vs `public`
            "pubic"
                if matches!(prev, Some("in" | "the" | "make" | "go" | "for" | "a"))
                    || matches!(
                        next,
                        Some(
                            "relations"
                                | "speaking"
                                | "transport"
                                | "opinion"
                                | "school"
                                | "schools"
                                | "library"
                                | "domain"
                                | "api"
                                | "repo"
                                | "key"
                                | "release"
                                | "beta"
                                | "access"
                                | "service"
                                | "sector"
                                | "figure"
                        )
                    ) =>
            {
                emit(
                    tokens[i].range.clone(),
                    tokens[i].text,
                    "public",
                    "Confusable word: “pubic” is almost certainly a typo for “public”.",
                );
            }

            // `peak` / `peek` / `pique`
            "peak"
                if matches!(prev, Some("sneak" | "quick"))
                    || matches!((prev2, prev), (Some("take"), Some("a")))
                    || matches!(next, Some("inside" | "into" | "at" | "through")) =>
            {
                emit(
                    tokens[i].range.clone(),
                    tokens[i].text,
                    "peek",
                    "Confusable word: use “peek” for a quick look.",
                );
            }
            "peak" if matches!(next, Some("my" | "your" | "his" | "her" | "their" | "our")) => {
                if let Some(after_next) = tokens
                    .get(i + 2)
                    .filter(|t| t.sentence_idx == tokens[i].sentence_idx)
                    .map(|_| lowers[i + 2].as_str())
                    && matches!(after_next, "interest" | "curiosity")
                {
                    emit(
                        tokens[i].range.clone(),
                        tokens[i].text,
                        "pique",
                        "Confusable word: use “pique” (stimulate) with interest or curiosity.",
                    );
                }
            }
            "peaked" if matches!(next, Some("my" | "your" | "his" | "her" | "their" | "our")) => {
                if let Some(after_next) = tokens
                    .get(i + 2)
                    .filter(|t| t.sentence_idx == tokens[i].sentence_idx)
                    .map(|_| lowers[i + 2].as_str())
                    && matches!(after_next, "interest" | "curiosity")
                {
                    emit(
                        tokens[i].range.clone(),
                        tokens[i].text,
                        "piqued",
                        "Confusable word: use “piqued” with interest or curiosity.",
                    );
                }
            }
            "peek"
                if matches!(next, Some("performance" | "season" | "hours" | "load" | "usage"))
                    || matches!((prev2, prev), (Some("at"), Some("its" | "the" | "their"))) =>
            {
                emit(
                    tokens[i].range.clone(),
                    tokens[i].text,
                    "peak",
                    "Confusable word: use “peak” for a maximum or summit.",
                );
            }

            // `loose` vs `lose`
            "loose"
                if matches!(
                    prev,
                    Some(
                        "will"
                            | "would"
                            | "could"
                            | "might"
                            | "may"
                            | "don't"
                            | "didn't"
                            | "won't"
                            | "can't"
                            | "cannot"
                            | "never"
                            | "to"
                    )
                ) && !matches!(
                    next,
                    Some(
                        "leaf"
                            | "ends"
                            | "end"
                            | "change"
                            | "screw"
                            | "bolt"
                            | "cannon"
                            | "fit"
                            | "fitting"
                            | "soil"
                            | "gravel"
                    )
                ) =>
            {
                emit(
                    tokens[i].range.clone(),
                    tokens[i].text,
                    "lose",
                    "Confusable word: use “lose” (verb) instead of “loose” (adjective).",
                );
            }

            // `breath` vs `breathe`
            "breath"
                if matches!(
                    prev,
                    Some(
                        "to"
                            | "can't"
                            | "cannot"
                            | "couldn't"
                            | "just"
                            | "barely"
                            | "deeply"
                            | "still"
                    )
                ) =>
            {
                emit(
                    tokens[i].range.clone(),
                    tokens[i].text,
                    "breathe",
                    "Confusable word: use verb “breathe” instead of noun “breath”.",
                );
            }
            "breathe"
                if matches!(
                    prev,
                    Some("deep" | "my" | "your" | "his" | "her" | "their" | "our" | "of")
                ) && !matches!(next, Some("in" | "out" | "deeply" | "slowly" | "freely")) =>
            {
                emit(
                    tokens[i].range.clone(),
                    tokens[i].text,
                    "breath",
                    "Confusable word: use noun “breath” instead of verb “breathe”.",
                );
            }

            // `affect` vs `effect`
            "affect"
                if matches!(
                    prev,
                    Some("side" | "no" | "real" | "take" | "into" | "in" | "domino" | "ripple")
                ) =>
            {
                emit(
                    tokens[i].range.clone(),
                    tokens[i].text,
                    "effect",
                    "Confusable word: use noun “effect” here instead of “affect”.",
                );
            }
            "affects" if matches!(prev, Some("side" | "visual" | "sound" | "special")) => {
                emit(
                    tokens[i].range.clone(),
                    tokens[i].text,
                    "effects",
                    "Confusable word: use noun “effects” here instead of “affects”.",
                );
            }
            "effect"
                if matches!(
                    prev,
                    Some(
                        "will"
                            | "would"
                            | "can"
                            | "could"
                            | "may"
                            | "might"
                            | "directly"
                            | "negatively"
                            | "positively"
                            | "heavily"
                            | "deeply"
                    )
                ) && !matches!(next, Some("change" | "changes" | "reform")) =>
            {
                emit(
                    tokens[i].range.clone(),
                    tokens[i].text,
                    "affect",
                    "Confusable word: use verb “affect” (influence) instead of “effect”.",
                );
            }

            // `then` vs `than` after comparatives
            "then"
                if matches!(
                    prev,
                    Some(
                        "more"
                            | "less"
                            | "better"
                            | "worse"
                            | "rather"
                            | "other"
                            | "faster"
                            | "slower"
                            | "bigger"
                            | "smaller"
                            | "higher"
                            | "lower"
                            | "older"
                            | "younger"
                            | "greater"
                            | "fewer"
                            | "sooner"
                            | "longer"
                            | "shorter"
                            | "closer"
                            | "further"
                            | "easier"
                            | "harder"
                            | "different"
                    )
                ) =>
            {
                emit(
                    tokens[i].range.clone(),
                    tokens[i].text,
                    "than",
                    "Confusable word: use “than” for comparisons instead of “then”.",
                );
            }

            // `your` vs `you're`
            "your"
                if matches!(
                    next,
                    Some(
                        "welcome"
                            | "right"
                            | "wrong"
                            | "going"
                            | "doing"
                            | "making"
                            | "looking"
                            | "trying"
                            | "kidding"
                            | "awesome"
                            | "amazing"
                            | "sure"
                            | "ready"
                    )
                ) =>
            {
                emit(
                    tokens[i].range.clone(),
                    tokens[i].text,
                    "you're",
                    "Confusable word: use contraction “you're” (“you are”) here.",
                );
            }

            // `their` vs `there` / `they're`
            "their"
                if matches!(prev, Some("over" | "out" | "right" | "sitting" | "standing"))
                    || matches!(next, Some("is" | "are" | "was" | "were" | "will")) =>
            {
                emit(
                    tokens[i].range.clone(),
                    tokens[i].text,
                    "there",
                    "Confusable word: use “there” instead of possessive “their”.",
                );
            }
            "their"
                if matches!(
                    next,
                    Some("going" | "trying" | "looking" | "making" | "working" | "coming")
                ) =>
            {
                emit(
                    tokens[i].range.clone(),
                    tokens[i].text,
                    "they're",
                    "Confusable word: use contraction “they're” (“they are”) here.",
                );
            }

            // `principal` vs `principle`
            "principal"
                if matches!(prev, Some("on" | "guiding" | "moral" | "core" | "basic"))
                    || matches!((prev2, prev), (Some("matter"), Some("of"))) =>
            {
                emit(
                    tokens[i].range.clone(),
                    tokens[i].text,
                    "principle",
                    "Confusable word: use “principle” (rule/belief) instead of “principal”.",
                );
            }
            "principals" if matches!(prev, Some("first" | "core" | "guiding" | "basic")) => {
                emit(
                    tokens[i].range.clone(),
                    tokens[i].text,
                    "principles",
                    "Confusable word: use “principles” (rules/beliefs) instead of “principals”.",
                );
            }

            // `complement` vs `compliment`
            "complement"
                if matches!(prev, Some("backhanded" | "high" | "huge" | "nice"))
                    || matches!((prev2, prev), (Some("pay" | "paid"), Some("a"))) =>
            {
                emit(
                    tokens[i].range.clone(),
                    tokens[i].text,
                    "compliment",
                    "Confusable word: use “compliment” (praise) instead of “complement”.",
                );
            }

            // `stationary` vs `stationery`
            "stationary"
                if matches!(prev, Some("office" | "wedding" | "custom"))
                    || matches!(next, Some("store" | "shop" | "paper" | "set")) =>
            {
                emit(
                    tokens[i].range.clone(),
                    tokens[i].text,
                    "stationery",
                    "Confusable word: use “stationery” for paper and writing supplies.",
                );
            }
            "stationery"
                if matches!(prev, Some("remain" | "remained" | "stay" | "stayed" | "kept"))
                    || matches!(next, Some("bike" | "bicycle" | "target" | "position")) =>
            {
                emit(
                    tokens[i].range.clone(),
                    tokens[i].text,
                    "stationary",
                    "Confusable word: use “stationary” (not moving) instead of “stationery”.",
                );
            }

            // `who's` vs `whose`
            "whose" if matches!(next, Some("going" | "coming" | "there" | "ready" | "here")) => {
                emit(
                    tokens[i].range.clone(),
                    tokens[i].text,
                    "who's",
                    "Confusable word: use contraction “who's” (“who is”) here.",
                );
            }
            "who's" if matches!(next, Some("turn" | "fault" | "idea" | "car" | "book" | "line")) => {
                emit(
                    tokens[i].range.clone(),
                    tokens[i].text,
                    "whose",
                    "Confusable word: use possessive “whose” instead of “who's”.",
                );
            }

            // `should of` / `could of` / `would of` / `must of`
            "of" if matches!(prev, Some("should" | "could" | "would" | "must")) => {
                let combined_range = tokens[i - 1].range.start..tokens[i].range.end;
                let orig = &text[combined_range.clone()];
                let repl = format!("{} have", tokens[i - 1].text);
                emit(
                    combined_range,
                    orig,
                    &repl,
                    "Confusable phrase: use “have” instead of “of” after a modal verb.",
                );
            }

            _ => {}
        }
    }

    out.sort_by_key(|i| (i.byte_range.start, i.byte_range.end));
    out
}

/// Content-word stopwords excluded from #7 Inline Echo detection.
const ECHO_STOPWORDS: &[&str] = &[
    "about", "above", "after", "again", "against", "almost", "alone", "along", "already", "also",
    "although", "always", "among", "another", "around", "asked", "away", "back", "because",
    "become", "been", "before", "began", "behind", "being", "below", "between", "both", "bring",
    "came", "cannot", "come", "comes", "coming", "could", "couldn't", "didn't", "does", "doesn't",
    "doing", "don't", "done", "down", "during", "each", "either", "else", "enough", "even", "ever",
    "every", "feel", "felt", "find", "first", "found", "four", "from", "gave", "give", "given",
    "goes", "going", "gone", "good", "great", "hadn't", "half", "hand", "hasn't", "have",
    "haven't", "having", "head", "hear", "heard", "help", "here", "high", "himself", "herself",
    "home", "house", "however", "into", "isn't", "itself", "just", "keep", "kept", "kind", "knew",
    "know", "known", "last", "later", "least", "leave", "left", "less", "life", "like", "line",
    "little", "long", "look", "looked", "looking", "made", "make", "makes", "making", "many",
    "maybe", "mean", "might", "mind", "more", "most", "much", "must", "myself", "name", "near",
    "need", "needed", "never", "next", "night", "nothing", "often", "once", "only", "open",
    "other", "others", "ours", "over", "part", "people", "place", "point", "put", "quite",
    "rather", "read", "really", "right", "room", "said", "same", "says", "second", "seem",
    "seemed", "seen", "self", "several", "shall", "she's", "should", "shouldn't", "show", "side",
    "since", "small", "some", "someone", "something", "sometimes", "soon", "start", "started",
    "still", "such", "sure", "take", "taken", "takes", "taking", "tell", "than", "that", "that's",
    "their", "theirs", "them", "themselves", "then", "there", "there's", "these", "they",
    "they're", "thing", "things", "think", "thinking", "this", "those", "though", "thought",
    "three", "through", "time", "times", "today", "together", "told", "took", "toward", "towards",
    "tried", "true", "turn", "turned", "under", "until", "upon", "used", "using", "very", "want",
    "wanted", "wasn't", "water", "well", "went", "were", "weren't", "what", "what's", "whatever",
    "when", "where", "whether", "which", "while", "whose", "will", "with", "within", "without",
    "won't", "word", "words", "work", "worked", "working", "world", "would", "wouldn't", "write",
    "writing", "year", "years", "you're", "your", "yours", "yourself",
];

fn echo_stem(word_lower: &str) -> String {
    for suffix in ["ingly", "edly", "ing", "ied", "ies", "ed", "es", "ly", "s"] {
        if let Some(stem) = word_lower.strip_suffix(suffix)
            && stem.len() >= 4
        {
            return stem.to_string();
        }
    }
    word_lower.to_string()
}

/// #7: Inline Echo & Proximity Radar.
/// Flags unintentional repetitions of content words (len >= 4) within `window_words` (default 40),
/// skipping Light mode so casual prompts stay quiet. Optionally enriches suggestions via
/// `synonym_provider` (plugged into Jinrai's offline SQLite Lexicon).
pub fn check_echo_issues<F>(
    text: &str,
    mode: GrammarMode,
    ignored_rules: &[String],
    active_cursor: Option<usize>,
    window_words: usize,
    mut synonym_provider: F,
) -> Vec<GrammarIssue>
where
    F: FnMut(&str) -> Vec<String>,
{
    if mode == GrammarMode::Light
        || text.trim().is_empty()
        || ignored_rules
            .iter()
            .any(|r| r.trim().eq_ignore_ascii_case(RULE_WORD_ECHO))
    {
        return Vec::new();
    }

    let mask = compute_prose_mask(text);
    let tokens = tokenize_prose_words(text, &mask);
    if tokens.len() < 4 {
        return Vec::new();
    }
    let stops: HashSet<&'static str> = ECHO_STOPWORDS.iter().copied().collect();
    let line_starts = build_line_starts(text);
    let quiet = active_cursor.map(|c| active_word_window(text, c));
    let mut last_seen: HashMap<String, usize> = HashMap::new();
    let mut out = Vec::new();

    for (idx, tok) in tokens.iter().enumerate() {
        let low = tok.text.to_ascii_lowercase();
        if low.len() < 4 || stops.contains(low.as_str()) {
            continue;
        }
        // Skip capitalized proper nouns in the middle of a sentence (character/place names)
        let is_mid_sentence_proper = tok.text.chars().next().is_some_and(|c| c.is_uppercase())
            && idx > 0
            && tokens[idx - 1].sentence_idx == tok.sentence_idx;
        if is_mid_sentence_proper {
            continue;
        }
        let stem = echo_stem(&low);
        if stops.contains(stem.as_str()) {
            continue;
        }

        if let Some(&prev_idx) = last_seen.get(&stem) {
            let dist = idx.saturating_sub(prev_idx);
            if dist >= 2 && dist <= window_words && !cursor_touches(quiet.as_ref(), &tok.range) {
                let (line, col) = byte_to_line_col(&line_starts, text, tok.range.start);
                let syns = synonym_provider(&low);
                let suggestions = syns
                    .into_iter()
                    .filter(|s| !s.eq_ignore_ascii_case(tok.text))
                    .take(3)
                    .map(|syn| {
                        let cased = match_replacement_case(tok.text, &syn);
                        GrammarSuggestion {
                            label: format!("Swap with “{cased}” (Lexicon)"),
                            replacement: cased,
                        }
                    })
                    .collect::<Vec<_>>();
                let prev_word = tokens[prev_idx].text;
                out.push(GrammarIssue {
                    byte_range: tok.range.clone(),
                    line,
                    col,
                    rule_name: RULE_WORD_ECHO.to_string(),
                    kind_label: "echo".to_string(),
                    severity: GrammarSeverity::Style,
                    message: format!(
                        "Echo: “{}” repeats “{prev_word}” {dist} words earlier — open Lexicon (Alt+L) for synonyms.",
                        tok.text
                    ),
                    snippet: extract_snippet(text, &tok.range),
                    suggestions,
                });
            }
        }
        last_seen.insert(stem, idx);
    }

    out
}

/// #14: Local Voice Fingerprint & Personal Crutch-Word Analytics types.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypoPairStat {
    pub from_word: String,
    pub to_word: String,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleDismissalStat {
    pub rule_name: String,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrutchWordStat {
    pub word: String,
    pub count: usize,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct WritingVoiceSnapshot {
    pub total_words: usize,
    pub total_sentences: usize,
    pub prompts_analyzed: usize,
    pub top_typos: Vec<TypoPairStat>,
    pub top_crutches: Vec<CrutchWordStat>,
    pub top_dismissed_rules: Vec<RuleDismissalStat>,
}

impl WritingVoiceSnapshot {
    pub fn avg_sentence_words(&self) -> f32 {
        if self.total_sentences == 0 {
            0.0
        } else {
            self.total_words as f32 / self.total_sentences as f32
        }
    }

    pub fn is_empty(&self) -> bool {
        self.prompts_analyzed == 0
            && self.top_typos.is_empty()
            && self.top_crutches.is_empty()
            && self.top_dismissed_rules.is_empty()
    }
}

/// Curated crutch words & hedge phrases tracked for local Voice Fingerprint analytics (#14).
pub const CRUTCH_WORDS: &[&str] = &[
    "just",
    "really",
    "very",
    "actually",
    "basically",
    "literally",
    "suddenly",
    "perhaps",
    "maybe",
    "somehow",
    "somewhat",
    "quite",
    "pretty",
    "totally",
    "simply",
    "honestly",
    "definitely",
    "certainly",
    "obviously",
    "clearly",
    "virtually",
    "essentially",
];

/// Scans prose for word count, sentence count, and crutch-word frequencies (zero-token, <1 ms).
pub fn scan_crutch_words_and_cadence(text: &str) -> (usize, usize, Vec<(String, usize)>) {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.starts_with('/') || trimmed.starts_with(':') {
        return (0, 0, Vec::new());
    }
    let mask = compute_prose_mask(text);
    let tokens = tokenize_prose_words(text, &mask);
    let total_words = tokens.len();
    if total_words == 0 {
        return (0, 0, Vec::new());
    }
    let mut sentence_ids = HashSet::new();
    let crutch_set: HashSet<&'static str> = CRUTCH_WORDS.iter().copied().collect();
    let mut crutch_counts: HashMap<String, usize> = HashMap::new();

    for tok in &tokens {
        sentence_ids.insert(tok.sentence_idx);
        let low = tok.text.to_ascii_lowercase();
        if crutch_set.contains(low.as_str()) {
            *crutch_counts.entry(low).or_insert(0) += 1;
        }
    }

    let mut pairs: Vec<(String, usize)> = crutch_counts.into_iter().collect();
    pairs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    (total_words, sentence_ids.len().max(1), pairs)
}

/// Formats the local SQLite Voice Fingerprint & Personal Analytics into a compact Markdown section
/// appended to `/radar` and `/grammar` reports.
pub fn format_voice_analytics_markdown(snap: &WritingVoiceSnapshot) -> String {
    if snap.is_empty() {
        return String::new();
    }
    let mut md = String::from("\n### Voice Fingerprint & Personal Analytics *(100% local)*\n\n");
    if snap.prompts_analyzed > 0 {
        let _ = writeln!(
            md,
            "- **Baseline:** {} words across {} drafts • avg **{:.1} words/sentence**",
            snap.total_words,
            snap.prompts_analyzed,
            snap.avg_sentence_words()
        );
    }
    if !snap.top_crutches.is_empty() {
        let list = snap
            .top_crutches
            .iter()
            .take(6)
            .map(|c| format!("`{}` ({})", c.word, c.count))
            .collect::<Vec<_>>()
            .join(", ");
        let _ = writeln!(md, "- **Top crutch words:** {list}");
    }
    if !snap.top_typos.is_empty() {
        let list = snap
            .top_typos
            .iter()
            .take(6)
            .map(|t| {
                if t.count >= 3 {
                    format!("`{}` → `{}` ({}×, auto-learned)", t.from_word, t.to_word, t.count)
                } else {
                    format!("`{}` → `{}` ({}×)", t.from_word, t.to_word, t.count)
                }
            })
            .collect::<Vec<_>>()
            .join(", ");
        let _ = writeln!(md, "- **Recurring typo pairs:** {list}");
    }
    if !snap.top_dismissed_rules.is_empty() {
        let list = snap
            .top_dismissed_rules
            .iter()
            .take(5)
            .map(|r| format!("`{}` ({}×)", r.rule_name, r.count))
            .collect::<Vec<_>>()
            .join(", ");
        let _ = writeln!(md, "- **Most muted rules:** {list}");
    }
    md
}

/// #17: Opt-In Inline Safe Auto-Correct (Undoable on Backspace).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutocorrectEdit {
    pub word_range: Range<usize>,
    pub original: String,
    pub corrected: String,
    pub trigger_len: usize,
    pub from_personal: bool,
}

/// Curated unambiguous fat-finger typos & common missing-apostrophe contractions.
/// Every entry is strictly non-word or unambiguous so false positives stay near zero.
const SAFE_AUTOCORRECT_TABLE: &[(&str, &str)] = &[
    ("teh", "the"),
    ("hte", "the"),
    ("adn", "and"),
    ("nad", "and"),
    ("taht", "that"),
    ("thta", "that"),
    ("wiht", "with"),
    ("wtih", "with"),
    ("thier", "their"),
    ("recieve", "receive"),
    ("recieved", "received"),
    ("recieving", "receiving"),
    ("beleive", "believe"),
    ("beleived", "believed"),
    ("seperate", "separate"),
    ("seperated", "separated"),
    ("definately", "definitely"),
    ("definitly", "definitely"),
    ("occured", "occurred"),
    ("occuring", "occurring"),
    ("untill", "until"),
    ("becuase", "because"),
    ("beacuse", "because"),
    ("becasue", "because"),
    ("wich", "which"),
    ("whcih", "which"),
    ("waht", "what"),
    ("whta", "what"),
    ("jsut", "just"),
    ("jstu", "just"),
    ("dont", "don't"),
    ("cant", "can't"),
    ("wont", "won't"),
    ("didnt", "didn't"),
    ("doesnt", "doesn't"),
    ("isnt", "isn't"),
    ("arent", "aren't"),
    ("wasnt", "wasn't"),
    ("werent", "weren't"),
    ("hasnt", "hasn't"),
    ("havent", "haven't"),
    ("hadnt", "hadn't"),
    ("couldnt", "couldn't"),
    ("shouldnt", "shouldn't"),
    ("wouldnt", "wouldn't"),
    ("youre", "you're"),
    ("theyre", "they're"),
    ("weve", "we've"),
    ("thats", "that's"),
    ("whats", "what's"),
    ("theres", "there's"),
    ("alot", "a lot"),
    ("accomodate", "accommodate"),
    ("acheive", "achieve"),
    ("adress", "address"),
    ("begining", "beginning"),
    ("buisness", "business"),
    ("calender", "calendar"),
    ("commitee", "committee"),
    ("concious", "conscious"),
    ("enviroment", "environment"),
    ("existance", "existence"),
    ("foriegn", "foreign"),
    ("freind", "friend"),
    ("goverment", "government"),
    ("grammer", "grammar"),
    ("happend", "happened"),
    ("independant", "independent"),
    ("knowlege", "knowledge"),
    ("managment", "management"),
    ("millenium", "millennium"),
    ("neccessary", "necessary"),
    ("noticable", "noticeable"),
    ("ocassion", "occasion"),
    ("parliment", "parliament"),
    ("persistant", "persistent"),
    ("posession", "possession"),
    ("prefered", "preferred"),
    ("priviledge", "privilege"),
    ("publically", "publicly"),
    ("realy", "really"),
    ("reccomend", "recommend"),
    ("refered", "referred"),
    ("relevent", "relevant"),
    ("rythm", "rhythm"),
    ("sucessful", "successful"),
    ("suprise", "surprise"),
    ("tommorow", "tomorrow"),
    ("tounge", "tongue"),
    ("truely", "truly"),
    ("wierd", "weird"),
    ("writting", "writing"),
];

fn lookup_safe_autocorrect(word_lower: &str) -> Option<&'static str> {
    SAFE_AUTOCORRECT_TABLE
        .iter()
        .find(|&&(k, _)| k == word_lower)
        .map(|&(_, v)| v)
}

/// Checks if the word immediately before a freshly typed delimiter at `cursor_byte` qualifies for
/// safe inline auto-correct (personal learned pairs → curated unambiguous table → `THis` double-cap).
pub fn check_safe_autocorrect(
    text: &str,
    cursor_byte: usize,
    personal_pairs: &HashMap<String, String>,
) -> Option<AutocorrectEdit> {
    if cursor_byte == 0 || cursor_byte > text.len() || !text.is_char_boundary(cursor_byte) {
        return None;
    }
    let before = &text[..cursor_byte];
    let trigger_ch = before.chars().next_back()?;
    if !matches!(trigger_ch, ' ' | '.' | ',' | '!' | '?' | ';' | ':') {
        return None;
    }
    let trigger_len = trigger_ch.len_utf8();
    let word_end = cursor_byte - trigger_len;
    if word_end == 0 {
        return None;
    }

    // Never autocorrect inside code fences, inline code, slash/Ex commands, URLs, or `@` refs.
    let mask = compute_prose_mask(text);
    if !mask.get(word_end - 1).copied().unwrap_or(false) {
        return None;
    }

    // Walk back across the word right before the trigger char
    let mut word_start = word_end;
    for (idx, ch) in text[..word_end].char_indices().rev() {
        if ch.is_alphabetic() {
            word_start = idx;
        } else {
            break;
        }
    }
    if word_start >= word_end {
        return None;
    }
    // Skip if preceded by `@`, `/`, `\`, `_`, or digits (paths/handles/identifiers)
    if word_start > 0
        && let Some(prev_ch) = text[..word_start].chars().next_back()
        && (prev_ch.is_alphanumeric() || matches!(prev_ch, '@' | '/' | '\\' | '_' | '.' | ':' | '-'))
    {
        return None;
    }

    let word = &text[word_start..word_end];
    let low = word.to_ascii_lowercase();

    // 1. Personal high-confidence learned typo pairs (from SQLite #14, accepted >= 3x)
    if let Some(learned) = personal_pairs.get(&low) {
        let corrected = match_replacement_case(word, learned);
        if corrected != word {
            return Some(AutocorrectEdit {
                word_range: word_start..word_end,
                original: word.to_string(),
                corrected,
                trigger_len,
                from_personal: true,
            });
        }
    }

    // 2. Curated unambiguous typo table
    if let Some(fixed) = lookup_safe_autocorrect(&low) {
        let corrected = match_replacement_case(word, fixed);
        if corrected != word {
            return Some(AutocorrectEdit {
                word_range: word_start..word_end,
                original: word.to_string(),
                corrected,
                trigger_len,
                from_personal: false,
            });
        }
    }

    // 3. Double-cap typo (`THis` -> `This`, `THe` -> `The`): exactly 2 leading uppercase chars
    //    followed by >= 1 lowercase char, excluding pluralized 2-letter acronyms (`IDs`, `PRs`, `OSs`).
    let chars: Vec<char> = word.chars().collect();
    if chars.len() >= 3
        && chars[0].is_uppercase()
        && chars[1].is_uppercase()
        && chars[2..].iter().all(|c| c.is_lowercase())
        && !(chars.len() == 3 && chars[2] == 's')
    {
        let mut corrected = String::with_capacity(word.len());
        corrected.push(chars[0]);
        for lc in chars[1].to_lowercase() {
            corrected.push(lc);
        }
        for &c in &chars[2..] {
            corrected.push(c);
        }
        if corrected != word {
            return Some(AutocorrectEdit {
                word_range: word_start..word_end,
                original: word.to_string(),
                corrected,
                trigger_len,
                from_personal: false,
            });
        }
    }

    None
}

// ============================================================================
// Phase 1.1A — Live Style-Guide Rules (#3), Acronym First-Use (#5),
// Clarity Compression (#10), Markdown Structure (#20), Project Typos (#1),
// and Pre-Flight Proofread Report (#18)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StylePov {
    FirstPerson,
    ThirdPerson,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StyleTense {
    Past,
    Present,
}

/// Live rules parsed from `bible/style-guide.md` or `style-guide.md`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StyleGuideRules {
    pub banned_words: Vec<String>,
    pub pov: Option<StylePov>,
    pub tense: Option<StyleTense>,
    pub dialect: Option<GrammarDialect>,
}

impl StyleGuideRules {
    pub fn is_empty(&self) -> bool {
        self.banned_words.is_empty()
            && self.pov.is_none()
            && self.tense.is_none()
            && self.dialect.is_none()
    }
}

/// Parses `style-guide.md` into structured live rules (banned/avoid words, POV, tense, dialect).
pub fn parse_style_guide_rules(style_guide: &str) -> StyleGuideRules {
    let mut rules = StyleGuideRules {
        banned_words: crate::manuscript::parse_style_guide_banned_words(style_guide),
        ..Default::default()
    };
    for line in style_guide.lines() {
        let low = line.trim().to_ascii_lowercase();
        if low.is_empty() {
            continue;
        }
        if rules.pov.is_none() && (low.contains("pov:") || low.contains("point of view:")) {
            if low.contains("third") || low.contains("3rd") {
                rules.pov = Some(StylePov::ThirdPerson);
            } else if low.contains("first") || low.contains("1st") {
                rules.pov = Some(StylePov::FirstPerson);
            }
        }
        if rules.tense.is_none() && low.contains("tense:") {
            if low.contains("past") {
                rules.tense = Some(StyleTense::Past);
            } else if low.contains("present") {
                rules.tense = Some(StyleTense::Present);
            }
        }
        if rules.dialect.is_none() && (low.contains("dialect:") || low.contains("spelling:")) {
            if low.contains("british") || low.contains("uk") || low.contains("en-gb") {
                rules.dialect = Some(GrammarDialect::British);
            } else if low.contains("canadian") || low.contains("ca") || low.contains("en-ca") {
                rules.dialect = Some(GrammarDialect::Canadian);
            } else if low.contains("australian") || low.contains("au") || low.contains("en-au") {
                rules.dialect = Some(GrammarDialect::Australian);
            } else if low.contains("american") || low.contains("us") || low.contains("en-us") {
                rules.dialect = Some(GrammarDialect::American);
            }
        }
    }
    rules
}

/// Computes a byte mask marking bytes inside quotation marks (`"..."` or `“...”`) so narration-only
/// rules (such as Third-Person POV drift) never false-positive on character dialogue.
fn compute_dialogue_mask(text: &str) -> Vec<bool> {
    let mut in_quote = false;
    let mut mask = vec![false; text.len()];
    for (idx, ch) in text.char_indices() {
        let len = ch.len_utf8();
        match ch {
            '“' => {
                in_quote = true;
                for b in &mut mask[idx..idx + len] {
                    *b = true;
                }
            }
            '”' => {
                for b in &mut mask[idx..idx + len] {
                    *b = true;
                }
                in_quote = false;
            }
            '"' => {
                in_quote = !in_quote;
                mask[idx] = true;
            }
            '\n' => {
                // Reset unclosed quotes across blank lines/paragraphs
                if text[idx + 1..].starts_with('\n') {
                    in_quote = false;
                }
            }
            _ => {
                if in_quote {
                    for b in &mut mask[idx..idx + len] {
                        *b = true;
                    }
                }
            }
        }
    }
    mask
}

fn make_editorial_issue(
    line_starts: &[usize],
    text: &str,
    byte_range: Range<usize>,
    rule_name: &str,
    kind_label: &str,
    severity: GrammarSeverity,
    message: String,
    suggestions: Vec<GrammarSuggestion>,
) -> GrammarIssue {
    let (line, col) = byte_to_line_col(line_starts, text, byte_range.start);
    let snippet = extract_snippet(text, &byte_range);
    GrammarIssue {
        byte_range,
        line,
        col,
        rule_name: rule_name.to_string(),
        kind_label: kind_label.to_string(),
        severity,
        message,
        snippet,
        suggestions,
    }
}

/// #3 Live `style-guide.md` Rule Engine: emits real squiggles for banned/crutch words and POV
/// drift (skipping quoted dialogue so third-person fiction dialogue never false-positives!).
pub fn check_style_guide_issues(
    text: &str,
    rules: &StyleGuideRules,
    ignored_rules: &[String],
    active_cursor: Option<usize>,
    file_path: Option<&str>,
) -> Vec<GrammarIssue> {
    if rules.is_empty() || ignored_rules.iter().any(|r| r == RULE_STYLE_GUIDE) {
        return Vec::new();
    }
    let line_starts = build_line_starts(text);
    let mask = compute_prose_mask_for_file(text, file_path);
    let tokens = tokenize_prose_words(text, &mask);
    let dialogue = compute_dialogue_mask(text);
    let mut out = Vec::new();

    // 1. Banned / avoid words (single-word and multi-word phrases)
    let banned_single: HashSet<&str> = rules
        .banned_words
        .iter()
        .filter(|w| !w.contains(' '))
        .map(String::as_str)
        .collect();
    let banned_phrases: Vec<Vec<&str>> = rules
        .banned_words
        .iter()
        .filter(|w| w.contains(' '))
        .map(|p| p.split_whitespace().collect())
        .filter(|v: &Vec<&str>| v.len() >= 2)
        .collect();

    for (ti, tok) in tokens.iter().enumerate() {
        if active_cursor.is_some_and(|c| c >= tok.range.start && c <= tok.range.end) {
            continue;
        }
        let low = tok.text.to_ascii_lowercase();
        if banned_single.contains(low.as_str()) {
            out.push(make_editorial_issue(
                &line_starts,
                text,
                tok.range.clone(),
                RULE_STYLE_GUIDE,
                "style-guide",
                GrammarSeverity::Style,
                format!(
                    "Style guide avoids \"{}\" — open Lexicon (Alt+L) for stronger alternatives",
                    tok.text
                ),
                Vec::new(),
            ));
            continue;
        }
        // Multi-word banned phrases
        for phrase in &banned_phrases {
            if ti + phrase.len() <= tokens.len()
                && tokens[ti].sentence_idx == tokens[ti + phrase.len() - 1].sentence_idx
                && phrase
                    .iter()
                    .enumerate()
                    .all(|(k, pw)| tokens[ti + k].text.eq_ignore_ascii_case(pw))
            {
                let span = tokens[ti].range.start..tokens[ti + phrase.len() - 1].range.end;
                if active_cursor.is_some_and(|c| c >= span.start && c <= span.end) {
                    continue;
                }
                let matched = &text[span.clone()];
                out.push(make_editorial_issue(
                    &line_starts,
                    text,
                    span,
                    RULE_STYLE_GUIDE,
                    "style-guide",
                    GrammarSeverity::Style,
                    format!("Style guide avoids phrase \"{matched}\""),
                    Vec::new(),
                ));
            }
        }
        // 2. Third-person POV drift in narration (strictly outside dialogue quotes!)
        if rules.pov == Some(StylePov::ThirdPerson)
            && !dialogue.get(tok.range.start).copied().unwrap_or(false)
            && matches!(tok.text, "I" | "I'm" | "I've" | "I'd" | "I'll" | "myself")
        {
            out.push(make_editorial_issue(
                &line_starts,
                text,
                tok.range.clone(),
                RULE_STYLE_GUIDE,
                "style-guide",
                GrammarSeverity::Grammar,
                format!(
                    "POV drift: first-person \"{}\" in Third-Person narration (outside quotes)",
                    tok.text
                ),
                Vec::new(),
            ));
        }
    }

    out
}

/// Curated universal acronyms that never need first-use expansion.
const UNIVERSAL_ACRONYMS: &[&str] = &[
    "AI", "AM", "API", "ARR", "ASCII", "AWS", "B2B", "B2C", "CEO", "CFG", "CFO", "CLI", "COO",
    "CPU", "CSS", "CSV", "CTO", "CUDA", "DIY", "DM", "DNS", "DOCX", "EST", "ETA", "EU", "FAQ",
    "FLUX", "FPS", "FTP", "FYI", "GB", "GBP", "GDP", "GGUF", "GIF", "GMT", "GPS", "GPU", "GPUI",
    "GUI", "HR", "HTML", "HTTP", "HTTPS", "ID", "IDE", "IP", "IPO", "ISO", "IT", "JPEG", "JPG",
    "JSON", "KPI", "LAN", "LED", "LLM", "LORA", "LTV", "MB", "MD", "ML", "MOSS", "MP", "MP3",
    "MP4", "MRR", "MVP", "NASA", "NDA", "OCR", "ODP", "ODT", "OK", "OS", "PDF", "PHP", "PM",
    "PNG", "POV", "PPTX", "PR", "PST", "QA", "Q1", "Q2", "Q3", "Q4", "QR", "QWEN", "RAG", "RAM",
    "REST", "RGB", "ROI", "RSS", "SDK", "SDXL", "SEO", "SKU", "SLA", "SMS", "SQL", "SSD", "SSH",
    "SSL", "STT", "SVG", "TB", "TBD", "TLS", "TOML", "TSV", "TTS", "TV", "UI", "UK", "UN", "URL",
    "US", "USA", "USB", "USD", "UTC", "UTF", "UX", "VIP", "VPN", "VRAM", "WAN", "WEBP", "WIFI",
    "XLSX", "XML", "YAML", "YTD",
];

/// #5 Acronym & Jargon First-Use Checker: flags undefined 2–6 char uppercase acronyms on first
/// mention (skipping `UNIVERSAL_ACRONYMS` and Markdown headings) and detects redundant
/// re-expansions (`Full Name (ACR)` used more than once).
pub fn check_acronym_issues(
    text: &str,
    mode: GrammarMode,
    ignored_rules: &[String],
    active_cursor: Option<usize>,
    file_path: Option<&str>,
) -> Vec<GrammarIssue> {
    if mode == GrammarMode::Light
        || ignored_rules.iter().any(|r| r == RULE_ACRONYM_FIRST_USE)
    {
        return Vec::new();
    }
    let line_starts = build_line_starts(text);
    let universal: HashSet<&str> = UNIVERSAL_ACRONYMS.iter().copied().collect();
    let mask = compute_prose_mask_for_file(text, file_path);
    let mut defined: HashSet<String> = HashSet::new();
    let mut flagged_undefined: HashSet<String> = HashSet::new();
    let mut out = Vec::new();

    // Scan uppercase tokens across prose lines (skipping ATX heading lines)
    let mut offset = 0usize;
    for raw_line in text.split_inclusive('\n') {
        let trimmed = raw_line.trim_start();
        if trimmed.starts_with('#') {
            offset += raw_line.len();
            continue;
        }
        let bytes = raw_line.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            if !bytes[i].is_ascii_uppercase() || !mask.get(offset + i).copied().unwrap_or(false) {
                i += 1;
                continue;
            }
            let start = i;
            while i < bytes.len()
                && (bytes[i].is_ascii_uppercase() || bytes[i].is_ascii_digit())
                && mask.get(offset + i).copied().unwrap_or(false)
            {
                i += 1;
            }
            let end = i;
            let left_ok = start == 0 || !bytes[start - 1].is_ascii_alphanumeric();
            let right_ok = end == bytes.len()
                || !bytes[end].is_ascii_alphanumeric()
                || (bytes[end] == b's'
                    && (end + 1 == bytes.len() || !bytes[end + 1].is_ascii_alphanumeric()));
            if !left_ok || !right_ok {
                continue;
            }
            let acr = &raw_line[start..end];
            if acr.len() < 2
                || acr.len() > 6
                || !acr.bytes().all(|b| b.is_ascii_uppercase())
                || universal.contains(acr)
            {
                continue;
            }
            // Skip Roman numerals (`II`, `III`, `IV`, `VI`, `VII`, `VIII`, `IX`, `XI`, `XII`)
            if matches!(
                acr,
                "II" | "III" | "IV" | "VI" | "VII" | "VIII" | "IX" | "XI" | "XII"
            ) {
                continue;
            }
            let abs_range = (offset + start)..(offset + end);
            if active_cursor.is_some_and(|c| c >= abs_range.start && c <= abs_range.end) {
                continue;
            }

            // Is this an inline definition `Full Name (ACR)` or `ACR (Full Name)`?
            let prev_char = raw_line[..start].chars().next_back();
            let next_char = raw_line[end..].chars().next();
            let is_paren_def = prev_char == Some('(') && next_char == Some(')');
            let is_followed_by_paren = raw_line[end..].trim_start().starts_with('(');
            if is_paren_def || is_followed_by_paren {
                if !defined.insert(acr.to_string()) {
                    out.push(make_editorial_issue(
                        &line_starts,
                        text,
                        abs_range,
                        RULE_ACRONYM_FIRST_USE,
                        "acronym",
                        GrammarSeverity::Style,
                        format!(
                            "Acronym \"{acr}\" was already expanded earlier — use \"{acr}\" directly"
                        ),
                        Vec::new(),
                    ));
                }
                continue;
            }

            if !defined.contains(acr) && flagged_undefined.insert(acr.to_string()) {
                out.push(make_editorial_issue(
                    &line_starts,
                    text,
                    abs_range,
                    RULE_ACRONYM_FIRST_USE,
                    "acronym",
                    GrammarSeverity::Style,
                    format!(
                        "Undefined acronym \"{acr}\" on first mention — consider expanding once as Full Term ({acr})"
                    ),
                    Vec::new(),
                ));
            }
        }
        offset += raw_line.len();
    }
    out
}

/// High-precision nominalization & bureaucratic bloat table `(phrase, crisp_replacement, reason)`.
const CLARITY_REPLACEMENTS: &[(&str, &str, &str)] = &[
    ("at this point in time", "now", "Wordy phrase — tighten for clarity"),
    ("at the present time", "now", "Wordy phrase — tighten for clarity"),
    ("due to the fact that", "because", "Wordy conjunction — tighten for clarity"),
    ("in spite of the fact that", "although", "Wordy conjunction — tighten for clarity"),
    ("for the purpose of", "for", "Wordy preposition — tighten for clarity"),
    ("in the event that", "if", "Wordy conditional — tighten for clarity"),
    ("in order to", "to", "Wordy infinitive — tighten for clarity"),
    ("in close proximity to", "near", "Wordy phrase — tighten for clarity"),
    ("a large number of", "many", "Wordy quantifier — tighten for clarity"),
    ("on a daily basis", "daily", "Wordy adverbial — tighten for clarity"),
    ("take into consideration", "consider", "Nominalization — prefer the direct verb"),
    ("come to a conclusion", "conclude", "Nominalization — prefer the direct verb"),
    ("make a decision", "decide", "Nominalization — prefer the direct verb"),
    ("make an adjustment to", "adjust", "Nominalization — prefer the direct verb"),
    ("conduct an investigation", "investigate", "Nominalization — prefer the direct verb"),
    ("give an indication of", "indicate", "Nominalization — prefer the direct verb"),
    ("has the ability to", "can", "Wordy modal phrase — tighten for clarity"),
    ("is indicative of", "indicates", "Weak verb + adjective — prefer the direct verb"),
    ("prior to", "before", "Bureaucratic phrasing — prefer plain English"),
    ("subsequent to", "after", "Bureaucratic phrasing — prefer plain English"),
    ("with regard to", "about", "Bureaucratic phrasing — prefer plain English"),
    ("first and foremost", "first", "Redundant pair — tighten for clarity"),
    ("each and every", "each", "Redundant pair — tighten for clarity"),
    ("basic fundamentals", "fundamentals", "Redundant modifier — tighten for clarity"),
    ("end result", "result", "Redundant modifier — tighten for clarity"),
    ("past history", "history", "Redundant modifier — tighten for clarity"),
    ("unexpected surprise", "surprise", "Redundant modifier — tighten for clarity"),
    ("completely eliminate", "eliminate", "Redundant adverb — tighten for clarity"),
    ("utilize", "use", "Plain English — prefer \"use\""),
    ("utilizes", "uses", "Plain English — prefer \"uses\""),
    ("utilized", "used", "Plain English — prefer \"used\""),
    ("utilizing", "using", "Plain English — prefer \"using\""),
];

/// #10 Clarity / Plain-English & Passive-Voice Compression: flags nominalizations and
/// bureaucratic bloat with 1-keystroke case-matched tightening (active in Standard/Strict modes).
pub fn check_clarity_issues(
    text: &str,
    mode: GrammarMode,
    ignored_rules: &[String],
    active_cursor: Option<usize>,
    file_path: Option<&str>,
) -> Vec<GrammarIssue> {
    if mode == GrammarMode::Light || ignored_rules.iter().any(|r| r == RULE_CLARITY_BLOAT) {
        return Vec::new();
    }
    let line_starts = build_line_starts(text);
    let mask = compute_prose_mask_for_file(text, file_path);
    let tokens = tokenize_prose_words(text, &mask);
    if tokens.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut occupied: Vec<Range<usize>> = Vec::new();

    for &(phrase, replacement, reason) in CLARITY_REPLACEMENTS {
        let parts: Vec<&str> = phrase.split_whitespace().collect();
        if parts.is_empty() || parts.len() > tokens.len() {
            continue;
        }
        for ti in 0..=tokens.len() - parts.len() {
            if tokens[ti].sentence_idx != tokens[ti + parts.len() - 1].sentence_idx {
                continue;
            }
            let all_match = parts
                .iter()
                .enumerate()
                .all(|(k, pw)| tokens[ti + k].text.eq_ignore_ascii_case(pw));
            if !all_match {
                continue;
            }
            let span = tokens[ti].range.start..tokens[ti + parts.len() - 1].range.end;
            if active_cursor.is_some_and(|c| c >= span.start && c <= span.end) {
                continue;
            }
            if occupied
                .iter()
                .any(|o| o.start < span.end && span.start < o.end)
            {
                continue;
            }
            let orig = &text[span.clone()];
            let cased = match_replacement_case(orig, replacement);
            occupied.push(span.clone());
            out.push(make_editorial_issue(
                &line_starts,
                text,
                span,
                RULE_CLARITY_BLOAT,
                "clarity",
                GrammarSeverity::Style,
                format!("{reason}: \"{orig}\" → \"{cased}\""),
                vec![GrammarSuggestion {
                    label: cased.clone(),
                    replacement: cased,
                }],
            ));
        }
    }
    out
}

/// #20 Structural Markdown Checks: flags broken internal `[text](#missing-heading)` anchor links
/// (comparing against live ATX heading slugs) and unclosed `**bold` emphasis inside a paragraph.
pub fn check_markdown_structure_issues(
    text: &str,
    file_path: Option<&str>,
    ignored_rules: &[String],
    active_cursor: Option<usize>,
) -> Vec<GrammarIssue> {
    if ignored_rules
        .iter()
        .any(|r| r == RULE_MARKDOWN_STRUCTURE)
    {
        return Vec::new();
    }
    // Skip non-Markdown structured formats (JSON/YAML/TOML/XML)
    if let Some(ext) = file_path
        .and_then(|p| Path::new(p).extension())
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        && matches!(ext.as_str(), "json" | "yaml" | "yml" | "toml" | "xml" | "csv" | "tsv")
    {
        return Vec::new();
    }

    let line_starts = build_line_starts(text);
    let mut out = Vec::new();
    // 1. Collect all valid ATX heading slugs (GitHub/Markdown lowercase-hyphen convention)
    let mut slugs: HashSet<String> = HashSet::new();
    let mut in_fence = false;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if !in_fence && trimmed.starts_with('#') {
            let title = trimmed.trim_start_matches('#').trim();
            let slug = markdown_heading_slug(title);
            if !slug.is_empty() {
                slugs.insert(slug);
            }
        }
    }

    // 2. Scan for broken internal `[label](#anchor)` links & unclosed `**` on a line
    in_fence = false;
    let mut offset = 0usize;
    for raw_line in text.split_inclusive('\n') {
        let trimmed = raw_line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            offset += raw_line.len();
            continue;
        }
        if in_fence || trimmed.starts_with('/') || trimmed.starts_with(':') {
            offset += raw_line.len();
            continue;
        }

        // Check `](#anchor)` references
        let mut search = 0usize;
        while let Some(rel) = raw_line[search..].find("](#") {
            let anchor_start = search + rel + 3;
            if let Some(close_rel) = raw_line[anchor_start..].find(')') {
                let anchor_end = anchor_start + close_rel;
                let anchor = raw_line[anchor_start..anchor_end].trim();
                let abs_range = (offset + anchor_start - 1)..(offset + anchor_end);
                if !anchor.is_empty()
                    && !slugs.contains(&anchor.to_ascii_lowercase())
                    && !active_cursor.is_some_and(|c| c >= abs_range.start && c <= abs_range.end)
                {
                    let closest = slugs
                        .iter()
                        .min_by_key(|s| crate::spell::damerau_levenshtein(&anchor.to_ascii_lowercase(), s))
                        .filter(|s| crate::spell::damerau_levenshtein(&anchor.to_ascii_lowercase(), s) <= 3)
                        .cloned();
                    let suggestions = closest
                        .map(|s| {
                            vec![GrammarSuggestion {
                                label: format!("#{s}"),
                                replacement: format!("#{s}"),
                            }]
                        })
                        .unwrap_or_default();
                    out.push(make_editorial_issue(
                        &line_starts,
                        text,
                        abs_range,
                        RULE_MARKDOWN_STRUCTURE,
                        "structure",
                        GrammarSeverity::Grammar,
                        format!("Broken internal link anchor \"#{anchor}\" — no matching heading found"),
                        suggestions,
                    ));
                }
                search = anchor_end + 1;
            } else {
                break;
            }
        }

        // Check unclosed `**` bold markers on non-code parts of the line
        let line_mask = compute_prose_mask_for_file(raw_line, file_path);
        let mut star_positions: Vec<usize> = Vec::new();
        let lb = raw_line.as_bytes();
        let mut i = 0usize;
        while i + 1 < lb.len() {
            if lb[i] == b'*'
                && lb[i + 1] == b'*'
                && line_mask.get(i).copied().unwrap_or(false)
                && (i == 0 || lb[i - 1] != b'*')
                && (i + 2 >= lb.len() || lb[i + 2] != b'*')
            {
                star_positions.push(i);
                i += 2;
                continue;
            }
            i += 1;
        }
        if star_positions.len() % 2 == 1
            && let Some(&last_pos) = star_positions.last()
        {
            let abs_range = (offset + last_pos)..(offset + last_pos + 2);
            if !active_cursor.is_some_and(|c| c >= offset && c <= offset + raw_line.len()) {
                out.push(make_editorial_issue(
                    &line_starts,
                    text,
                    abs_range,
                    RULE_MARKDOWN_STRUCTURE,
                    "structure",
                    GrammarSeverity::Grammar,
                    "Unclosed bold emphasis marker (`**`) on this line".to_string(),
                    Vec::new(),
                ));
            }
        }

        offset += raw_line.len();
    }
    out
}

fn markdown_heading_slug(heading: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = false;
    for ch in heading.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if (ch.is_whitespace() || ch == '-' || ch == '_') && !slug.is_empty() && !prev_dash {
            slug.push('-');
            prev_dash = true;
        }
    }
    slug.trim_end_matches('-').to_string()
}

/// #1 Project Typo Checker: surfaces near-misses against auto-harvested workspace terms
/// (`characters.md`, `glossary.md`, `story-bible/`) as high-signal Grammar issues naming the source file.
pub fn check_project_typo_issues<F>(
    text: &str,
    spell_ranges: &[Range<usize>],
    ignored_rules: &[String],
    active_cursor: Option<usize>,
    mut project_lookup: F,
) -> Vec<GrammarIssue>
where
    F: FnMut(&str) -> Option<ProjectTerm>,
{
    if spell_ranges.is_empty() || ignored_rules.iter().any(|r| r == RULE_PROJECT_TYPO) {
        return Vec::new();
    }
    let line_starts = build_line_starts(text);
    let mut out = Vec::new();
    for r in spell_ranges {
        if active_cursor.is_some_and(|c| c >= r.start && c <= r.end) {
            continue;
        }
        let Some(word) = text.get(r.clone()) else {
            continue;
        };
        if let Some(proj) = project_lookup(word) {
            out.push(make_editorial_issue(
                &line_starts,
                text,
                r.clone(),
                RULE_PROJECT_TYPO,
                "project-typo",
                GrammarSeverity::Grammar,
                format!(
                    "Project typo: did you mean \"{}\" from `{}`?",
                    proj.display, proj.source_rel
                ),
                vec![GrammarSuggestion {
                    label: proj.display.clone(),
                    replacement: proj.display,
                }],
            ));
        }
    }
    out
}

/// One line-indexed entry in a Pre-Flight Proofread Summary (`#18`).
#[derive(Debug, Clone)]
pub struct PreflightItem {
    pub category: &'static str,
    pub line: usize,
    pub byte_range: Range<usize>,
    pub snippet: String,
    pub message: String,
    pub rule_name: String,
    pub suggestion: Option<String>,
}

/// Aggregate counters for the Pre-Flight Proofread Checklist strip (`#18`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PreflightCounts {
    pub typos: usize,
    pub project_typos: usize,
    pub grammar: usize,
    pub clarity: usize,
    pub acronyms: usize,
    pub echoes: usize,
    pub consistency: usize,
    pub style_guide: usize,
    pub structure: usize,
}

impl PreflightCounts {
    pub fn total(&self) -> usize {
        self.typos
            + self.project_typos
            + self.grammar
            + self.clarity
            + self.acronyms
            + self.echoes
            + self.consistency
            + self.style_guide
            + self.structure
    }

    pub fn summary_strip(&self) -> String {
        if self.total() == 0 {
            return "Pre-Flight Clean ✓ (0 issues)".to_string();
        }
        let mut parts = Vec::new();
        let all_typos = self.typos + self.project_typos;
        if all_typos > 0 {
            parts.push(format!("{all_typos} typo{}", if all_typos == 1 { "" } else { "s" }));
        }
        if self.grammar > 0 {
            parts.push(format!("{} grammar", self.grammar));
        }
        if self.style_guide > 0 {
            parts.push(format!("{} style-guide", self.style_guide));
        }
        if self.acronyms > 0 {
            parts.push(format!("{} acronym{}", self.acronyms, if self.acronyms == 1 { "" } else { "s" }));
        }
        if self.clarity > 0 {
            parts.push(format!("{} clarity", self.clarity));
        }
        if self.echoes > 0 {
            parts.push(format!("{} echo{}", self.echoes, if self.echoes == 1 { "" } else { "es" }));
        }
        if self.consistency > 0 {
            parts.push(format!("{} consistency", self.consistency));
        }
        if self.structure > 0 {
            parts.push(format!("{} structure", self.structure));
        }
        parts.join(" • ")
    }
}

#[derive(Debug, Clone, Default)]
pub struct PreflightReport {
    pub doc_label: String,
    pub counts: PreflightCounts,
    pub items: Vec<PreflightItem>,
}

impl PreflightReport {
    pub fn format_markdown(&self) -> String {
        let mut md = format!(
            "### Pre-Flight Proofread Checklist — `{}`\n\n**{}**\n",
            self.doc_label,
            self.counts.summary_strip()
        );
        if self.items.is_empty() {
            md.push_str("\nReady to send or export.\n");
            return md;
        }
        md.push('\n');
        for (i, item) in self.items.iter().take(40).enumerate() {
            let fix = item
                .suggestion
                .as_deref()
                .map(|s| format!(" → `{s}`"))
                .unwrap_or_default();
            let _ = writeln!(
                md,
                "{}. **L{}** `[{}]` `{}`{} — {}",
                i + 1,
                item.line,
                item.category,
                item.snippet,
                fix,
                item.message
            );
        }
        if self.items.len() > 40 {
            let _ = writeln!(md, "\n*…and {} more issues.*", self.items.len() - 40);
        }
        md
    }
}

fn byte_offset_to_line_1based(text: &str, byte_offset: usize) -> usize {
    let clamped = byte_offset.min(text.len());
    text[..clamped].bytes().filter(|&b| b == b'\n').count() + 1
}

/// Builds a unified, line-indexed Pre-Flight Proofread Checklist (`#18`) combining spell typos
/// and all grammar/editorial/style-guide/acronym/clarity/structure diagnostics.
pub fn build_preflight_report(
    doc_label: &str,
    text: &str,
    spell_ranges: &[Range<usize>],
    spell_suggestions: &[(Range<usize>, Option<String>)],
    grammar_issues: &[GrammarIssue],
) -> PreflightReport {
    let mut report = PreflightReport {
        doc_label: doc_label.to_string(),
        ..Default::default()
    };
    let mut covered_ranges: Vec<Range<usize>> = Vec::new();

    for issue in grammar_issues {
        let cat = match issue.rule_name.as_str() {
            RULE_PROJECT_TYPO => {
                report.counts.project_typos += 1;
                "Project Typo"
            }
            RULE_STYLE_GUIDE => {
                report.counts.style_guide += 1;
                "Style Guide"
            }
            RULE_ACRONYM_FIRST_USE => {
                report.counts.acronyms += 1;
                "Acronym"
            }
            RULE_CLARITY_BLOAT => {
                report.counts.clarity += 1;
                "Clarity"
            }
            RULE_WORD_ECHO => {
                report.counts.echoes += 1;
                "Echo"
            }
            RULE_STYLE_CONSISTENCY => {
                report.counts.consistency += 1;
                "Consistency"
            }
            RULE_MARKDOWN_STRUCTURE => {
                report.counts.structure += 1;
                "Structure"
            }
            _ => {
                report.counts.grammar += 1;
                "Grammar"
            }
        };
        covered_ranges.push(issue.byte_range.clone());
        let snippet = text
            .get(issue.byte_range.clone())
            .unwrap_or("")
            .trim()
            .chars()
            .take(48)
            .collect();
        report.items.push(PreflightItem {
            category: cat,
            line: byte_offset_to_line_1based(text, issue.byte_range.start),
            byte_range: issue.byte_range.clone(),
            snippet,
            message: issue.message.clone(),
            rule_name: issue.rule_name.clone(),
            suggestion: issue.suggestions.first().map(|s| s.replacement.clone()),
        });
    }

    for r in spell_ranges {
        let already_project_typo = covered_ranges
            .iter()
            .any(|cr| cr.start < r.end && r.start < cr.end);
        if already_project_typo {
            continue;
        }
        report.counts.typos += 1;
        let word = text.get(r.clone()).unwrap_or("").to_string();
        let sugg = spell_suggestions
            .iter()
            .find(|(sr, _)| sr == r)
            .and_then(|(_, s)| s.clone());
        report.items.push(PreflightItem {
            category: "Spelling",
            line: byte_offset_to_line_1based(text, r.start),
            byte_range: r.clone(),
            snippet: word.clone(),
            message: format!("Possible misspelling: \"{word}\""),
            rule_name: "Spelling".to_string(),
            suggestion: sugg,
        });
    }

    report
        .items
        .sort_by_key(|item| (item.byte_range.start, item.byte_range.end));
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consistency_linter_detects_in_doc_and_workspace_drift() {
        let txt = "The gray wolf crossed the gray ridge under a grey sky.";
        let issues = check_consistency_issues(txt, None, &[], None);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].rule_name, RULE_STYLE_CONSISTENCY);
        assert_eq!(&txt[issues[0].byte_range.clone()], "grey");
        assert_eq!(issues[0].suggestions[0].replacement, "gray");

        // Workspace baseline overrides a single opposite spelling in the current draft
        let mut base = WorkspaceStyleBaseline::default();
        let gray_idx = CONSISTENCY_PAIRS
            .iter()
            .position(|&(a, b)| a == "gray" && b == "grey")
            .unwrap();
        base.pair_counts.insert(gray_idx, (12, 0));
        let single_doc = "Grey mist drifted over the valley.";
        let ws_issues = check_consistency_issues(single_doc, Some(&base), &[], None);
        assert_eq!(ws_issues.len(), 1);
        assert_eq!(ws_issues[0].suggestions[0].replacement, "Gray");
        assert!(ws_issues[0].message.contains("workspace majority"));
    }

    #[test]
    fn confusable_word_guard_catches_real_context_errors_and_skips_code() {
        let txt = "I heard form her that we will defiantly make a pubic beta, and it is better then before. Also `heard form` in code.";
        let issues = check_confusable_issues(txt, &[], None);
        let repls: Vec<&str> = issues
            .iter()
            .map(|i| i.suggestions[0].replacement.as_str())
            .collect();
        assert!(repls.contains(&"from"), "repls={repls:?}");
        assert!(repls.contains(&"definitely"), "repls={repls:?}");
        assert!(repls.contains(&"public"), "repls={repls:?}");
        assert!(repls.contains(&"than"), "repls={repls:?}");
        // Must only catch prose `form`, NOT inline code `` `heard form` ``
        assert_eq!(repls.iter().filter(|&&r| r == "from").count(), 1);
    }

    #[test]
    fn echo_radar_flags_proximity_repeats_and_attaches_lexicon_synonyms() {
        let txt = "A crimson lantern swung softly above the harbor while a crimson banner snapped in the wind.";
        let issues = check_echo_issues(txt, GrammarMode::Standard, &[], None, 40, |w| {
            if w == "crimson" {
                vec!["scarlet".to_string(), "vermilion".to_string()]
            } else {
                Vec::new()
            }
        });
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].rule_name, RULE_WORD_ECHO);
        assert_eq!(&txt[issues[0].byte_range.clone()], "crimson");
        assert_eq!(issues[0].suggestions[0].replacement, "scarlet");

        // Quiet in Light mode
        assert!(check_echo_issues(txt, GrammarMode::Light, &[], None, 40, |_| Vec::new()).is_empty());
    }

    #[test]
    fn safe_autocorrect_fixes_typos_double_caps_and_personal_pairs_safely() {
        let empty = HashMap::new();
        let e1 = check_safe_autocorrect("teh ", 4, &empty).unwrap();
        assert_eq!(e1.original, "teh");
        assert_eq!(e1.corrected, "the");

        let e2 = check_safe_autocorrect("THis ", 5, &empty).unwrap();
        assert_eq!(e2.original, "THis");
        assert_eq!(e2.corrected, "This");

        // Never breaks acronyms or pluralized acronyms (`IDs`, `API`) or slash commands
        assert!(check_safe_autocorrect("IDs ", 4, &empty).is_none());
        assert!(check_safe_autocorrect("API ", 4, &empty).is_none());
        assert!(check_safe_autocorrect("/teh ", 5, &empty).is_none());
        assert!(check_safe_autocorrect("`teh` ", 6, &empty).is_none());

        // Personal learned typo pair
        let mut personal = HashMap::new();
        personal.insert("jinari".to_string(), "jinrai".to_string());
        let e3 = check_safe_autocorrect("Jinari ", 7, &personal).unwrap();
        assert_eq!(e3.corrected, "Jinrai");
        assert!(e3.from_personal);
    }

    #[test]
    fn crutch_scanner_and_voice_markdown_work() {
        let (words, sents, crutches) =
            scan_crutch_words_and_cadence("I just really think this is very, very clear. Really!");
        assert!(words >= 9);
        assert_eq!(sents, 2);
        assert_eq!(crutches[0].0, "really");
        assert_eq!(crutches[0].1, 2);

        let md = format_voice_analytics_markdown(&WritingVoiceSnapshot {
            total_words: 420,
            total_sentences: 30,
            prompts_analyzed: 12,
            top_typos: vec![TypoPairStat {
                from_word: "teh".into(),
                to_word: "the".into(),
                count: 4,
            }],
            top_crutches: vec![CrutchWordStat {
                word: "just".into(),
                count: 9,
            }],
            top_dismissed_rules: vec![RuleDismissalStat {
                rule_name: "WordEcho".into(),
                count: 2,
            }],
        });
        assert!(md.contains("14.0 words/sentence"));
        assert!(md.contains("auto-learned"));
        assert!(md.contains("`just` (9)"));
    }

    #[test]
    fn phase_1_1a_style_guide_acronyms_clarity_markdown_and_preflight_work() {
        // 1. Live style-guide.md rules (banned words + Third-Person POV outside dialogue)
        let sg_md = "# Style Guide\n\nPOV: Third-person\nTense: Past\nDialect: US\n\n## Avoid\n- suddenly\n- very unique\n";
        let rules = parse_style_guide_rules(sg_md);
        assert_eq!(rules.pov, Some(StylePov::ThirdPerson));
        assert_eq!(rules.tense, Some(StyleTense::Past));
        assert_eq!(rules.dialect, Some(GrammarDialect::American));
        assert!(rules.banned_words.iter().any(|w| w == "suddenly"));

        let prose = "She paused. \"I will go,\" she said. Suddenly I stepped onto the pier.";
        let sg_issues = check_style_guide_issues(prose, &rules, &[], None, None);
        // Must flag "Suddenly" (banned) and unquoted "I" (POV drift), while NEVER flagging quoted "I"!
        assert!(
            sg_issues
                .iter()
                .any(|i| i.rule_name == RULE_STYLE_GUIDE && prose[i.byte_range.clone()].eq_ignore_ascii_case("suddenly")),
            "expected banned word 'Suddenly' flagged, got {sg_issues:?}"
        );
        let pov_hits: Vec<&GrammarIssue> = sg_issues
            .iter()
            .filter(|i| i.message.contains("POV"))
            .collect();
        assert_eq!(
            pov_hits.len(),
            1,
            "expected exactly 1 POV hit (only unquoted 'I', skipping dialogue), got {pov_hits:?}"
        );
        assert!(pov_hits[0].byte_range.start > prose.find("said.").unwrap());

        // 2. Acronym first-use & redundant re-expansion (universal acronyms like API/JSON/PDF skipped)
        let acr_text = "Our API outputs JSON and uses ZQX telemetry. Later we enabled Zero Quantum Exchange (ZQX) again and repeated Zero Quantum Exchange (ZQX).";
        let acr_issues = check_acronym_issues(acr_text, GrammarMode::Standard, &[], None, None);
        assert!(
            acr_issues
                .iter()
                .any(|i| i.rule_name == RULE_ACRONYM_FIRST_USE && i.message.contains("ZQX")),
            "expected undefined first-use or redundant acronym issue for ZQX, got {acr_issues:?}"
        );
        assert!(
            !acr_issues
                .iter()
                .any(|i| i.message.contains("API") || i.message.contains("JSON")),
            "universal acronyms API/JSON must never be flagged"
        );

        let defined_first = "We built the Zero Quantum Exchange (ZQX) last year. ZQX runs fast.";
        let clean_acr = check_acronym_issues(defined_first, GrammarMode::Standard, &[], None, None);
        assert!(
            clean_acr.is_empty(),
            "properly defined acronym must not be flagged: {clean_acr:?}"
        );

        // 3. Clarity / Plain-English compression
        let bloat = "We need to make a decision and utilize the tool in order to finish.";
        let clarity = check_clarity_issues(bloat, GrammarMode::Standard, &[], None, None);
        assert!(clarity.iter().any(|i| i.rule_name == RULE_CLARITY_BLOAT
            && i.suggestions.first().map(|s| s.replacement.as_str()) == Some("decide")));
        assert!(clarity.iter().any(|i| i.rule_name == RULE_CLARITY_BLOAT
            && i.suggestions.first().map(|s| s.replacement.as_str()) == Some("use")));
        assert!(clarity.iter().any(|i| i.rule_name == RULE_CLARITY_BLOAT
            && i.suggestions.first().map(|s| s.replacement.as_str()) == Some("to")));

        // 4. Structural Markdown checks (broken internal #anchor + unclosed **bold)
        let broken_md = "# Intro\n\n## Budget Overview\n\nSee [details](#budget-overvew) and **unclosed bold line\n";
        let struct_issues = check_markdown_structure_issues(broken_md, Some("plan.md"), &[], None);
        assert!(
            struct_issues.iter().any(|i| i.rule_name == RULE_MARKDOWN_STRUCTURE
                && i.message.contains("#budget-overvew")
                && i.suggestions.first().map(|s| s.replacement.as_str()) == Some("#budget-overview")),
            "expected broken anchor suggestion #budget-overview, got {struct_issues:?}"
        );
        assert!(
            struct_issues.iter().any(|i| i.rule_name == RULE_MARKDOWN_STRUCTURE
                && i.message.contains("Unclosed")),
            "expected unclosed **bold issue, got {struct_issues:?}"
        );

        // 5. Pre-Flight Proofread Checklist aggregation
        let mut combined = Vec::new();
        combined.extend(sg_issues);
        combined.extend(acr_issues);
        combined.extend(clarity);
        let report = build_preflight_report("chapter1.md", prose, &[], &[], &combined);
        assert!(report.counts.style_guide >= 1);
        assert!(report.counts.acronyms >= 1);
        assert!(report.counts.clarity >= 1);
        let strip = report.counts.summary_strip();
        assert!(strip.contains("style-guide") && strip.contains("acronym"), "strip={strip}");
        let md = report.format_markdown();
        assert!(md.contains("Pre-Flight Proofread Checklist"), "md={md}");
    }
}
