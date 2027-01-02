use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use crate::grammar::{GrammarIssue, GrammarSeverity, GrammarSuggestion};

/// Stable rule IDs emitted by Jinrai's ComfyUI Image-Prompt Linter (all prefixed with `"Comfy"`
/// so per-session rule muting, Triage Walk Bar, and `/preflight` treat them cleanly).
pub const RULE_COMFY_WEIGHT_SYNTAX: &str = "ComfyWeightSyntax";
pub const RULE_COMFY_BUZZWORD_SPAM: &str = "ComfyBuzzwordSpam";
pub const RULE_COMFY_FILLER_WASTE: &str = "ComfyFillerWaste";
pub const RULE_COMFY_NEGATIVE_LEAKAGE: &str = "ComfyNegativeLeakage";
pub const RULE_COMFY_CONTRADICTION: &str = "ComfyContradiction";
pub const RULE_COMFY_TOKEN_TYPO: &str = "ComfyTokenTypo";
pub const RULE_COMFY_QWEN_UNQUOTED_TEXT: &str = "ComfyQwenUnquotedText";
pub const RULE_COMFY_STRUCTURE_BLEED: &str = "ComfyStructureBleed";
pub const RULE_COMFY_MOSS_WEAK_ADJECTIVE: &str = "ComfyMossWeakAdjective";
pub const RULE_COMFY_MOSS_LENGTH: &str = "ComfyMossLength";
pub const RULE_COMFY_POSE_MISSING_SUBJECT: &str = "ComfyPoseMissingSubject";

/// Active ComfyUI model-family profile used to tailor prompt linting rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ComfyPromptProfile {
    Qwen,
    Moss,
    #[default]
    Generic,
}

impl ComfyPromptProfile {
    /// Detects the active workflow family from its filename / display name (e.g. `qwen-quality`,
    /// `moss-turbo.json`, `flux-dev`). Defaults to `Generic` when unknown.
    pub fn from_workflow_name(name: Option<&str>) -> Self {
        let low = name.unwrap_or("").trim().to_ascii_lowercase();
        if low.contains("qwen") {
            Self::Qwen
        } else if low.contains("moss") {
            Self::Moss
        } else {
            Self::Generic
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Qwen => "Qwen-Image",
            Self::Moss => "MOSS-Image",
            Self::Generic => "ComfyUI",
        }
    }

    pub fn is_natural_language_model(self) -> bool {
        matches!(self, Self::Qwen | Self::Moss)
    }
}

/// Returns true if a `GrammarIssue` was produced by the ComfyUI Image-Prompt Linter.
pub fn is_comfy_lint_rule(rule_name: &str) -> bool {
    rule_name.starts_with("Comfy")
}

/// Extracts `(byte_offset, slice)` segments from a Prompt editor draft that should be linted as
/// ComfyUI image prompts. Returns empty during normal prose/chat when Diffusion is OFF!
pub fn extract_comfy_lint_segments<'a>(
    text: &'a str,
    diffusion_armed: bool,
) -> Vec<(usize, &'a str)> {
    if text.trim().is_empty() {
        return Vec::new();
    }

    // 1. Explicit fenced ```prompt / ```image / ```comfy / ```comfyui blocks (always linted!)
    let fenced = extract_fenced_prompt_body_segments(text);
    if !fenced.is_empty() {
        return fenced;
    }

    // 2. Explicit multiline image-prompt slash commands:
    //    Line 1 = `/create-image`, `/edit-image`, `/pose-image`, `/render-image-prompt`, `/draft-image-prompt`, `/render-image-edit`, `/draft-image-edit`
    //    Line 2+ = prompt body (never lint Line 1 settings!)
    let lead_ws = text.len() - text.trim_start().len();
    let trimmed = &text[lead_ws..];
    for cmd in [
        "/create-image",
        "/edit-image",
        "/pose-image",
        "/render-image-prompt",
        "/draft-image-prompt",
        "/render-image-edit",
        "/draft-image-edit",
    ] {
        if let Some(rest) = strip_ascii_prefix_ci(trimmed, cmd)
            && (rest.is_empty() || rest.starts_with(char::is_whitespace))
        {
            if let Some(nl_end) = find_first_line_break_end(rest) {
                let after_nl_start = lead_ws + cmd.len() + nl_end;
                let body_raw = &text[after_nl_start..];
                let ws_after = body_raw.len() - body_raw.trim_start().len();
                let slice = &body_raw[ws_after..];
                if !slice.trim().is_empty() {
                    return vec![(after_nl_start + ws_after, slice)];
                }
            }
            return Vec::new();
        }
    }

    // 3. Diffusion-armed plain draft (never lint other slash commands or Vim Ex `:` commands)
    if diffusion_armed && !trimmed.starts_with('/') && !trimmed.starts_with(':') {
        return vec![(0, text)];
    }

    Vec::new()
}

fn find_first_line_break_end(s: &str) -> Option<usize> {
    for (idx, ch) in s.char_indices() {
        match ch {
            '\n' => return Some(idx + 1),
            '\r' => {
                return Some(if s.as_bytes().get(idx + 1) == Some(&b'\n') {
                    idx + 2
                } else {
                    idx + 1
                });
            }
            '\u{2028}' | '\u{2029}' => return Some(idx + ch.len_utf8()),
            _ => {}
        }
    }
    None
}

fn strip_ascii_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let bytes = s.as_bytes();
    let pbytes = prefix.as_bytes();
    if bytes.len() < pbytes.len() {
        return None;
    }
    if bytes[..pbytes.len()].eq_ignore_ascii_case(pbytes) {
        Some(&s[pbytes.len()..])
    } else {
        None
    }
}

fn extract_fenced_prompt_body_segments(text: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    let bytes = text.as_bytes();
    let mut in_prompt_fence = false;
    let mut body_start = 0usize;
    let mut skipped_directives = false;

    while pos < bytes.len() {
        let line_start = pos;
        let line_end = text[pos..]
            .find('\n')
            .map(|rel| pos + rel)
            .unwrap_or(bytes.len());
        let line = text[line_start..line_end].trim_end_matches('\r');
        let next_pos = if line_end < bytes.len() {
            line_end + 1
        } else {
            bytes.len()
        };

        let trimmed = line.trim();
        if !in_prompt_fence {
            if let Some(rest) = trimmed.strip_prefix("```") {
                let lang = rest
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if matches!(lang.as_str(), "prompt" | "image" | "comfy" | "comfyui") {
                    in_prompt_fence = true;
                    body_start = next_pos;
                    skipped_directives = false;
                }
            }
        } else if trimmed.starts_with("```") {
            if body_start < line_start {
                let body = &text[body_start..line_start];
                if !body.trim().is_empty() {
                    out.push((body_start, body));
                }
            }
            in_prompt_fence = false;
        } else if !skipped_directives {
            // Skip structured prompt directive header lines (`ar: 16:9`, `seed: 42`, `neg: ...`,
            // `workflow: ...`, `steps: ...`, `cfg: ...`, `mp: ...`, `batch: ...`)
            if is_prompt_directive_line(trimmed) || trimmed.is_empty() {
                body_start = next_pos;
            } else {
                skipped_directives = true;
            }
        }

        pos = next_pos;
    }

    // Handle still-open fenced ```prompt block while the user is actively typing!
    if in_prompt_fence && body_start < text.len() {
        let body = &text[body_start..];
        if !body.trim().is_empty() {
            out.push((body_start, body));
        }
    }

    out
}

fn is_prompt_directive_line(trimmed: &str) -> bool {
    let Some((key, _val)) = trimmed.split_once(':') else {
        return false;
    };
    matches!(
        key.trim().to_ascii_lowercase().as_str(),
        "ar" | "aspect"
            | "aspect_ratio"
            | "mp"
            | "megapixels"
            | "seed"
            | "steps"
            | "cfg"
            | "sampler"
            | "scheduler"
            | "workflow"
            | "batch"
            | "neg"
            | "negative"
            | "negative_prompt"
    )
}

/// Lints a Prompt editor draft whenever ComfyUI image-prompt context is active (`diffusion_armed`,
/// `/create-image`/`/draw-image`/`/draft-prompt`, or fenced ```` ```prompt ```` blocks). Returns `Vec<GrammarIssue>`
/// mapped to exact UTF-8 byte offsets in `text`.
pub fn lint_comfy_prompt_draft(
    text: &str,
    diffusion_armed: bool,
    profile: ComfyPromptProfile,
    has_negative_node: bool,
    ignored_rules: &[String],
) -> Vec<GrammarIssue> {
    let segments = extract_comfy_lint_segments(text, diffusion_armed);
    if segments.is_empty() {
        return Vec::new();
    }
    let mut issues = Vec::new();
    for (base_offset, seg) in segments {
        lint_segment_into(
            text,
            base_offset,
            seg,
            profile,
            has_negative_node,
            ignored_rules,
            &mut issues,
        );
    }
    issues.sort_by_key(|i| (i.byte_range.start, i.byte_range.end));
    dedup_overlapping_issues(issues)
}

/// Lints an LLM-generated ```` ```prompt ```` card body directly (skipping any leading structured
/// directive header lines). Designed for `< 0.2 ms` use inside Results card action bars.
pub fn lint_comfy_prompt_card(
    raw_card_body: &str,
    profile: ComfyPromptProfile,
    has_negative_node: bool,
    ignored_rules: &[String],
) -> Vec<GrammarIssue> {
    // Strip leading structured directive lines while preserving exact byte offset
    let mut start = 0usize;
    let bytes = raw_card_body.as_bytes();
    while start < bytes.len() {
        let line_end = raw_card_body[start..]
            .find('\n')
            .map(|r| start + r)
            .unwrap_or(bytes.len());
        let trimmed = raw_card_body[start..line_end].trim();
        let next = if line_end < bytes.len() {
            line_end + 1
        } else {
            bytes.len()
        };
        if trimmed.is_empty() || is_prompt_directive_line(trimmed) {
            start = next;
        } else {
            break;
        }
    }
    let body = &raw_card_body[start..];
    if body.trim().is_empty() {
        return Vec::new();
    }
    let mut issues = Vec::new();
    lint_segment_into(
        raw_card_body,
        start,
        body,
        profile,
        has_negative_node,
        ignored_rules,
        &mut issues,
    );
    issues.sort_by_key(|i| (i.byte_range.start, i.byte_range.end));
    dedup_overlapping_issues(issues)
}

fn dedup_overlapping_issues(issues: Vec<GrammarIssue>) -> Vec<GrammarIssue> {
    let mut out: Vec<GrammarIssue> = Vec::with_capacity(issues.len());
    for issue in issues {
        if out.iter().any(|prev| {
            prev.byte_range.start == issue.byte_range.start
                && prev.byte_range.end == issue.byte_range.end
                && prev.rule_name == issue.rule_name
        }) {
            continue;
        }
        out.push(issue);
    }
    out
}

/// Computes straight double-quoted `"..."` and Pose/Edit placeholder (`{SUBJECT}`, `{image1}`,
/// `<image1>`) byte ranges inside `seg` so typography strings and workflow placeholders are
/// never falsely linted as typos or syntax artifacts!
fn quoted_ranges(seg: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut open: Option<usize> = None;
    for (idx, ch) in seg.char_indices() {
        if ch == '"' {
            if let Some(start) = open.take() {
                out.push(start..(idx + 1));
            } else {
                open = Some(idx);
            }
        }
    }
    let bytes = seg.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'{' || bytes[i] == b'<' {
            let close = if bytes[i] == b'{' { b'}' } else { b'>' };
            if let Some(rel_end) = bytes[i + 1..].iter().position(|&b| b == close) {
                let end = i + 1 + rel_end + 1;
                let inner = &seg[i + 1..end - 1];
                if !inner.is_empty()
                    && inner.len() <= 24
                    && inner
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    out.push(i..end);
                    i = end;
                    continue;
                }
            }
        }
        i += 1;
    }
    out
}

/// Emits a gentle Info hint when Pose mode is armed (or `/pose-image` is typed) and the prompt
/// body omits `{SUBJECT}`, offering a 1-click quick-fix to insert `{SUBJECT}, ` at the start.
pub fn lint_comfy_pose_subject(
    text: &str,
    pose_armed: bool,
    ignored_rules: &[String],
) -> Option<GrammarIssue> {
    if ignored_rules
        .iter()
        .any(|r| r == RULE_COMFY_POSE_MISSING_SUBJECT)
    {
        return None;
    }
    let lead_ws = text.len() - text.trim_start().len();
    let trimmed = &text[lead_ws..];
    let is_pose_cmd = strip_ascii_prefix_ci(trimmed, "/pose-image")
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace));
    if !pose_armed && !is_pose_cmd {
        return None;
    }
    let segments = extract_comfy_lint_segments(text, pose_armed);
    let (base_offset, seg) = segments.first().copied()?;
    let seg_trimmed = seg.trim();
    if seg_trimmed.is_empty() || crate::comfy::prompt_has_pose_subject(seg_trimmed) {
        return None;
    }
    let first_word_len = seg_trimmed
        .find(|c: char| c.is_whitespace() || matches!(c, ',' | '.' | ';'))
        .unwrap_or(seg_trimmed.len())
        .max(1);
    let ws_in_seg = seg.len() - seg.trim_start().len();
    let start = base_offset + ws_in_seg;
    let end = (start + first_word_len).min(text.len());
    let first_tok = &text[start..end];
    let (line, col) = line_col_at(text, start);
    Some(GrammarIssue {
        byte_range: start..end,
        line,
        col,
        rule_name: RULE_COMFY_POSE_MISSING_SUBJECT.to_string(),
        kind_label: "ComfyUI Pose".to_string(),
        severity: GrammarSeverity::Style,
        message: "Pose prompt has no `SUBJECT` — write `SUBJECT` in ALL CAPS where the reference belongs, or Jinr.ai will auto-prepend it on send.".to_string(),
        snippet: first_tok.to_string(),
        suggestions: vec![GrammarSuggestion {
            label: format!("Insert `SUBJECT, {first_tok}`"),
            replacement: format!("SUBJECT, {first_tok}"),
        }],
    })
}

fn overlaps_quoted(range: &Range<usize>, quotes: &[Range<usize>]) -> bool {
    quotes
        .iter()
        .any(|q| range.start < q.end && range.end > q.start)
}

fn line_col_at(full_text: &str, byte_offset: usize) -> (usize, usize) {
    let clamped = byte_offset.min(full_text.len());
    let prefix = &full_text[..clamped];
    let line = prefix.bytes().filter(|&b| b == b'\n').count() + 1;
    let line_start = prefix.rfind('\n').map(|i| i + 1).unwrap_or(0);
    let col = prefix[line_start..].chars().count() + 1;
    (line, col)
}

/// Expands a removal span to cleanly swallow an adjacent `, ` (or leading `, `) so removing a
/// buzzword or filler token doesn't leave dangling commas like `", , "` behind.
fn expand_clean_removal_range(seg: &str, span: Range<usize>) -> Range<usize> {
    let after = &seg[span.end..];
    if after.starts_with(", ") {
        return span.start..(span.end + 2);
    }
    if after.starts_with(',') {
        return span.start..(span.end + 1);
    }
    let before = &seg[..span.start];
    if before.ends_with(", ") {
        return (span.start - 2)..span.end;
    }
    if after.starts_with(' ') && (span.start == 0 || before.ends_with(' ') || before.ends_with('\n'))
    {
        return span.start..(span.end + 1);
    }
    span
}

fn match_case_like(template: &str, replacement: &str) -> String {
    let mut chars = template.chars();
    let Some(first) = chars.next() else {
        return replacement.to_string();
    };
    if template.len() > 1 && template.chars().all(|c| !c.is_alphabetic() || c.is_uppercase()) {
        return replacement.to_ascii_uppercase();
    }
    if first.is_uppercase() {
        let mut out = String::with_capacity(replacement.len());
        let mut rchars = replacement.chars();
        if let Some(rf) = rchars.next() {
            for up in rf.to_uppercase() {
                out.push(up);
            }
            out.push_str(rchars.as_str());
        }
        return out;
    }
    replacement.to_string()
}

// ─── Compiled Rule Regexes ────────────────────────────────────────────────────

// 1. Weight syntax: `(word:1.3)`, `((emphasis))`, `[word:0.8]`
static RE_WEIGHT_COLON: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\(([^()\n]{1,64}):\s*\d+(?:\.\d+)?\)").unwrap());
static RE_DOUBLE_PAREN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\(\(([^()\n]{1,64})\)\)").unwrap());

// 2. Legacy SDXL/CLIP buzzword spam (skipped inside `"..."` quotes)
static RE_BUZZWORD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:8k|4k|uhd|hdr10|masterpiece|best quality|highres|absurdres|ultra[- ]detailed|hyper[- ]?realistic|photorealistic|trending on artstation|artstation|unreal engine(?:\s*5)?|octane render|highly detailed|intricate details|award[- ]winning)\b",
    )
    .unwrap()
});

// 3. Chat / meta-directive filler preambles
static RE_FILLER_PREAMBLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^(?:\s*)(?:please\s+)?(?:(?:can|could)\s+you\s+)?(?:generate|create|make|draw|render|produce|show\s+me)\s+(?:me\s+)?(?:an?\s+)?(?:nice\s+|cool\s+|detailed\s+)?(?:image|picture|photo|photograph|illustration|artwork|drawing)\s+(?:of|showing|depicting)\s+",
    )
    .unwrap()
});
static RE_MAKE_SURE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bmake sure (?:to include|there is|there are|it has|the)\s+").unwrap()
});

// 4. Negative-prompt leakage in positive prompts
static RE_NEG_LEAKAGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:(?:no|without|not)\s+(?:blur|blurry|watermarks?|text|words|letters|people|persons|crowds?|clouds?|artifacts?|distortion|deformed|extra\s+fingers|bad\s+hands|cropped|low\s+quality|noise|grain|borders?|frames?)|(?:don't|do\s+not)\s+(?:include|add|show)\s+[a-z][a-z\s]{1,24}|avoid\s+(?:blur|blurry|watermarks?|artifacts?|distortion|extra\s+fingers|bad\s+hands|text))\b",
    )
    .unwrap()
});

// 5. Qwen unquoted visible signage/typography
static RE_QWEN_UNQUOTED_SIGN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)\b(?:sign|signboard|poster|banner|neon|headline|title|subtitle|label|plaque|billboard)\s+(?:that\s+)?(?:reads|says|reading|saying)\s+([A-Z0-9][A-Za-z0-9&'\- ]{1,32}?)(?:[.,;\n]|\s+(?:in|on|at|with|above|below|under|beside|against)\b|$)"#,
    )
    .unwrap()
});

// 6. Structural label / bullet bleed inside prompt prose (`Subject:`, `- ...`)
static RE_STRUCT_LABEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?im)^[ \t]*(?:[-*•]\s+|(?:subject|style|lighting|camera|composition|background|setting|mood|colors?|palette)\s*:\s*)").unwrap()
});

// 7. MOSS weak non-physical hype adjectives
static RE_MOSS_WEAK_ADJ: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:stunning|amazing|gorgeous|breathtaking|cinematic|epic)\b").unwrap()
});

// 8. Visual / camera / material domain typos
const COMFY_TOKEN_TYPOS: &[(&str, &str)] = &[
    ("boke", "bokeh"),
    ("bokah", "bokeh"),
    ("bohek", "bokeh"),
    ("chiaroscurro", "chiaroscuro"),
    ("chiarscuro", "chiaroscuro"),
    ("goache", "gouache"),
    ("guache", "gouache"),
    ("gouach", "gouache"),
    ("vignete", "vignette"),
    ("vinette", "vignette"),
    ("vingette", "vignette"),
    ("anamorphc", "anamorphic"),
    ("anamophic", "anamorphic"),
    ("silhoutte", "silhouette"),
    ("sihouette", "silhouette"),
    ("silouette", "silhouette"),
    ("teracota", "terracotta"),
    ("terracota", "terracotta"),
    ("iridesent", "iridescent"),
    ("irridescent", "iridescent"),
    ("volumteric", "volumetric"),
    ("volumentric", "volumetric"),
    ("isometic", "isometric"),
    ("risograf", "risograph"),
    ("cyanotyp", "cyanotype"),
    ("daguerotype", "daguerreotype"),
    ("daguerrotype", "daguerreotype"),
    ("monocrome", "monochrome"),
    ("aquarele", "aquarelle"),
    ("celshaded", "cel-shaded"),
    ("subsurfce", "subsurface"),
    ("flourescent", "fluorescent"),
    ("incandesent", "incandescent"),
    ("cinemascop", "cinemascope"),
    ("letterpres", "letterpress"),
];

static RE_WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b[A-Za-z]{4,20}\b").unwrap());
static RE_NON_WS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\S+").unwrap());

// 9. Contradictory visual directive pairs: `(group_a_regex, group_b_regex, explanation)`
static CONTRADICTION_PAIRS: LazyLock<Vec<(Regex, Regex, &'static str)>> = LazyLock::new(|| {
    vec![
        (
            Regex::new(r"(?i)\b(?:pitch[- ]black night|midnight darkness|dark night|starry midnight)\b")
                .unwrap(),
            Regex::new(r"(?i)\b(?:bright midday sunlight|midday sunlight|bright daylight|noon sunlight|sunny midday)\b")
                .unwrap(),
            "Nighttime lighting conflicts with bright midday sunlight",
        ),
        (
            Regex::new(r"(?i)\b(?:overcast soft light|diffused overcast|soft overcast light|even overcast)\b")
                .unwrap(),
            Regex::new(r"(?i)\b(?:harsh direct shadows|harsh noon shadows|stark hard shadows|harsh direct sunlight)\b")
                .unwrap(),
            "Soft overcast lighting conflicts with harsh direct shadows",
        ),
        (
            Regex::new(r"(?i)\b(?:flat 2d|flat gouache|flat illustration|watercolor painting|pencil sketch|oil painting)\b")
                .unwrap(),
            Regex::new(r"(?i)\b(?:35mm photograph|candid photograph|dslr photo|studio photograph|raw photograph)\b")
                .unwrap(),
            "2D illustration/painting medium conflicts with photographic camera medium",
        ),
        (
            Regex::new(r"(?i)\b(?:macro close[- ]up|extreme close[- ]up)\b").unwrap(),
            Regex::new(r"(?i)\b(?:wide aerial shot|aerial drone view|panoramic vista|wide establishing shot)\b")
                .unwrap(),
            "Macro close-up framing conflicts with wide/aerial framing",
        ),
        (
            Regex::new(r"(?i)\b(?:black and white|monochrome|grayscale)\b").unwrap(),
            Regex::new(r"(?i)\b(?:vibrant rainbow|neon rainbow|multicolored neon|vivid multicolor)\b")
                .unwrap(),
            "Monochrome palette conflicts with vibrant multicolor/rainbow directive",
        ),
    ]
});

fn positive_replacement_for_negative(matched: &str) -> Option<(&'static str, &'static str)> {
    let low = matched.to_ascii_lowercase();
    if low.contains("blur") {
        Some(("crisp focus", "Replace with positive state \"crisp focus\""))
    } else if low.contains("people") || low.contains("person") || low.contains("crowd") {
        Some(("empty", "Replace with positive state \"empty\""))
    } else if low.contains("cloud") {
        Some(("clear sky", "Replace with positive state \"clear sky\""))
    } else if low.contains("text") || low.contains("word") || low.contains("letter") {
        Some((
            "unmarked surface",
            "Replace with positive state \"unmarked surface\"",
        ))
    } else {
        None
    }
}

fn is_rule_ignored(ignored_rules: &[String], rule_name: &str) -> bool {
    ignored_rules
        .iter()
        .any(|r| r.eq_ignore_ascii_case(rule_name))
}

fn lint_segment_into(
    full_text: &str,
    base_offset: usize,
    seg: &str,
    profile: ComfyPromptProfile,
    has_negative_node: bool,
    ignored_rules: &[String],
    out: &mut Vec<GrammarIssue>,
) {
    let quotes = quoted_ranges(seg);
    let model_lbl = profile.label();

    let push_issue = |out: &mut Vec<GrammarIssue>,
                      local_range: Range<usize>,
                      rule_name: &str,
                      kind_label: &str,
                      severity: GrammarSeverity,
                      message: String,
                      suggestions: Vec<GrammarSuggestion>| {
        if is_rule_ignored(ignored_rules, rule_name) {
            return;
        }
        let abs_start = base_offset + local_range.start;
        let abs_end = base_offset + local_range.end;
        if abs_start >= abs_end || abs_end > full_text.len() {
            return;
        }
        let (line, col) = line_col_at(full_text, abs_start);
        let snippet = full_text[abs_start..abs_end].to_string();
        out.push(GrammarIssue {
            byte_range: abs_start..abs_end,
            line,
            col,
            rule_name: rule_name.to_string(),
            kind_label: kind_label.to_string(),
            severity,
            message,
            snippet,
            suggestions,
        });
    };

    // 1. Legacy weight syntax `(word:1.3)` / `((emphasis))` (Qwen & MOSS)
    if profile.is_natural_language_model() && !is_rule_ignored(ignored_rules, RULE_COMFY_WEIGHT_SYNTAX) {
        for cap in RE_WEIGHT_COLON.captures_iter(seg) {
            let m = cap.get(0).unwrap();
            let r = m.start()..m.end();
            if overlaps_quoted(&r, &quotes) {
                continue;
            }
            let inner = cap.get(1).map(|g| g.as_str().trim()).unwrap_or("");
            let mut suggs = Vec::new();
            if !inner.is_empty() {
                suggs.push(GrammarSuggestion {
                    label: format!("Unwrap weight → \"{inner}\""),
                    replacement: inner.to_string(),
                });
            }
            push_issue(
                out,
                r,
                RULE_COMFY_WEIGHT_SYNTAX,
                "Comfy · Weight Syntax",
                GrammarSeverity::Grammar,
                format!(
                    "{model_lbl} ignores SD weight syntax like `{}` — move key details earlier or add concrete physical cues instead.",
                    m.as_str()
                ),
                suggs,
            );
        }
        for cap in RE_DOUBLE_PAREN.captures_iter(seg) {
            let m = cap.get(0).unwrap();
            let r = m.start()..m.end();
            if overlaps_quoted(&r, &quotes) {
                continue;
            }
            let inner = cap.get(1).map(|g| g.as_str().trim()).unwrap_or("");
            let mut suggs = Vec::new();
            if !inner.is_empty() {
                suggs.push(GrammarSuggestion {
                    label: format!("Unwrap emphasis → \"{inner}\""),
                    replacement: inner.to_string(),
                });
            }
            push_issue(
                out,
                r,
                RULE_COMFY_WEIGHT_SYNTAX,
                "Comfy · Weight Syntax",
                GrammarSeverity::Grammar,
                format!(
                    "{model_lbl} uses natural language rather than `((...))` weight brackets."
                ),
                suggs,
            );
        }
    }

    // 2. Legacy SDXL/CLIP buzzword spam (Qwen & MOSS)
    if profile.is_natural_language_model() && !is_rule_ignored(ignored_rules, RULE_COMFY_BUZZWORD_SPAM) {
        for m in RE_BUZZWORD.find_iter(seg) {
            let raw_r = m.start()..m.end();
            if overlaps_quoted(&raw_r, &quotes) {
                continue;
            }
            let remove_r = expand_clean_removal_range(seg, raw_r);
            push_issue(
                out,
                remove_r,
                RULE_COMFY_BUZZWORD_SPAM,
                "Comfy · Buzzword Spam",
                GrammarSeverity::Grammar,
                format!(
                    "`{}` is legacy tag-soup filler — {model_lbl} responds better to concrete medium, lens, and physical surface cues.",
                    m.as_str()
                ),
                vec![GrammarSuggestion {
                    label: format!("Remove \"{}\"", m.as_str()),
                    replacement: String::new(),
                }],
            );
        }
    }

    // 3. Meta-directive / chat filler waste (all workflows)
    if !is_rule_ignored(ignored_rules, RULE_COMFY_FILLER_WASTE) {
        if let Some(m) = RE_FILLER_PREAMBLE.find(seg) {
            let r = m.start()..m.end();
            push_issue(
                out,
                r,
                RULE_COMFY_FILLER_WASTE,
                "Comfy · Filler Waste",
                GrammarSeverity::Grammar,
                "Meta-directive preamble wastes encoder tokens — lead directly with the medium, framing, and subject.".to_string(),
                vec![GrammarSuggestion {
                    label: "Strip filler preamble".to_string(),
                    replacement: String::new(),
                }],
            );
        }
        for m in RE_MAKE_SURE.find_iter(seg) {
            let r = m.start()..m.end();
            if overlaps_quoted(&r, &quotes) {
                continue;
            }
            push_issue(
                out,
                r,
                RULE_COMFY_FILLER_WASTE,
                "Comfy · Filler Waste",
                GrammarSeverity::Grammar,
                "Avoid conversational directives like \"make sure...\" — state what is visibly present directly.".to_string(),
                vec![GrammarSuggestion {
                    label: "Strip \"make sure\" directive".to_string(),
                    replacement: String::new(),
                }],
            );
        }
    }

    // 4. Negative-prompt leakage in positive prompts (all workflows)
    if !is_rule_ignored(ignored_rules, RULE_COMFY_NEGATIVE_LEAKAGE) {
        for m in RE_NEG_LEAKAGE.find_iter(seg) {
            let raw_r = m.start()..m.end();
            if overlaps_quoted(&raw_r, &quotes) {
                continue;
            }
            let matched = m.as_str();
            let mut suggs = Vec::new();
            let span_to_use = if let Some((pos_rep, pos_lbl)) =
                positive_replacement_for_negative(matched)
            {
                suggs.push(GrammarSuggestion {
                    label: pos_lbl.to_string(),
                    replacement: match_case_like(matched, pos_rep),
                });
                suggs.push(GrammarSuggestion {
                    label: format!("Remove \"{matched}\""),
                    replacement: String::new(),
                });
                raw_r
            } else {
                suggs.push(GrammarSuggestion {
                    label: format!("Remove \"{matched}\""),
                    replacement: String::new(),
                });
                expand_clean_removal_range(seg, raw_r)
            };
            let hint = if has_negative_node && !profile.is_natural_language_model() {
                format!(
                    "`{matched}` is a negative directive inside a positive prompt — describe the positive visible state or move exclusions to Negative Prompt (Alt+Shift+N)."
                )
            } else {
                format!(
                    "`{matched}` often causes {model_lbl} to render the unwanted subject — describe the positive visible state instead."
                )
            };
            push_issue(
                out,
                span_to_use,
                RULE_COMFY_NEGATIVE_LEAKAGE,
                "Comfy · Negative Leakage",
                GrammarSeverity::Grammar,
                hint,
                suggs,
            );
        }
    }

    // 5. Contradictory visual directives (all workflows)
    if !is_rule_ignored(ignored_rules, RULE_COMFY_CONTRADICTION) {
        for (re_a, re_b, explanation) in CONTRADICTION_PAIRS.iter() {
            let m_a = re_a
                .find_iter(seg)
                .find(|m| !overlaps_quoted(&(m.start()..m.end()), &quotes));
            let m_b = re_b
                .find_iter(seg)
                .find(|m| !overlaps_quoted(&(m.start()..m.end()), &quotes));
            if let (Some(a), Some(b)) = (m_a, m_b) {
                let (earlier, later) = if a.start() <= b.start() {
                    (a, b)
                } else {
                    (b, a)
                };
                let later_r = expand_clean_removal_range(seg, later.start()..later.end());
                push_issue(
                    out,
                    later_r,
                    RULE_COMFY_CONTRADICTION,
                    "Comfy · Contradiction",
                    GrammarSeverity::Grammar,
                    format!(
                        "{explanation} — \"{}\" conflicts with earlier \"{}\".",
                        later.as_str(),
                        earlier.as_str()
                    ),
                    vec![GrammarSuggestion {
                        label: format!("Remove conflicting \"{}\"", later.as_str()),
                        replacement: String::new(),
                    }],
                );
            }
        }
    }

    // 6. Visual / camera / material domain typos (all workflows)
    if !is_rule_ignored(ignored_rules, RULE_COMFY_TOKEN_TYPO) {
        for m in RE_WORD.find_iter(seg) {
            let r = m.start()..m.end();
            if overlaps_quoted(&r, &quotes) {
                continue;
            }
            let low = m.as_str().to_ascii_lowercase();
            if let Some(&(_, fix)) = COMFY_TOKEN_TYPOS.iter().find(|&&(bad, _)| bad == low) {
                let cased = match_case_like(m.as_str(), fix);
                push_issue(
                    out,
                    r,
                    RULE_COMFY_TOKEN_TYPO,
                    "Comfy · Token Typo",
                    GrammarSeverity::Grammar,
                    format!(
                        "Image-prompt token typo `{}` — did you mean `{cased}`?",
                        m.as_str()
                    ),
                    vec![GrammarSuggestion {
                        label: format!("Replace with \"{cased}\""),
                        replacement: cased,
                    }],
                );
            }
        }
    }

    // 7. Qwen-Image specific: unquoted visible text on signs/posters
    if profile == ComfyPromptProfile::Qwen && !is_rule_ignored(ignored_rules, RULE_COMFY_QWEN_UNQUOTED_TEXT)
    {
        for cap in RE_QWEN_UNQUOTED_SIGN.captures_iter(seg) {
            let Some(phrase) = cap.get(1) else {
                continue;
            };
            let trimmed_phrase = phrase.as_str().trim();
            if trimmed_phrase.is_empty()
                || trimmed_phrase.starts_with('"')
                || trimmed_phrase.ends_with('"')
            {
                continue;
            }
            let r = phrase.start()..(phrase.start() + trimmed_phrase.len());
            if overlaps_quoted(&r, &quotes) {
                continue;
            }
            let quoted = format!("\"{trimmed_phrase}\"");
            push_issue(
                out,
                r,
                RULE_COMFY_QWEN_UNQUOTED_TEXT,
                "Comfy · Qwen Typography",
                GrammarSeverity::Style,
                format!(
                    "Qwen-Image renders visible signage much more accurately when exact text is wrapped in straight double quotes: {quoted}."
                ),
                vec![GrammarSuggestion {
                    label: format!("Wrap in quotes → {quoted}"),
                    replacement: quoted,
                }],
            );
        }
    }

    // 8. Structural Markdown bullets or `Subject:` labels inside Qwen/MOSS prompts
    if profile.is_natural_language_model() && !is_rule_ignored(ignored_rules, RULE_COMFY_STRUCTURE_BLEED) {
        for m in RE_STRUCT_LABEL.find_iter(seg) {
            let r = m.start()..m.end();
            if overlaps_quoted(&r, &quotes) {
                continue;
            }
            let trimmed = m.as_str().trim();
            push_issue(
                out,
                r,
                RULE_COMFY_STRUCTURE_BLEED,
                "Comfy · Structure Bleed",
                GrammarSeverity::Grammar,
                format!(
                    "Avoid `{trimmed}` bullets/labels inside a {model_lbl} prompt — write plain cohesive prose so the encoder renders it cleanly."
                ),
                vec![GrammarSuggestion {
                    label: format!("Remove `{trimmed}` prefix"),
                    replacement: String::new(),
                }],
            );
        }
    }

    // 9. MOSS-Image specific craft checks: weak vague hype adjectives & >160-word bloat
    if profile == ComfyPromptProfile::Moss {
        if !is_rule_ignored(ignored_rules, RULE_COMFY_MOSS_WEAK_ADJECTIVE) {
            for m in RE_MOSS_WEAK_ADJ.find_iter(seg) {
                let raw_r = m.start()..m.end();
                if overlaps_quoted(&raw_r, &quotes) {
                    continue;
                }
                let remove_r = expand_clean_removal_range(seg, raw_r);
                push_issue(
                    out,
                    remove_r,
                    RULE_COMFY_MOSS_WEAK_ADJECTIVE,
                    "Comfy · MOSS Craft",
                    GrammarSeverity::Style,
                    format!(
                        "`{}` is a vague hype word — MOSS-Image responds better to concrete physical cues (e.g. backlit, matte, overcast, wet reflections).",
                        m.as_str()
                    ),
                    vec![GrammarSuggestion {
                        label: format!("Remove \"{}\"", m.as_str()),
                        replacement: String::new(),
                    }],
                );
            }
        }

        if !is_rule_ignored(ignored_rules, RULE_COMFY_MOSS_LENGTH) {
            let mut word_count = 0usize;
            let mut overflow_start: Option<usize> = None;
            let mut last_end = 0usize;
            for m in RE_NON_WS.find_iter(seg) {
                word_count += 1;
                if word_count == 161 {
                    overflow_start = Some(m.start());
                }
                last_end = m.end();
            }
            if let Some(ov_start) = overflow_start
                && last_end > ov_start
            {
                push_issue(
                    out,
                    ov_start..last_end,
                    RULE_COMFY_MOSS_LENGTH,
                    "Comfy · MOSS Length",
                    GrammarSeverity::Style,
                    format!(
                        "Long caption ({word_count} words) — MOSS-Image stays sharpest around 40–130 words; extra modifiers dilute attention."
                    ),
                    Vec::new(),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comfy_lint_activates_only_in_diffusion_or_explicit_image_prompt_contexts() {
        let ignored: Vec<String> = Vec::new();
        let prose = "Please generate a nice picture of no blur (sharp:1.3) in 8k masterpiece.";
        // Normal chat / writing with Diffusion OFF must produce ZERO Comfy lint issues!
        assert!(
            lint_comfy_prompt_draft(prose, false, ComfyPromptProfile::Moss, false, &ignored)
                .is_empty()
        );
        // Slash commands unrelated to ComfyUI must produce ZERO issues even with Diffusion ON!
        assert!(
            lint_comfy_prompt_draft(
                "/go report.md::section[intro]",
                true,
                ComfyPromptProfile::Qwen,
                false,
                &ignored
            )
            .is_empty()
        );
        // With Diffusion ON, or `/create-image`, or fenced ```prompt, lint activates cleanly!
        let issues_armed =
            lint_comfy_prompt_draft(prose, true, ComfyPromptProfile::Moss, false, &ignored);
        assert!(issues_armed.iter().any(|i| i.rule_name == RULE_COMFY_FILLER_WASTE));
        assert!(issues_armed.iter().any(|i| i.rule_name == RULE_COMFY_NEGATIVE_LEAKAGE));
        assert!(issues_armed.iter().any(|i| i.rule_name == RULE_COMFY_WEIGHT_SYNTAX));
        assert!(issues_armed.iter().any(|i| i.rule_name == RULE_COMFY_BUZZWORD_SPAM));

        let slash_draft = "/create-image qwen-quality 2mp\nA portrait with soft boke and (eyes:1.4)";
        let slash_issues = lint_comfy_prompt_draft(
            slash_draft,
            false,
            ComfyPromptProfile::Qwen,
            false,
            &ignored,
        );
        assert!(slash_issues.iter().any(|i| i.rule_name == RULE_COMFY_TOKEN_TYPO));
        assert!(slash_issues.iter().any(|i| i.rule_name == RULE_COMFY_WEIGHT_SYNTAX));
        // Byte ranges must align strictly to the full multiline draft string (skipping Line 1 settings)!
        let typo = slash_issues
            .iter()
            .find(|i| i.rule_name == RULE_COMFY_TOKEN_TYPO)
            .unwrap();
        assert_eq!(&slash_draft[typo.byte_range.clone()], "boke");
        assert_eq!(typo.suggestions[0].replacement, "bokeh");

        // Windows CRLF (`\r\n`) and classic Mac CR (`\r`) preserve exact byte offsets on Line 2+!
        for sep in ["\r\n", "\r", "\u{2028}"] {
            let os_draft = format!("/create-image qwen-quality 2mp{sep}A portrait with soft boke");
            let os_issues = lint_comfy_prompt_draft(
                &os_draft,
                false,
                ComfyPromptProfile::Qwen,
                false,
                &ignored,
            );
            let t = os_issues
                .iter()
                .find(|i| i.rule_name == RULE_COMFY_TOKEN_TYPO)
                .unwrap_or_else(|| panic!("expected typo lint with separator {sep:?}"));
            assert_eq!(&os_draft[t.byte_range.clone()], "boke");
        }
    }

    #[test]
    fn comfy_lint_respects_qwen_quoted_typography_and_flags_unquoted_signs_and_contradictions() {
        let ignored: Vec<String> = Vec::new();
        // Quoted signage reading "8K NO ENTRY" must NOT trigger buzzword or negative-leakage!
        let clean_qwen = "A clean Swiss poster on matte cream paper. Centered at the top, bold black lettering reads \"8K NO ENTRY\" with crisp ink impression.";
        let clean_issues =
            lint_comfy_prompt_card(clean_qwen, ComfyPromptProfile::Qwen, false, &ignored);
        assert!(
            clean_issues.is_empty(),
            "Clean Qwen prompt with quoted signage must have 0 issues, got: {clean_issues:?}"
        );

        // Unquoted signage + contradiction + directive header skipping
        let dirty_qwen = "ar: 3:2\nseed: 42\nA pitch black night alley with bright midday sunlight and a wooden sign that says OPEN LATE on the right wall.";
        let dirty_issues =
            lint_comfy_prompt_card(dirty_qwen, ComfyPromptProfile::Qwen, false, &ignored);
        assert!(dirty_issues.iter().any(|i| i.rule_name == RULE_COMFY_CONTRADICTION));
        let sign_issue = dirty_issues
            .iter()
            .find(|i| i.rule_name == RULE_COMFY_QWEN_UNQUOTED_TEXT)
            .expect("Expected Qwen unquoted text warning");
        assert_eq!(&dirty_qwen[sign_issue.byte_range.clone()], "OPEN LATE");
        assert_eq!(sign_issue.suggestions[0].replacement, "\"OPEN LATE\"");
    }

    #[test]
    fn comfy_lint_moss_craft_weak_adjectives_and_length_and_generic_skips_weights() {
        let ignored: Vec<String> = Vec::new();
        let moss = "Subject: A stunning 35mm photograph with goache texture and without watermark.";
        let issues = lint_comfy_prompt_card(moss, ComfyPromptProfile::Moss, false, &ignored);
        assert!(issues.iter().any(|i| i.rule_name == RULE_COMFY_STRUCTURE_BLEED));
        assert!(issues.iter().any(|i| i.rule_name == RULE_COMFY_MOSS_WEAK_ADJECTIVE));
        assert!(issues.iter().any(|i| i.rule_name == RULE_COMFY_TOKEN_TYPO));
        assert!(issues.iter().any(|i| i.rule_name == RULE_COMFY_NEGATIVE_LEAKAGE));

        // Generic workflow (e.g. SDXL) should NOT nag on `(sharp:1.3)` weight syntax or MOSS weak words
        let sdxl = "A stunning portrait with (sharp eyes:1.2) and without watermark.";
        let gen_issues = lint_comfy_prompt_card(sdxl, ComfyPromptProfile::Generic, true, &ignored);
        assert!(!gen_issues.iter().any(|i| i.rule_name == RULE_COMFY_WEIGHT_SYNTAX));
        assert!(!gen_issues.iter().any(|i| i.rule_name == RULE_COMFY_MOSS_WEAK_ADJECTIVE));
        assert!(gen_issues.iter().any(|i| i.rule_name == RULE_COMFY_NEGATIVE_LEAKAGE));
    }
}
