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

use crate::grammar::{GrammarIssue, GrammarMode, GrammarSeverity, GrammarSuggestion};
use crate::workspace::list_workspace_files;

/// Rule names emitted by Jinrai's native editorial craft passes (all individually muteable via
/// `grammar_ignored_rules`).
pub const RULE_STYLE_CONSISTENCY: &str = "StyleConsistency";
pub const RULE_CONFUSABLE_WORD: &str = "ConfusableWord";
pub const RULE_WORD_ECHO: &str = "WordEcho";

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
        if in_fence || trimmed.starts_with('/') || trimmed.starts_with(':') {
            for b in &mut mask[offset..offset + raw_line.len()] {
                *b = false;
            }
            offset += raw_line.len();
            continue;
        }

        // Mask inline code `` `...` ``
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
            i += 1;
        }

        // Mask URLs, `@file::node` refs, and Markdown link destinations `](...)`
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
}
