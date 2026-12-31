use std::collections::HashSet;
use std::fmt::Write as _;
use std::ops::Range;
use std::sync::Arc;

use harper_core::linting::{LintGroup, LintKind, Suggestion};
use harper_core::parsers::{Markdown, MarkdownOptions};
use harper_core::spell::{FstDictionary, MergedDictionary, MutableDictionary};
use harper_core::{Dialect, DictWordMetadata, Document};

use crate::guide::encode_guide_uri_component;
use crate::spell::TECH_WHITELIST;

/// Active strictness profile for Jinrai's quiet local grammar engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GrammarMode {
    /// Creative / Prompt-friendly: high-signal mechanical catches only (a/an, repeated words,
    /// agreement, homophones, unclosed quotes). Never nags on fragments or stylistic prose.
    Light,
    /// Everyday writing & docs: mechanical + punctuation + capitalization + core usage.
    #[default]
    Standard,
    /// Publishing proofread: adds clarity, wordiness, redundancy, and stylistic polish.
    Strict,
}

impl GrammarMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Standard => "standard",
            Self::Strict => "strict",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Light => "Light",
            Self::Standard => "Standard",
            Self::Strict => "Strict",
        }
    }

    pub fn from_config_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "light" | "creative" | "quiet" => Self::Light,
            "strict" | "proofread" | "publish" => Self::Strict,
            _ => Self::Standard,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Light => Self::Standard,
            Self::Standard => Self::Strict,
            Self::Strict => Self::Light,
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Light => "Mechanical catches only (quiet for creative drafting & prompts)",
            Self::Standard => "Core grammar, agreement, punctuation & capitalization",
            Self::Strict => "Full proofread including clarity, redundancy & style polish",
        }
    }
}

/// English dialect for Harper's grammar rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GrammarDialect {
    #[default]
    American,
    British,
    Canadian,
    Australian,
}

impl GrammarDialect {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::American => "american",
            Self::British => "british",
            Self::Canadian => "canadian",
            Self::Australian => "australian",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::American => "American",
            Self::British => "British",
            Self::Canadian => "Canadian",
            Self::Australian => "Australian",
        }
    }

    pub fn from_config_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "british" | "uk" | "en-gb" => Self::British,
            "canadian" | "ca" | "en-ca" => Self::Canadian,
            "australian" | "au" | "en-au" => Self::Australian,
            _ => Self::American,
        }
    }

    fn to_harper(self) -> Dialect {
        match self {
            Self::American => Dialect::American,
            Self::British => Dialect::British,
            Self::Canadian => Dialect::Canadian,
            Self::Australian => Dialect::Australian,
        }
    }
}

/// Visual severity for editor underlines & diagnostic popovers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrammarSeverity {
    /// High-confidence mechanical error (amber underline).
    Grammar,
    /// Gentle clarity / redundancy / style suggestion (blue/cyan underline).
    Style,
}

/// Concrete 1-click replacement suggestion for a grammar span.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrammarSuggestion {
    /// Human-readable label shown in context menu & Ctrl+Space (e.g. `Replace with "an apple"`).
    pub label: String,
    /// Exact text to substitute into `issue.byte_range` (`""` means remove span).
    pub replacement: String,
}

/// Single grammar or style finding mapped cleanly to UTF-8 byte offsets and 1-based line/col.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrammarIssue {
    pub byte_range: Range<usize>,
    pub line: usize,
    pub col: usize,
    pub rule_name: String,
    pub kind_label: String,
    pub severity: GrammarSeverity,
    pub message: String,
    pub snippet: String,
    pub suggestions: Vec<GrammarSuggestion>,
}

/// Parsed `/grammar` slash command action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GrammarCommand {
    /// Instant 0-token offline report on the active draft (or open doc if prompt is empty).
    CheckDefault,
    /// Instant 0-token offline report on the active Workspace document or named file.
    CheckFile(Option<String>),
    /// Toggle or set grammar mode/state directly (`/grammar on|off|light|standard|strict`).
    SetEnabled(bool),
    SetMode(GrammarMode),
    SetDialect(GrammarDialect),
    /// Silence or restore a specific Harper rule name.
    IgnoreRule(String),
    ResetIgnored,
    /// Toggle opt-in inline safe auto-correct (`/grammar autocorrect on|off`).
    SetAutocorrect(bool),
    /// Clear local SQLite writing analytics (`/grammar reset-analytics`).
    ResetAnalytics,
    /// Hybrid collaborative LLM deep proofread (`/grammar --ai [focus]` or `/proofread [focus]`).
    AiProofread(String),
}

pub fn parse_grammar_args(raw: &str) -> GrammarCommand {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return GrammarCommand::CheckDefault;
    }
    let lower = trimmed.to_ascii_lowercase();
    if let Some(rest) = trimmed
        .strip_prefix("--ai")
        .or_else(|| trimmed.strip_prefix("-a"))
        .or_else(|| trimmed.strip_prefix("ai "))
        .or_else(|| (lower == "ai").then_some(""))
    {
        return GrammarCommand::AiProofread(rest.trim().to_string());
    }
    match lower.as_str() {
        "on" | "enable" => return GrammarCommand::SetEnabled(true),
        "off" | "disable" => return GrammarCommand::SetEnabled(false),
        "light" | "creative" | "quiet" => return GrammarCommand::SetMode(GrammarMode::Light),
        "standard" | "default" => return GrammarCommand::SetMode(GrammarMode::Standard),
        "strict" | "publish" => return GrammarCommand::SetMode(GrammarMode::Strict),
        "doc" | "document" | "file" => return GrammarCommand::CheckFile(None),
        "reset-ignored" | "unignore-all" => return GrammarCommand::ResetIgnored,
        "reset-analytics" | "clear-analytics" => return GrammarCommand::ResetAnalytics,
        "autocorrect" | "autocorrect on" | "autocorrect enable" => {
            return GrammarCommand::SetAutocorrect(true);
        }
        "autocorrect off" | "autocorrect disable" => {
            return GrammarCommand::SetAutocorrect(false);
        }
        _ => {}
    }
    if let Some(rest) = trimmed
        .strip_prefix("dialect ")
        .or_else(|| trimmed.strip_prefix("DIALECT "))
    {
        return GrammarCommand::SetDialect(GrammarDialect::from_config_str(rest));
    }
    if let Some(rest) = trimmed
        .strip_prefix("ignore ")
        .or_else(|| trimmed.strip_prefix("IGNORE "))
    {
        let rule = rest.trim();
        if !rule.is_empty() {
            return GrammarCommand::IgnoreRule(rule.to_string());
        }
    }
    if let Some(rest) = trimmed
        .strip_prefix("doc ")
        .or_else(|| trimmed.strip_prefix("file "))
    {
        let path = rest.trim();
        return GrammarCommand::CheckFile((!path.is_empty()).then(|| path.to_string()));
    }
    // Otherwise treat argument as a workspace file path if it looks like a file, or AI focus?
    // File paths usually contain `.` or `/`; anything else checks file or falls back cleanly.
    GrammarCommand::CheckFile(Some(trimmed.to_string()))
}

/// Offline pure-Rust grammar engine backed by `harper-core`, sharing Jinrai's `TECH_WHITELIST`
/// and personal dictionary, with zero network/server dependencies.
pub struct JinraiGrammarChecker {
    dialect: GrammarDialect,
    dictionary: Arc<MergedDictionary>,
    personal_words: Vec<String>,
}

impl JinraiGrammarChecker {
    pub fn new(dialect: GrammarDialect, personal_words: Vec<String>) -> Self {
        let dictionary = build_merged_dictionary(&personal_words);
        Self {
            dialect,
            dictionary,
            personal_words,
        }
    }

    pub fn set_dialect(&mut self, dialect: GrammarDialect) {
        self.dialect = dialect;
    }

    pub fn dialect(&self) -> GrammarDialect {
        self.dialect
    }

    /// Rebuilds the lightweight overlay dictionary when a user learns a new word.
    pub fn sync_personal_words(&mut self, personal_words: Vec<String>) {
        if self.personal_words != personal_words {
            self.personal_words = personal_words;
            self.dictionary = build_merged_dictionary(&self.personal_words);
        }
    }

    /// Runs Harper against `text` with Jinrai's quiet creative rules:
    /// - Always skips slash commands (`/go ...`), `@file::path` references, inline code & fences.
    /// - When `active_cursor` is provided (live typing), suppresses any issue touching the
    ///   currently edited word/token so the editor never "chirps" mid-thought.
    /// - Always disables Harper's `SpellCheck` lint when `skip_spelling` is true (so Hunspell
    ///   owns red spelling underlines without duplicates).
    pub fn check_text(
        &self,
        text: &str,
        mode: GrammarMode,
        ignored_rules: &[String],
        skip_spelling: bool,
        active_cursor: Option<usize>,
    ) -> Vec<GrammarIssue> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Vec::new();
        }
        // Never nag on single-line slash commands or Vim Ex commands; on multiline commands
        // (e.g. `/create-image 16:9\n<caption...>`), Line 1 is masked by `is_jinrai_syntax_span`
        // & `compute_prose_mask_for_file` while Line 2+ receives full grammar checking!
        if !trimmed.contains('\n') && (trimmed.starts_with('/') || trimmed.starts_with(':')) {
            return Vec::new();
        }
        // In Light mode, skip very short fragments (< 3 words) like quick chat replies or tags.
        if mode == GrammarMode::Light && trimmed.split_whitespace().count() < 3 {
            return Vec::new();
        }

        let parser = Markdown::new(MarkdownOptions::default());
        let document = Document::new(text, &parser, self.dictionary.as_ref());

        let mut group = LintGroup::new_curated(self.dictionary.clone(), self.dialect.to_harper());
        if skip_spelling {
            group.config.set_rule_enabled("SpellCheck", false);
        }
        if mode == GrammarMode::Light {
            // Keep creative prompts & fragments quiet
            group.config.set_rule_enabled("SentenceCapitalization", false);
            group.config.set_rule_enabled("LongSentences", false);
        }
        for rule in ignored_rules {
            let r = rule.trim();
            if !r.is_empty() {
                group.config.set_rule_enabled(r, false);
            }
        }

        let char_to_byte = build_char_to_byte_offsets(text);
        let source_chars: Vec<char> = text.chars().collect();
        let line_starts = build_line_starts(text);
        let ignored_set: HashSet<String> = ignored_rules
            .iter()
            .map(|r| r.trim().to_ascii_lowercase())
            .collect();

        // Compute the active word/token window around the cursor so we stay quiet mid-word.
        let cursor_quiet_span = active_cursor.map(|cur| active_token_byte_window(text, cur));

        let organized = group.organized_lints(&document);
        let mut out = Vec::new();

        for (rule_name, lints) in organized {
            if ignored_set.contains(&rule_name.to_ascii_lowercase()) {
                continue;
            }
            if skip_spelling && rule_name.eq_ignore_ascii_case("SpellCheck") {
                continue;
            }
            for lint in lints {
                if !lint_allowed_in_mode(lint.lint_kind, &rule_name, mode) {
                    continue;
                }
                let start_b = char_to_byte
                    .get(lint.span.start)
                    .copied()
                    .unwrap_or(text.len());
                let end_b = char_to_byte
                    .get(lint.span.end)
                    .copied()
                    .unwrap_or(text.len());
                if start_b >= end_b || end_b > text.len() {
                    continue;
                }
                let byte_range = start_b..end_b;

                // Skip spans inside `@file::node` references, URLs, or slash command lines
                if is_jinrai_syntax_span(text, &byte_range) {
                    continue;
                }

                // Quiet typing guard: never chirp while the cursor is actively typing that word!
                if let Some(ref quiet) = cursor_quiet_span
                    && byte_range.start <= quiet.end
                    && quiet.start <= byte_range.end
                {
                    continue;
                }

                let orig_str = &text[byte_range.clone()];
                let suggestions = lint
                    .suggestions
                    .iter()
                    .take(4)
                    .map(|s| format_harper_suggestion(s, orig_str))
                    .collect::<Vec<_>>();

                let (line, col) = byte_offset_to_line_col(&line_starts, start_b);
                let severity = classify_severity(lint.lint_kind);
                let snippet = extract_context_snippet(&source_chars, lint.span.start, lint.span.end);

                out.push(GrammarIssue {
                    byte_range,
                    line,
                    col,
                    rule_name: rule_name.clone(),
                    kind_label: lint.lint_kind.to_string_key(),
                    severity,
                    message: lint.message.clone(),
                    snippet,
                    suggestions,
                });
            }
        }

        // Deterministic reading order + deduplicate overlapping identical byte spans
        out.sort_by(|a, b| {
            a.byte_range
                .start
                .cmp(&b.byte_range.start)
                .then_with(|| a.byte_range.end.cmp(&b.byte_range.end))
                .then_with(|| a.rule_name.cmp(&b.rule_name))
        });
        out.dedup_by(|a, b| a.byte_range == b.byte_range && a.message == b.message);
        out
    }

    /// Runs `check_text` and, when `spell_hints` contains misspelled `(orig_range, top_guess)`
    /// spans from Hunspell, runs a lightweight shadow-corrected pass so misspelled words never
    /// blind Harper's POS tagger or phrase rules on the surrounding clause (e.g.
    /// `"He didnt went to school."` still highlights `"went"` → `"go"`, and
    /// `"She is very unqiue."` still catches `"very unqiue"` → `"unique"`).
    pub fn check_text_with_spell_hints(
        &self,
        text: &str,
        mode: GrammarMode,
        ignored_rules: &[String],
        skip_spelling: bool,
        active_cursor: Option<usize>,
        spell_hints: &[(Range<usize>, String)],
    ) -> Vec<GrammarIssue> {
        let mut out = self.check_text(text, mode, ignored_rules, skip_spelling, active_cursor);
        if spell_hints.is_empty() || text.trim().is_empty() {
            return out;
        }

        // Build clean, sorted, non-overlapping substitution table -> shadow text.
        let mut hints: Vec<(Range<usize>, &str)> = spell_hints
            .iter()
            .filter(|(r, g)| {
                r.start < r.end
                    && r.end <= text.len()
                    && text.is_char_boundary(r.start)
                    && text.is_char_boundary(r.end)
                    && !g.is_empty()
            })
            .map(|(r, g)| (r.clone(), g.as_str()))
            .collect();
        hints.sort_by_key(|(r, _)| (r.start, r.end));

        let mut segments: Vec<(Range<usize>, Range<usize>, Option<&str>)> = Vec::new();
        let mut shadow = String::with_capacity(text.len() + 32);
        let mut orig_pos = 0usize;
        for (orig_r, guess) in hints {
            if orig_r.start < orig_pos {
                continue;
            }
            if orig_r.start > orig_pos {
                let s_start = shadow.len();
                shadow.push_str(&text[orig_pos..orig_r.start]);
                let s_end = shadow.len();
                segments.push((s_start..s_end, orig_pos..orig_r.start, None));
            }
            let s_start = shadow.len();
            shadow.push_str(guess);
            let s_end = shadow.len();
            segments.push((s_start..s_end, orig_r.clone(), Some(guess)));
            orig_pos = orig_r.end;
        }
        if orig_pos < text.len() {
            let s_start = shadow.len();
            shadow.push_str(&text[orig_pos..]);
            let s_end = shadow.len();
            segments.push((s_start..s_end, orig_pos..text.len(), None));
        }

        if shadow == text || segments.is_empty() {
            return out;
        }

        let shadow_cursor = active_cursor.map(|cur| map_orig_offset_to_shadow(&segments, cur));
        let shadow_issues =
            self.check_text(&shadow, mode, ignored_rules, skip_spelling, shadow_cursor);
        if shadow_issues.is_empty() {
            return out;
        }

        let line_starts = build_line_starts(text);
        let orig_chars: Vec<char> = text.chars().collect();
        let byte_to_char = build_byte_to_char_offsets(text);

        for mut issue in shadow_issues {
            let Some((orig_range, single_sub_guess)) =
                map_shadow_range_to_orig(&segments, &issue.byte_range)
            else {
                continue;
            };
            if orig_range.start >= orig_range.end
                || orig_range.end > text.len()
                || !text.is_char_boundary(orig_range.start)
                || !text.is_char_boundary(orig_range.end)
            {
                continue;
            }
            // If the shadow issue lands strictly inside a single misspelled word, only surface it
            // when Harper proposes a genuinely different grammatical correction than the spelling
            // guess itself (e.g. `She dont` -> shadow `don't` -> grammar suggests `doesn't`).
            if let Some(guess) = single_sub_guess {
                let adds_grammar_value = issue.suggestions.iter().any(|sg| {
                    !sg.replacement.is_empty() && !sg.replacement.eq_ignore_ascii_case(guess)
                });
                if !adds_grammar_value {
                    continue;
                }
            }
            // Skip duplicates already reported on the original pass
            let duplicate = out.iter().any(|existing| {
                existing.rule_name.eq_ignore_ascii_case(&issue.rule_name)
                    && existing.byte_range.start < orig_range.end
                    && orig_range.start < existing.byte_range.end
            });
            if duplicate {
                continue;
            }

            let (line, col) = byte_offset_to_line_col(&line_starts, orig_range.start);
            let c_start = byte_to_char[orig_range.start];
            let c_end = byte_to_char[orig_range.end];
            issue.byte_range = orig_range;
            issue.line = line;
            issue.col = col;
            issue.snippet = extract_context_snippet(&orig_chars, c_start, c_end);
            out.push(issue);
        }

        out.sort_by(|a, b| {
            a.byte_range
                .start
                .cmp(&b.byte_range.start)
                .then_with(|| a.byte_range.end.cmp(&b.byte_range.end))
                .then_with(|| a.rule_name.cmp(&b.rule_name))
        });
        out.dedup_by(|a, b| a.byte_range == b.byte_range && a.message == b.message);
        out
    }

    /// Runs `check_text_with_spell_hints` plus Jinrai's native zero-token editorial passes:
    /// - #2 Real-Time Consistency Linter (in-doc + optional cross-workspace baseline)
    /// - #4 Confusable-Word & Homophone Context Guard
    /// - #7 Inline Echo & Proximity Radar (with optional offline Lexicon synonyms)
    /// Deduplicates cleanly against Harper spans so no word ever gets double-underlined.
    #[allow(clippy::too_many_arguments)]
    pub fn check_text_with_editorial<F>(
        &self,
        text: &str,
        mode: GrammarMode,
        ignored_rules: &[String],
        skip_spelling: bool,
        active_cursor: Option<usize>,
        spell_hints: &[(Range<usize>, String)],
        workspace_baseline: Option<&crate::editorial::WorkspaceStyleBaseline>,
        synonym_provider: F,
    ) -> Vec<GrammarIssue>
    where
        F: FnMut(&str) -> Vec<String>,
    {
        self.check_text_with_editorial_full(
            text,
            mode,
            ignored_rules,
            skip_spelling,
            active_cursor,
            spell_hints,
            workspace_baseline,
            None,
            None,
            &[],
            synonym_provider,
            |_| None,
        )
    }

    /// Full Phase 1.1A zero-latency editorial diagnostic pipeline:
    /// Harper + Confusables + Consistency + Echo Radar + Live `style-guide.md` (#3) +
    /// Acronym First-Use (#5) + Clarity Compression (#10) + Structural Markdown (#20) +
    /// Auto-Harvested Project Typos (#1).
    #[allow(clippy::too_many_arguments)]
    pub fn check_text_with_editorial_full<F, P>(
        &self,
        text: &str,
        mode: GrammarMode,
        ignored_rules: &[String],
        skip_spelling: bool,
        active_cursor: Option<usize>,
        spell_hints: &[(Range<usize>, String)],
        workspace_baseline: Option<&crate::editorial::WorkspaceStyleBaseline>,
        style_guide_rules: Option<&crate::editorial::StyleGuideRules>,
        file_path: Option<&str>,
        spell_ranges: &[Range<usize>],
        synonym_provider: F,
        project_typo_lookup: P,
    ) -> Vec<GrammarIssue>
    where
        F: FnMut(&str) -> Vec<String>,
        P: FnMut(&str) -> Option<crate::spell::ProjectTerm>,
    {
        let mut out = self.check_text_with_spell_hints(
            text,
            mode,
            ignored_rules,
            skip_spelling,
            active_cursor,
            spell_hints,
        );
        let trimmed = text.trim();
        if trimmed.is_empty()
            || (!trimmed.contains('\n') && (trimmed.starts_with('/') || trimmed.starts_with(':')))
        {
            return out;
        }
        // Filter any Harper spans that fall inside masked non-prose regions (code, YAML keys, formulas)
        let prose_mask = crate::editorial::compute_prose_mask_for_file(text, file_path);
        out.retain(|issue| {
            prose_mask
                .get(issue.byte_range.start)
                .copied()
                .unwrap_or(false)
        });

        let mut push_deduped = |extra: Vec<GrammarIssue>| {
            for issue in extra {
                let overlaps = out.iter().any(|existing| {
                    existing.byte_range.start < issue.byte_range.end
                        && issue.byte_range.start < existing.byte_range.end
                });
                if !overlaps {
                    out.push(issue);
                }
            }
        };

        // #1 Project Typos (auto-harvested from characters.md / glossary.md / story-bible/)
        push_deduped(crate::editorial::check_project_typo_issues(
            text,
            spell_ranges,
            ignored_rules,
            active_cursor,
            project_typo_lookup,
        ));
        // #4 Confusable-Word & Homophone Context Guard (high-signal Grammar severity)
        push_deduped(crate::editorial::check_confusable_issues(
            text,
            ignored_rules,
            active_cursor,
        ));
        // #20 Structural Markdown Checks (broken internal `#heading` anchors & unclosed `**`)
        push_deduped(crate::editorial::check_markdown_structure_issues(
            text,
            file_path,
            ignored_rules,
            active_cursor,
        ));
        // #3 Live `style-guide.md` Rule Engine (banned/crutch words + POV drift)
        if let Some(sg) = style_guide_rules {
            push_deduped(crate::editorial::check_style_guide_issues(
                text,
                sg,
                ignored_rules,
                active_cursor,
                file_path,
            ));
        }
        // #2 Real-Time Consistency Linter (in-doc + workspace style drift)
        push_deduped(crate::editorial::check_consistency_issues(
            text,
            workspace_baseline,
            ignored_rules,
            active_cursor,
        ));
        // #5 Acronym & Jargon First-Use Checker (Standard/Strict)
        push_deduped(crate::editorial::check_acronym_issues(
            text,
            mode,
            ignored_rules,
            active_cursor,
            file_path,
        ));
        // #10 Clarity / Plain-English Compression (Standard/Strict)
        push_deduped(crate::editorial::check_clarity_issues(
            text,
            mode,
            ignored_rules,
            active_cursor,
            file_path,
        ));
        // #7 Inline Echo & Proximity Radar (Standard/Strict modes + Lexicon synonyms)
        push_deduped(crate::editorial::check_echo_issues(
            text,
            mode,
            ignored_rules,
            active_cursor,
            40,
            synonym_provider,
        ));

        out.sort_by(|a, b| {
            a.byte_range
                .start
                .cmp(&b.byte_range.start)
                .then_with(|| a.byte_range.end.cmp(&b.byte_range.end))
                .then_with(|| a.rule_name.cmp(&b.rule_name))
        });
        out.dedup_by(|a, b| a.byte_range == b.byte_range && a.message == b.message);
        out
    }
}

fn map_orig_offset_to_shadow(
    segments: &[(Range<usize>, Range<usize>, Option<&str>)],
    orig_offset: usize,
) -> usize {
    for (s_r, o_r, sub) in segments {
        if orig_offset <= o_r.end {
            if sub.is_some() {
                return if orig_offset <= o_r.start {
                    s_r.start
                } else {
                    s_r.end
                };
            }
            return s_r.start + orig_offset.saturating_sub(o_r.start).min(s_r.len());
        }
    }
    segments.last().map_or(0, |(s_r, _, _)| s_r.end)
}

fn map_shadow_range_to_orig<'a>(
    segments: &[(Range<usize>, Range<usize>, Option<&'a str>)],
    shadow_range: &Range<usize>,
) -> Option<(Range<usize>, Option<&'a str>)> {
    let mut orig_start: Option<usize> = None;
    let mut orig_end: Option<usize> = None;
    let mut touched_count = 0usize;
    let mut single_sub: Option<&'a str> = None;

    for (s_r, o_r, sub) in segments {
        if s_r.end <= shadow_range.start || s_r.start >= shadow_range.end {
            continue;
        }
        touched_count += 1;
        let mapped_s = if sub.is_some() {
            single_sub = *sub;
            o_r.start
        } else {
            let delta = shadow_range.start.saturating_sub(s_r.start);
            o_r.start + delta.min(o_r.len())
        };
        let mapped_e = if sub.is_some() {
            o_r.end
        } else {
            let rel_end = shadow_range.end.min(s_r.end).saturating_sub(s_r.start);
            o_r.start + rel_end.min(o_r.len())
        };
        orig_start = Some(orig_start.map_or(mapped_s, |cur| cur.min(mapped_s)));
        orig_end = Some(orig_end.map_or(mapped_e, |cur| cur.max(mapped_e)));
    }

    let (Some(s), Some(e)) = (orig_start, orig_end) else {
        return None;
    };
    let purely_inside_one_sub = if touched_count == 1 { single_sub } else { None };
    Some((s..e, purely_inside_one_sub))
}

fn build_byte_to_char_offsets(text: &str) -> Vec<usize> {
    let mut map = vec![0usize; text.len() + 1];
    let mut char_idx = 0usize;
    for (byte_idx, ch) in text.char_indices() {
        for b in byte_idx..byte_idx + ch.len_utf8() {
            map[b] = char_idx;
        }
        char_idx += 1;
    }
    map[text.len()] = char_idx;
    map
}

fn build_merged_dictionary(personal_words: &[String]) -> Arc<MergedDictionary> {
    let mut merged = MergedDictionary::new();
    merged.add_dictionary(FstDictionary::curated());

    let mut custom = MutableDictionary::new();
    let noun_meta = DictWordMetadata {
        common: true,
        ..Default::default()
    };
    for &w in TECH_WHITELIST {
        custom.append_word_str(w, noun_meta.clone());
    }
    for w in personal_words {
        let trimmed = w.trim();
        if !trimmed.is_empty() {
            custom.append_word_str(trimmed, noun_meta.clone());
        }
    }
    merged.add_dictionary(Arc::new(custom));
    Arc::new(merged)
}

/// Core everyday grammar & homophone rules tagged `LintKind::WordChoice` in Harper 3.2 that
/// users expect Light & Standard grammar checking to catch (not stylistic synonym advice).
const CORE_WORDCHOICE_GRAMMAR_RULES: &[&str] = &[
    "ToTwoToo",
    "LetsConfusion",
    "PronounContraction",
    "PossessiveYour",
    "ModalOf",
    "InflectedVerbAfterTo",
    "ProgressiveNeedsBe",
    "PronounAre",
    "MissingTo",
    "NounVerbConfusion",
    "CompoundNouns",
    "ThereOwn",
    "Theres",
    "Everyday",
    "DespiteOf",
    "ApartFrom",
    "WrongNegative",
    "SomeWithoutArticle",
    "TakeSerious",
    "HopeYoure",
    "RogueRouge",
    "WaistWaste",
];

/// Pedantic or noisy rules muted in `Standard` so everyday writing stays calm and high-signal.
const STANDARD_MUTED_NOISE_RULES: &[&str] = &[
    "LongSentences",
    "AvoidCurses",
    "ExpandMemoryShorthands",
    "ExpandTimeShorthands",
    "ExpandPeople",
    "ExpandFavourite",
    "HelloGreeting",
    "Regionalisms",
    "FillerWords",
    "Hedging",
    "UseEllipsisCharacter",
    "NumericRangeEnDash",
];

/// Overly opinionated rules muted by default even in `Strict` (units like GB/MB/min, mild curses).
const STRICT_DEFAULT_MUTED_RULES: &[&str] = &[
    "AvoidCurses",
    "ExpandMemoryShorthands",
    "ExpandTimeShorthands",
];

fn lint_allowed_in_mode(kind: LintKind, rule_name: &str, mode: GrammarMode) -> bool {
    // Single-word `SpellCheck` is already disabled via `set_rule_enabled("SpellCheck", false)`
    // when Hunspell is active; do NOT blanket-drop `LintKind::Spelling` so Harper's 54+ multi-word
    // phrase/eggcorn rules survive cleanly!
    if rule_name.eq_ignore_ascii_case("SpellCheck") {
        return false;
    }
    match mode {
        GrammarMode::Light => {
            if matches!(
                rule_name,
                "SentenceCapitalization" | "LongSentences" | "Spaces" | "OxfordComma"
            ) || STANDARD_MUTED_NOISE_RULES.contains(&rule_name)
            {
                return false;
            }
            matches!(
                kind,
                LintKind::Agreement
                    | LintKind::BoundaryError
                    | LintKind::Eggcorn
                    | LintKind::Grammar
                    | LintKind::Malapropism
                    | LintKind::Repetition
                    | LintKind::Typo
                    | LintKind::WordOrder
            ) || CORE_WORDCHOICE_GRAMMAR_RULES.contains(&rule_name)
                || matches!(
                    rule_name,
                    "AnA"
                        | "UnclosedQuotes"
                        | "CorrectNumberSuffix"
                        | "ItsContraction"
                        | "ThenThan"
                        | "DoubleModal"
                        | "MissingPreposition"
                )
        }
        GrammarMode::Standard => {
            if STANDARD_MUTED_NOISE_RULES.contains(&rule_name) {
                return false;
            }
            if kind == LintKind::WordChoice {
                return CORE_WORDCHOICE_GRAMMAR_RULES.contains(&rule_name);
            }
            !matches!(
                kind,
                LintKind::Style
                    | LintKind::Enhancement
                    | LintKind::Readability
                    | LintKind::Redundancy
                    | LintKind::Regionalism
            )
        }
        GrammarMode::Strict => !STRICT_DEFAULT_MUTED_RULES.contains(&rule_name),
    }
}

fn classify_severity(kind: LintKind) -> GrammarSeverity {
    match kind {
        LintKind::Enhancement
        | LintKind::Readability
        | LintKind::Redundancy
        | LintKind::Regionalism
        | LintKind::Style
        | LintKind::WordChoice
        | LintKind::Formatting => GrammarSeverity::Style,
        _ => GrammarSeverity::Grammar,
    }
}

fn format_harper_suggestion(s: &Suggestion, orig: &str) -> GrammarSuggestion {
    match s {
        Suggestion::ReplaceWith(chars) => {
            let rep: String = chars.iter().collect();
            GrammarSuggestion {
                label: format!("Replace with “{rep}”"),
                replacement: rep,
            }
        }
        Suggestion::InsertAfter(chars) => {
            let ins: String = chars.iter().collect();
            GrammarSuggestion {
                label: format!("Insert “{ins}”"),
                replacement: format!("{orig}{ins}"),
            }
        }
        Suggestion::Remove => GrammarSuggestion {
            label: format!("Remove “{orig}”"),
            replacement: String::new(),
        },
    }
}

fn build_char_to_byte_offsets(text: &str) -> Vec<usize> {
    let mut map: Vec<usize> = text.char_indices().map(|(b, _)| b).collect();
    map.push(text.len());
    map
}

fn build_line_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0usize];
    for (idx, b) in text.bytes().enumerate() {
        if b == b'\n' {
            starts.push(idx + 1);
        }
    }
    starts
}

fn byte_offset_to_line_col(line_starts: &[usize], offset: usize) -> (usize, usize) {
    let idx = match line_starts.binary_search(&offset) {
        Ok(i) => i,
        Err(i) => i.saturating_sub(1),
    };
    let line_start = line_starts.get(idx).copied().unwrap_or(0);
    (idx + 1, offset.saturating_sub(line_start) + 1)
}

fn active_token_byte_window(text: &str, cursor: usize) -> Range<usize> {
    let cur = cursor.min(text.len());
    let mut start = cur;
    for (idx, ch) in text[..cur].char_indices().rev() {
        if ch.is_whitespace() {
            break;
        }
        start = idx;
    }
    let mut end = cur;
    for (rel, ch) in text[cur..].char_indices() {
        if ch.is_whitespace() {
            break;
        }
        end = cur + rel + ch.len_utf8();
    }
    start..end
}

fn is_jinrai_syntax_span(text: &str, range: &Range<usize>) -> bool {
    let line_start = text[..range.start]
        .rfind('\n')
        .map(|i| i + 1)
        .unwrap_or(0);
    let line_end = text[range.end..]
        .find('\n')
        .map(|i| range.end + i)
        .unwrap_or(text.len());
    let line = text[line_start..line_end].trim_start();
    if line.starts_with('/') || line.starts_with(':') {
        return true;
    }
    // Check the whitespace-delimited token enclosing this span for `@file::addr`, paths, or URLs
    let tok_start = text[line_start..range.start]
        .rfind(char::is_whitespace)
        .map(|i| line_start + i + 1)
        .unwrap_or(line_start);
    let tok_end = text[range.end..line_end]
        .find(char::is_whitespace)
        .map(|i| range.end + i)
        .unwrap_or(line_end);
    let tok = &text[tok_start..tok_end];
    let stripped_punct =
        tok.trim_matches(|c: char| matches!(c, ',' | '.' | ';' | ':' | '!' | '?' | '"' | '\''));
    let is_placeholder = stripped_punct.starts_with('{')
        && stripped_punct.ends_with('}')
        && stripped_punct.len() >= 3
        && stripped_punct[1..stripped_punct.len() - 1]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_');
    tok.starts_with('@')
        || tok.contains("::")
        || tok.contains("://")
        || tok.starts_with('/')
        || tok.starts_with("~/")
        || is_placeholder
}

fn extract_context_snippet(chars: &[char], start: usize, end: usize) -> String {
    let ctx_start = start.saturating_sub(18);
    let ctx_end = (end + 18).min(chars.len());
    let mut s = String::new();
    if ctx_start > 0 {
        s.push('…');
    }
    let before: String = chars[ctx_start..start].iter().collect();
    let mid: String = chars[start..end].iter().collect();
    let after: String = chars[end..ctx_end].iter().collect();
    let _ = write!(s, "{before}**{mid}**{after}");
    if ctx_end < chars.len() {
        s.push('…');
    }
    s.replace('\n', " ")
}

/// Formats an instant 0-token offline Grammar Report card with clickable jump/fix deep links
/// (when `is_prompt_target` is true, each issue offers 1-click `jinrai://grammar-jump/` &
/// `jinrai://grammar-fix/` links right into the live editor).
pub fn format_grammar_report_markdown(
    target_label: &str,
    mode: GrammarMode,
    dialect: GrammarDialect,
    issues: &[GrammarIssue],
    is_prompt_target: bool,
) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "### Grammar Check — `{target_label}` *({} • {} • 0 tk offline)*\n",
        mode.label(),
        dialect.label()
    );

    if issues.is_empty() {
        out.push_str(
            "Clean — no grammar issues detected in this mode. *(For voice-preserving flow & clarity feedback, try `/proofread` or `/grammar --ai`.)*",
        );
        return out;
    }

    let grammar_cnt = issues
        .iter()
        .filter(|i| i.severity == GrammarSeverity::Grammar)
        .count();
    let style_cnt = issues.len() - grammar_cnt;
    let _ = writeln!(
        out,
        "Found **{}** note{} ({} grammar, {} style):\n",
        issues.len(),
        if issues.len() == 1 { "" } else { "s" },
        grammar_cnt,
        style_cnt
    );

    for (idx, issue) in issues.iter().take(25).enumerate() {
        let badge = match issue.severity {
            GrammarSeverity::Grammar => "Grammar",
            GrammarSeverity::Style => "Style",
        };
        let _ = write!(
            out,
            "{}. **L{}:{}** *[{badge} • `{}`]* — {}  \n   {}",
            idx + 1,
            issue.line,
            issue.col,
            issue.rule_name,
            issue.message,
            issue.snippet
        );
        let mut links = Vec::new();
        if is_prompt_target {
            links.push(format!(
                "[↦ Jump](jinrai://grammar-jump/{}/{})",
                issue.byte_range.start, issue.byte_range.end
            ));
            if let Some(first_fix) = issue.suggestions.first() {
                let enc = encode_guide_uri_component(&first_fix.replacement);
                links.push(format!(
                    "[✓ {}](jinrai://grammar-fix/{}/{}/{})",
                    first_fix.label, issue.byte_range.start, issue.byte_range.end, enc
                ));
            }
        } else if let Some(first_fix) = issue.suggestions.first() {
            links.push(format!("*Suggestion:* {}", first_fix.label));
        }
        links.push(format!(
            "[Mute `{}`](jinrai://grammar-ignore/{})",
            issue.rule_name,
            encode_guide_uri_component(&issue.rule_name)
        ));
        if !links.is_empty() {
            let _ = write!(out, "  \n   {}", links.join(" · "));
        }
        out.push('\n');
    }
    if issues.len() > 25 {
        let _ = writeln!(out, "\n*…and {} more issue(s).*", issues.len() - 25);
    }
    out.push_str(
        "\n*Modes:* `/grammar light` · `/grammar standard` · `/grammar strict` · `/grammar off` · `/proofread` *(collaborative AI flow review)*",
    );
    out
}

/// Builds a quiet, voice-preserving collaborative editor system prompt for `/proofread` & `/grammar --ai`.
/// Explicitly instructs the LLM to protect the writer's voice and creativity—never pedantic or robotic.
pub fn build_proofread_system_prompt(
    focus: &str,
    dialect: GrammarDialect,
    mechanical_issues: &[GrammarIssue],
) -> String {
    let mut s = format!(
        "You are a quiet, thoughtful editorial partner helping a writer refine their work in {} English.\n\
         Core principles:\n\
         1. PRESERVE THE WRITER'S VOICE, rhythm, imagery, and creative style. Never flatten poetic fragments, intentional dialogue, or expressive cadence into stiff corporate prose.\n\
         2. Focus on high-leverage clarity, flow, subtle awkwardness, and word choice—do NOT lecture or dump long lists of pedantic textbook rules.\n\
         3. Keep your response calm, concise, and immediately usable:\n\
            - First, give 2–5 brief, concrete observations (only what genuinely improves the piece).\n\
            - Then provide a clean, voice-preserving polished version in a single clear block.\n\
            - End with at most one optional gentle creative suggestion if it would elevate the piece.\n\
         4. BE STRICTLY TRUTHFUL ABOUT EDITS: Never claim you already edited, saved, or modified the user's file directly—you are proposing suggestions for the writer to review. Only describe changes in your observations that you actually made in the revised text below; if the draft is already clean, say so plainly.\n",
        dialect.label()
    );
    if !focus.trim().is_empty() {
        let _ = writeln!(s, "\nWriter's requested focus: {}", focus.trim());
    }
    if !mechanical_issues.is_empty() {
        s.push_str("\nAlready-detected local mechanical catches (fold these cleanly into the polish without lecturing about them):\n");
        for issue in mechanical_issues.iter().take(12) {
            let fix_hint = issue
                .suggestions
                .first()
                .map(|sg| format!(" → {}", sg.label))
                .unwrap_or_default();
            let _ = writeln!(
                s,
                "- L{}: {} ({}){}",
                issue.line, issue.message, issue.rule_name, fix_hint
            );
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn harper_catches_mechanical_grammar_skips_commands_and_respects_quiet_cursor() {
        let checker = JinraiGrammarChecker::new(GrammarDialect::American, vec!["Kaelen".into()]);

        // 1. Mechanical grammar catch: "an test" (AnA) + repeated word "the the" (RepeatedWords)
        let text = "This is an test of the the local grammar engine for Kaelen in Jinrai.";
        let issues = checker.check_text(text, GrammarMode::Light, &[], true, None);
        assert!(
            issues.iter().any(|i| i.rule_name.eq_ignore_ascii_case("AnA")),
            "expected AnA catch, got: {issues:?}"
        );
        assert!(
            issues
                .iter()
                .any(|i| i.rule_name.eq_ignore_ascii_case("RepeatedWords")
                    || i.message.to_lowercase().contains("repeat")),
            "expected repeated word catch, got: {issues:?}"
        );

        // 2. Quiet-while-typing cursor guard: cursor inside "an" suppresses that issue until you move on
        let an_pos = text.find("an test").unwrap() + 1;
        let quiet_issues = checker.check_text(text, GrammarMode::Light, &[], true, Some(an_pos));
        assert!(
            quiet_issues
                .iter()
                .all(|i| !(i.byte_range.start <= an_pos && an_pos <= i.byte_range.end)),
            "expected active word under cursor to remain quiet: {quiet_issues:?}"
        );

        // 3. Slash commands and short fragments stay completely quiet
        assert!(checker
            .check_text("/go chapter1.md::intro", GrammarMode::Standard, &[], true, None)
            .is_empty());
        assert!(checker
            .check_text("an test", GrammarMode::Light, &[], true, None)
            .is_empty());

        // 4. Ignored rule silences that specific rule cleanly
        let ignored = vec!["RepeatedWords".to_string()];
        let filtered = checker.check_text(text, GrammarMode::Light, &ignored, true, None);
        assert!(filtered
            .iter()
            .all(|i| !i.rule_name.eq_ignore_ascii_case("RepeatedWords")));
    }

    #[test]
    fn parses_grammar_commands_and_formats_report_links() {
        assert_eq!(parse_grammar_args(""), GrammarCommand::CheckDefault);
        assert_eq!(
            parse_grammar_args("light"),
            GrammarCommand::SetMode(GrammarMode::Light)
        );
        assert_eq!(parse_grammar_args("off"), GrammarCommand::SetEnabled(false));
        assert_eq!(
            parse_grammar_args("--ai tighten pacing"),
            GrammarCommand::AiProofread("tighten pacing".to_string())
        );
        assert_eq!(
            parse_grammar_args("dialect british"),
            GrammarCommand::SetDialect(GrammarDialect::British)
        );
        assert_eq!(
            parse_grammar_args("ignore LongSentences"),
            GrammarCommand::IgnoreRule("LongSentences".to_string())
        );

        let checker = JinraiGrammarChecker::new(GrammarDialect::American, vec![]);
        let issues = checker.check_text(
            "This is an test for the the report.",
            GrammarMode::Standard,
            &[],
            true,
            None,
        );
        let md = format_grammar_report_markdown(
            "Prompt",
            GrammarMode::Standard,
            GrammarDialect::American,
            &issues,
            true,
        );
        assert!(md.contains("jinrai://grammar-jump/"));
        assert!(md.contains("jinrai://grammar-fix/"));
        assert!(md.contains("jinrai://grammar-ignore/"));
    }

    #[test]
    fn spell_hints_preserve_grammar_checks_when_words_are_misspelled() {
        let checker = JinraiGrammarChecker::new(GrammarDialect::American, vec![]);

        // 1. Misspelling adjacent to a grammar error (`didnt` + `went` -> `go`)
        let text1 = "He didnt went to school.";
        let pos1 = text1.find("didnt").unwrap();
        let issues1 = checker.check_text_with_spell_hints(
            text1,
            GrammarMode::Standard,
            &[],
            true,
            None,
            &[(pos1..pos1 + 5, "didn't".to_string())],
        );
        assert!(
            issues1
                .iter()
                .any(|i| &text1[i.byte_range.clone()] == "went"),
            "expected 'went' grammar issue even when 'didnt' is misspelled: {issues1:?}"
        );

        // 2. Misspelling inside a multi-word grammar phrase (`very unqiue` -> `unique`)
        let text2 = "She is very unqiue.";
        let pos2 = text2.find("unqiue").unwrap();
        let issues2 = checker.check_text_with_spell_hints(
            text2,
            GrammarMode::Strict,
            &[],
            true,
            None,
            &[(pos2..pos2 + 6, "unique".to_string())],
        );
        assert!(
            issues2
                .iter()
                .any(|i| &text2[i.byte_range.clone()] == "very unqiue"),
            "expected 'very unqiue' mapped back to original bytes: {issues2:?}"
        );

        // 3. Misspelled contraction with verb-agreement error (`She dont` -> `doesn't`)
        let text3 = "She dont like apples.";
        let pos3 = text3.find("dont").unwrap();
        let issues3 = checker.check_text_with_spell_hints(
            text3,
            GrammarMode::Standard,
            &[],
            true,
            None,
            &[(pos3..pos3 + 4, "don't".to_string())],
        );
        assert!(
            issues3
                .iter()
                .any(|i| &text3[i.byte_range.clone()] == "dont"
                    && i.suggestions.iter().any(|s| s.replacement == "doesn't")),
            "expected 'dont' -> 'doesn't' agreement catch alongside spelling: {issues3:?}"
        );

        // 4. Separate misspelling + grammar issue in same sentence both survive cleanly
        let text4 = "This is an test of the the speling engine.";
        let pos4 = text4.find("speling").unwrap();
        let issues4 = checker.check_text_with_spell_hints(
            text4,
            GrammarMode::Standard,
            &[],
            true,
            None,
            &[(pos4..pos4 + 7, "spelling".to_string())],
        );
        assert!(issues4.iter().any(|i| &text4[i.byte_range.clone()] == "an"));
        assert!(issues4
            .iter()
            .any(|i| &text4[i.byte_range.clone()] == "the the"));
    }

    #[test]
    fn phase_1_4b_grammar_calibration_and_multiline_command_body() {
        let checker = JinraiGrammarChecker::new(GrammarDialect::American, vec![]);

        // 1. Light & Standard must catch everyday grammar/homophone errors (previously dropped by WordChoice)
        for sample in [
            "He is to fast.",
            "Lets proceed with the plan.",
            "We is ready.",
            "I want go home.",
            "He could of won.",
        ] {
            let light = checker.check_text(sample, GrammarMode::Light, &[], false, None);
            let std = checker.check_text(sample, GrammarMode::Standard, &[], false, None);
            assert!(
                !light.is_empty(),
                "Light mode must flag everyday error in {sample:?}"
            );
            assert!(
                !std.is_empty(),
                "Standard mode must flag everyday error in {sample:?}"
            );
        }

        // 2. Standard must stay calm on benign shorthands, ranges, ellipses, placeholders, and long clean sentences
        let calm = "Wait... check pages 1-5 because the GPU needs 16 GB in 5 min for {SUBJECT}.";
        let std_calm = checker.check_text(calm, GrammarMode::Standard, &[], false, None);
        assert!(
            std_calm.is_empty(),
            "Standard mode must not nag on benign shorthands/ranges/ellipsis/placeholder: {std_calm:?}"
        );

        let long_clean = "When the evening train finally arrived at the quiet mountain station, several passengers stepped onto the wooden platform with lanterns in hand and watched the mist drift gently across the dark valley below while distant church bells echoed through the cool autumn air.";
        let std_long = checker.check_text(long_clean, GrammarMode::Standard, &[], false, None);
        assert!(
            !std_long.iter().any(|i| i.rule_name == "LongSentences"),
            "Standard mode must not nag on LongSentences: {std_long:?}"
        );

        // 3. Strict keeps GB/min muted by default
        let strict_units = checker.check_text(
            "The model uses 16 GB in 5 min.",
            GrammarMode::Strict,
            &[],
            false,
            None,
        );
        assert!(
            !strict_units.iter().any(|i| matches!(
                i.rule_name.as_str(),
                "ExpandMemoryShorthands" | "ExpandTimeShorthands"
            )),
            "Strict mode must keep memory/time shorthands muted: {strict_units:?}"
        );

        // 4. Multiline `/create-image` body on Line 2+ IS checked while Line 1 header is skipped
        let cmd = "/create-image 16:9 2mp\nHe is to fast and this is an test.";
        let cmd_issues = checker.check_text(cmd, GrammarMode::Standard, &[], false, None);
        let nl = cmd.find('\n').unwrap();
        assert!(
            !cmd_issues.is_empty(),
            "Line 2+ prose of multiline slash command must be grammar-checked"
        );
        assert!(
            cmd_issues.iter().all(|i| i.byte_range.start > nl),
            "Line 1 header of multiline slash command must never be flagged: {cmd_issues:?}"
        );
    }
}
