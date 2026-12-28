use std::sync::OnceLock;

use regex::Regex;

/// Normalized assistant reply ready to be persisted to SQLite and rendered in Results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedAssistantOutput {
    pub content: String,
    pub thinking: String,
}

/// Normalizes cross-provider LLM assistant output before persisting to SQLite.
///
/// Handles real-world quirks across local (Gemma, Qwen, Llama, DeepSeek) and cloud
/// (Claude, GPT, Gemini) models without ever mutating the interior of code/data blocks:
/// - Normalizes `\r\n` / `\r` line endings to `\n`.
/// - Extracts inline `<think>...</think>` blocks (including unclosed trailing `<think>` on
///   cancellation or truncation) into `thinking`.
/// - Unwraps accidental outer ```` ```markdown ```` / ```` ```md ```` wrappers when a model wraps
///   its entire reply in a single Markdown fence.
/// - Normalizes Jinrai fence tag drift on opening fences (`jinrai_splice`/`jinrai-edit` ->
///   `jinrai-splice`, `jinrai_table` -> `jinrai-table`, `jinrai_file` -> `jinrai-file`,
///   `jinrai-prompt`/`jinrai_prompt`/`PROMPT` -> `prompt`).
/// - Auto-closes any unclosed code fence at EOF so downstream transcript Markdown never breaks.
/// - Inserts missing blank lines around GFM tables and before opening code fences glued to prose,
///   and collapses 4+ consecutive blank lines outside code blocks.
pub fn normalize_assistant_output(
    raw_content: &str,
    existing_thinking: &str,
) -> NormalizedAssistantOutput {
    let content_lf = normalize_line_endings(raw_content);
    let existing_think_lf = normalize_line_endings(existing_thinking);

    // 1. Extract inline `<think>...</think>` (and unclosed trailing `<think>`) outside code fences.
    let (without_think, extracted_think) = extract_inline_think_blocks(&content_lf);
    let thinking = merge_thinking(&existing_think_lf, &extracted_think);

    // 2. Unwrap an accidental single outer ```markdown / ```md fence wrapping the entire reply.
    let unwrapped = unwrap_single_outer_markdown_fence(&without_think);

    // 3. Fence-aware tag normalization, auto-closing unclosed fences, and table/fence spacing.
    let normalized = normalize_markdown_structure(&unwrapped);

    NormalizedAssistantOutput {
        content: normalized.trim().to_string(),
        thinking,
    }
}

fn normalize_line_endings(s: &str) -> String {
    if !s.contains('\r') {
        return s.to_string();
    }
    s.replace("\r\n", "\n").replace('\r', "\n")
}

fn merge_thinking(existing: &str, extracted: &str) -> String {
    let a = existing.trim();
    let b = extracted.trim();
    match (a.is_empty(), b.is_empty()) {
        (true, true) => String::new(),
        (false, true) => a.to_string(),
        (true, false) => b.to_string(),
        (false, false) => {
            if a == b || a.contains(b) {
                a.to_string()
            } else if b.contains(a) {
                b.to_string()
            } else {
                format!("{a}\n\n{b}")
            }
        }
    }
}

/// Parses an opening fence line (up to 3 leading spaces, 3+ `` ` `` or `~`).
/// Returns `(leading_spaces, fence_char, fence_len, info_string)`.
fn parse_opening_fence(line: &str) -> Option<(usize, char, usize, &str)> {
    let lead = line.bytes().take_while(|&b| b == b' ').count();
    if lead > 3 {
        return None;
    }
    let rest = &line[lead..];
    let first = rest.chars().next()?;
    if first != '`' && first != '~' {
        return None;
    }
    let len = rest.chars().take_while(|&c| c == first).count();
    if len < 3 {
        return None;
    }
    let info = &rest[len..];
    // CommonMark: backtick info strings cannot contain backticks.
    if first == '`' && info.contains('`') {
        return None;
    }
    Some((lead, first, len, info))
}

/// Returns true if `line` closes an open fence of `(fence_char, fence_len)`.
fn is_closing_fence(line: &str, fence_char: char, fence_len: usize) -> bool {
    let lead = line.bytes().take_while(|&b| b == b' ').count();
    if lead > 3 {
        return false;
    }
    let rest = &line[lead..];
    if !rest.starts_with(fence_char) {
        return false;
    }
    let run = rest.chars().take_while(|&c| c == fence_char).count();
    run >= fence_len && rest[run..].trim().is_empty()
}

const THINK_TAG_PAIRS: &[(&str, &str)] = &[
    ("<think>", "</think>"),
    ("<thought>", "</thought>"),
    ("<thinking>", "</thinking>"),
    ("<|thought|>", "<|/thought|>"),
];

fn find_think_open_tag(lower: &str) -> Option<(usize, usize, &'static str)> {
    let mut best: Option<(usize, usize, &'static str)> = None;
    for &(open, close) in THINK_TAG_PAIRS {
        if let Some(pos) = lower.find(open)
            && best.is_none_or(|(bpos, _, _)| pos < bpos)
        {
            best = Some((pos, open.len(), close));
        }
    }
    best
}

/// Extracts `<think>...</think>`, `<thought>...</thought>`, `<thinking>...</thinking>`, and
/// `<|thought|>...<|/thought|>` blocks (including unclosed trailing blocks) outside fenced code.
pub fn extract_inline_think_blocks(input: &str) -> (String, String) {
    let lower_all = input.to_ascii_lowercase();
    if !lower_all.contains("<think") && !lower_all.contains("<thought") && !lower_all.contains("<|thought") {
        return (input.to_string(), String::new());
    }

    let mut out_lines: Vec<String> = Vec::new();
    let mut think_chunks: Vec<String> = Vec::new();
    let mut active_think = String::new();
    let mut active_close_tag: Option<&'static str> = None;
    let mut open_fence: Option<(char, usize)> = None;

    for line in input.split('\n') {
        if let Some((fc, flen)) = open_fence {
            out_lines.push(line.to_string());
            if is_closing_fence(line, fc, flen) {
                open_fence = None;
            }
            continue;
        }

        if active_close_tag.is_none()
            && let Some((_, fc, flen, _)) = parse_opening_fence(line)
        {
            open_fence = Some((fc, flen));
            out_lines.push(line.to_string());
            continue;
        }

        let mut remaining = line;
        let mut kept_line = String::new();
        let mut touched_think = false;

        while !remaining.is_empty() {
            let low = remaining.to_ascii_lowercase();
            if let Some(close_tag) = active_close_tag {
                if let Some(close_pos) = low.find(close_tag) {
                    active_think.push_str(&remaining[..close_pos]);
                    let trimmed_chunk = active_think.trim();
                    if !trimmed_chunk.is_empty() {
                        think_chunks.push(trimmed_chunk.to_string());
                    }
                    active_think.clear();
                    remaining = &remaining[close_pos + close_tag.len()..];
                    active_close_tag = None;
                    touched_think = true;
                } else {
                    active_think.push_str(remaining);
                    active_think.push('\n');
                    touched_think = true;
                    break;
                }
            } else if let Some((open_pos, open_len, close_tag)) = find_think_open_tag(&low) {
                kept_line.push_str(&remaining[..open_pos]);
                remaining = &remaining[open_pos + open_len..];
                active_close_tag = Some(close_tag);
                touched_think = true;
            } else {
                kept_line.push_str(remaining);
                break;
            }
        }

        if !touched_think || !kept_line.trim().is_empty() {
            out_lines.push(kept_line);
        }
    }

    // Handle unclosed trailing thinking block (e.g. cancelled or truncated stream)
    if active_close_tag.is_some() {
        let trimmed_chunk = active_think.trim();
        if !trimmed_chunk.is_empty() {
            think_chunks.push(trimmed_chunk.to_string());
        }
    }

    let cleaned = out_lines.join("\n").trim_start_matches('\n').to_string();
    (cleaned, think_chunks.join("\n\n"))
}

/// Unwraps a single outer ```` ```markdown ```` / ```` ```md ```` / `~~~markdown` fence when it
/// wraps the ENTIRE non-empty reply. Leaves partial/multi-block replies untouched.
fn unwrap_single_outer_markdown_fence(input: &str) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let lines: Vec<&str> = trimmed.lines().collect();
    if lines.len() < 2 {
        return trimmed.to_string();
    }
    let Some((_, fc, flen, info)) = parse_opening_fence(lines[0]) else {
        return trimmed.to_string();
    };
    let info_trim = info.trim().to_ascii_lowercase();
    if !matches!(info_trim.as_str(), "markdown" | "md" | "gfm" | "commonmark") {
        return trimmed.to_string();
    }

    // Walk lines to check whether this opening fence closes ONLY on the very last line
    // (or is unclosed at EOF, in which case we still unwrap the accidental wrapper).
    let mut inner_depth = 0usize;
    let mut closed_at: Option<usize> = None;
    for (idx, line) in lines.iter().enumerate().skip(1) {
        if is_closing_fence(line, fc, flen) {
            if inner_depth > 0 {
                inner_depth -= 1;
                continue;
            }
            closed_at = Some(idx);
            break;
        }
        // Track nested inner fences of the same char when outer fence is 3 chars
        if flen == 3
            && let Some((_, ic, ilen, iinfo)) = parse_opening_fence(line)
            && ic == fc
            && ilen >= 3
            && !iinfo.trim().is_empty()
        {
            inner_depth += 1;
        }
    }

    match closed_at {
        Some(last_idx) if last_idx == lines.len() - 1 => {
            lines[1..last_idx].join("\n").trim().to_string()
        }
        None => {
            // Unclosed outer ```markdown wrapper around entire reply
            lines[1..].join("\n").trim().to_string()
        }
        Some(_) => {
            // Fence closed mid-reply followed by prose — NOT a full-reply wrapper.
            trimmed.to_string()
        }
    }
}

/// Normalizes opening fence tag drift (case/underscores/aliases) while preserving attributes.
fn normalize_fence_info(info: &str) -> String {
    let trimmed = info.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    // Split leading token from optional attribute tail (e.g. `path="a.md"` or `:foo.md`)
    let split_idx = trimmed
        .find(|c: char| c.is_whitespace() || c == ':')
        .unwrap_or(trimmed.len());
    let head = &trimmed[..split_idx];
    let tail = &trimmed[split_idx..];
    let head_low = head.to_ascii_lowercase();

    let canonical_head: Option<&'static str> = match head_low.as_str() {
        "jinrai-splice" | "jinrai_splice" | "jinrai-edit" | "jinrai_edit" | "jinrai-patch"
        | "jinrai_patch" => Some("jinrai-splice"),
        "jinrai-table" | "jinrai_table" => Some("jinrai-table"),
        "jinrai-file" | "jinrai_file" => Some("jinrai-file"),
        "prompt" | "jinrai-prompt" | "jinrai_prompt" | "prompt-card" | "prompt_card"
        | "image-prompt" | "image_prompt" | "comfy-prompt" | "comfy_prompt"
            if tail.trim().is_empty() =>
        {
            Some("prompt")
        }
        _ => None,
    };

    match canonical_head {
        Some(canon) => format!("{canon}{tail}"),
        None => trimmed.to_string(),
    }
}

/// Returns true if `line` is a valid GFM table separator row (e.g. `| --- | :---: | ---: |`).
fn is_gfm_table_separator(line: &str) -> bool {
    static SEP_RE: OnceLock<Regex> = OnceLock::new();
    let re = SEP_RE.get_or_init(|| {
        Regex::new(r"^\s*\|?(?:\s*:?-{3,}:?\s*\|)+\s*:?-{3,}:?\s*\|?\s*$").unwrap()
    });
    let t = line.trim();
    t.contains('|') && t.contains("---") && re.is_match(t)
}

fn looks_like_table_row(line: &str) -> bool {
    let t = line.trim();
    !t.is_empty() && t.contains('|') && !t.starts_with("```") && !t.starts_with("~~~")
}

/// Fence-aware Markdown normalizer:
/// - Normalizes opening fence tag drift (`jinrai_splice` -> `jinrai-splice`, etc.).
/// - Inserts missing blank lines before opening code fences glued to prose.
/// - Inserts missing blank lines before & after GFM tables glued to prose.
/// - Collapses 4+ consecutive blank lines outside code blocks down to 2 blank lines.
/// - Auto-closes any unclosed code fence at EOF with matching fence char & length.
pub fn normalize_markdown_structure(input: &str) -> String {
    let lines: Vec<&str> = input.split('\n').collect();
    let n = lines.len();
    let mut out: Vec<String> = Vec::with_capacity(n + 8);
    let mut open_fence: Option<(char, usize, bool)> = None; // (char, len, track_nested)
    let mut inner_depth = 0usize;
    let mut in_table = false;
    let mut blank_run = 0usize;

    let mut i = 0usize;
    while i < n {
        let line = lines[i];

        // Inside an open code/data fence: NEVER mutate interior content.
        if let Some((fc, flen, track_nested)) = open_fence {
            if is_closing_fence(line, fc, flen) {
                if inner_depth > 0 {
                    inner_depth -= 1;
                    out.push(line.to_string());
                } else {
                    out.push(line.to_string());
                    open_fence = None;
                    blank_run = 0;
                }
            } else {
                if track_nested
                    && let Some((_, ic, ilen, iinfo)) = parse_opening_fence(line)
                    && ic == fc
                    && ilen >= 3
                    && !iinfo.trim().is_empty()
                {
                    inner_depth += 1;
                }
                out.push(line.to_string());
            }
            i += 1;
            continue;
        }

        // Check for opening fence outside code blocks.
        if let Some((lead, fc, flen, info)) = parse_opening_fence(line) {
            if in_table {
                in_table = false;
            }
            // Insert blank line if glued directly after prose (non-empty, non-blockquote).
            if let Some(prev) = out.last()
                && !prev.trim().is_empty()
                && !prev.trim_start().starts_with('>')
            {
                out.push(String::new());
            }
            let norm_info = normalize_fence_info(info);
            let indent = " ".repeat(lead);
            let fence_str: String = std::iter::repeat_n(fc, flen).collect();
            out.push(format!("{indent}{fence_str}{norm_info}"));
            let track_nested = flen == 3
                && (norm_info.starts_with("jinrai-file")
                    || norm_info.contains("path=")
                    || norm_info.contains("file="));
            open_fence = Some((fc, flen, track_nested));
            inner_depth = 0;
            blank_run = 0;
            i += 1;
            continue;
        }

        // Outside code fences: handle GFM table start / continuation / end.
        if !in_table
            && i + 1 < n
            && looks_like_table_row(line)
            && is_gfm_table_separator(lines[i + 1])
        {
            if let Some(prev) = out.last()
                && !prev.trim().is_empty()
                && !prev.trim_start().starts_with('>')
            {
                out.push(String::new());
            }
            out.push(line.to_string());
            out.push(lines[i + 1].to_string());
            in_table = true;
            blank_run = 0;
            i += 2;
            continue;
        }

        if in_table {
            if looks_like_table_row(line) {
                out.push(line.to_string());
                i += 1;
                continue;
            } else {
                in_table = false;
                if !line.trim().is_empty() {
                    out.push(String::new());
                }
            }
        }

        // Collapse excessive blank runs outside fences (keep at most 2 consecutive empty lines).
        if line.trim().is_empty() {
            blank_run += 1;
            if blank_run <= 2 {
                out.push(String::new());
            }
        } else {
            blank_run = 0;
            out.push(line.to_string());
        }
        i += 1;
    }

    // Auto-close any unclosed code fence at EOF.
    if let Some((fc, flen, _)) = open_fence {
        let closing: String = std::iter::repeat_n(fc, flen).collect();
        out.push(closing);
    }

    out.join("\n")
}

/// Cleans an extracted ComfyUI image prompt card into a crisp, ready-to-render caption:
/// Extracts an image prompt (and optional negative prompt) from a hallucinated JSON tool-call
/// envelope or raw JSON prompt object emitted by an LLM (e.g., ChatGPT-style
/// `{"action": "dalle.text2im", "action_input": "{ \"prompt\": \"...\" }"}`,
/// OpenAI/Qwen `{"name": ..., "arguments": {"prompt": "..."}}`, or `{"prompt": "..."}`).
///
/// Unwraps optional outer ```` ```json ```` fences and recursively parses nested stringified JSON
/// up to 4 levels deep. Returns `None` for ordinary prose or JSON objects without an image prompt.
pub fn extract_json_image_prompt(raw: &str) -> Option<(String, Option<String>)> {
    let candidate = unwrap_optional_json_fence(raw);
    if !candidate.starts_with('{') && !candidate.starts_with('[') {
        return None;
    }
    let val: serde_json::Value = serde_json::from_str(candidate).ok()?;
    extract_prompt_from_json_value(&val, 0)
}

/// Returns `true` when `raw` looks like a raw JSON object/array or JSON tool-call envelope
/// (including truncated streaming JSON) that must NEVER be forwarded raw to ComfyUI or stored
/// as an Active Image Prompt.
pub fn looks_like_raw_json_blob(raw: &str) -> bool {
    let candidate = unwrap_optional_json_fence(raw);
    if candidate.is_empty() {
        return false;
    }
    if (candidate.starts_with('{') && candidate.ends_with('}'))
        || (candidate.starts_with('[') && candidate.ends_with(']'))
    {
        if serde_json::from_str::<serde_json::Value>(candidate).is_ok() {
            return true;
        }
    }
    if candidate.starts_with('{') {
        let low = candidate.to_ascii_lowercase();
        if low.contains("\"action\"")
            || low.contains("\"action_input\"")
            || low.contains("\"tool_calls\"")
            || low.contains("\"arguments\"")
            || low.contains("\"dalle")
            || low.contains("\"prompt\"")
        {
            return true;
        }
    }
    false
}

fn unwrap_optional_json_fence(raw: &str) -> &str {
    let trimmed = raw.trim();
    let lines: Vec<&str> = trimmed.lines().collect();
    if lines.len() >= 2
        && let Some((_, fc, flen, info)) = parse_opening_fence(lines[0])
    {
        let info_low = info.trim().to_ascii_lowercase();
        if info_low.is_empty() || info_low == "json" || info_low == "jsonc" || info_low == "prompt"
        {
            let start = lines[0].len() + 1;
            if start <= trimmed.len() {
                let after_open = &trimmed[start..];
                if let Some(last_nl) = after_open.rfind('\n') {
                    let last_line = &after_open[last_nl + 1..];
                    if is_closing_fence(last_line, fc, flen) {
                        return after_open[..last_nl].trim();
                    }
                }
                return after_open.trim();
            }
        }
    }
    trimmed
}

fn extract_prompt_from_json_value(
    val: &serde_json::Value,
    depth: usize,
) -> Option<(String, Option<String>)> {
    if depth > 4 {
        return None;
    }
    match val {
        serde_json::Value::Array(items) => {
            for item in items.iter().rev() {
                if let Some(found) = extract_prompt_from_json_value(item, depth + 1) {
                    return Some(found);
                }
            }
            None
        }
        serde_json::Value::Object(map) => {
            // 1. Unwrap nested tool-call container fields (including stringified JSON in `action_input`/`arguments`)
            for key in [
                "action_input",
                "arguments",
                "input",
                "parameters",
                "params",
                "payload",
                "function",
                "tool_calls",
                "calls",
            ] {
                if let Some(child) = map.get(key) {
                    match child {
                        serde_json::Value::String(s) => {
                            let st = s.trim();
                            if (st.starts_with('{') || st.starts_with('['))
                                && let Ok(nested) = serde_json::from_str::<serde_json::Value>(st)
                                && let Some(found) =
                                    extract_prompt_from_json_value(&nested, depth + 1)
                            {
                                return Some(found);
                            }
                        }
                        serde_json::Value::Object(_) | serde_json::Value::Array(_) => {
                            if let Some(found) = extract_prompt_from_json_value(child, depth + 1) {
                                return Some(found);
                            }
                        }
                        _ => {}
                    }
                }
            }

            // 2. Direct prompt fields inside the object
            for pkey in ["prompt", "image_prompt", "positive_prompt", "positive", "caption"] {
                if let Some(serde_json::Value::String(raw_p)) = map.get(pkey) {
                    let cleaned = clean_extracted_prompt_card_inner(raw_p, false);
                    if !cleaned.is_empty() && !looks_like_raw_json_blob(&cleaned) {
                        let neg = ["negative_prompt", "negative", "neg_prompt"]
                            .into_iter()
                            .find_map(|nk| map.get(nk).and_then(|v| v.as_str()))
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty());
                        return Some((cleaned, neg));
                    }
                }
            }

            // 3. Plain-string `action_input` when `action` names an image generation tool (e.g. `dalle.text2im`)
            let action_is_image = ["action", "tool", "name"]
                .into_iter()
                .filter_map(|k| map.get(k).and_then(|v| v.as_str()))
                .any(|a| {
                    let al = a.to_ascii_lowercase();
                    al.contains("dalle")
                        || al.contains("text2im")
                        || al.contains("image")
                        || al.contains("comfy")
                        || al.contains("draw")
                });
            if action_is_image
                && let Some(serde_json::Value::String(raw_p)) = map.get("action_input")
            {
                let cleaned = clean_extracted_prompt_card_inner(raw_p, false);
                if !cleaned.is_empty() && !looks_like_raw_json_blob(&cleaned) {
                    return Some((cleaned, None));
                }
            }

            None
        }
        _ => None,
    }
}

/// Cleans an extracted ```` ```prompt ```` card body into pure natural-language caption text:
/// - Unwraps hallucinated JSON tool-call envelopes (`{"action": "dalle.text2im", ...}`).
/// - Strips conversational preambles (`Here is your prompt:`, `Prompt:`, `Caption:`).
/// - Flattens accidental bulleted or `Subject:/Style:/Lighting:` structured lists into a
///   single natural-language paragraph.
/// - Strips outer balanced straight or smart quotes (`"..."`, `“...”`, `'...'`).
pub fn clean_extracted_prompt_card(raw: &str) -> String {
    clean_extracted_prompt_card_inner(raw, true)
}

fn clean_extracted_prompt_card_inner(raw: &str, allow_json_unwrap: bool) -> String {
    if allow_json_unwrap
        && let Some((unwrapped, _)) = extract_json_image_prompt(raw)
    {
        return unwrapped;
    }
    static PREAMBLE_RE: OnceLock<Regex> = OnceLock::new();
    static BULLET_RE: OnceLock<Regex> = OnceLock::new();
    static FIELD_RE: OnceLock<Regex> = OnceLock::new();

    let preamble_re = PREAMBLE_RE.get_or_init(|| {
        Regex::new(
            r"(?i)^(?:\*{1,2}|_{1,2}|#{1,6}\s*)?(?:here(?:'s| is)\s+(?:your|the|a)?\s*)?(?:final\s+|refined\s+|updated\s+|revised\s+|enhanced\s+|image\s+|comfy(?:ui)?\s+|moss\s+|qwen\s+)?(?:prompt(?:\s+card)?|caption)(?:\*{1,2}|_{1,2})?\s*:\s*(?:\*{1,2}|_{1,2})?\s*",
        )
        .unwrap()
    });
    let bullet_re = BULLET_RE.get_or_init(|| {
        Regex::new(r"^\s*(?:[-*•–—]|\d+[.)])\s+").unwrap()
    });
    let field_re = FIELD_RE.get_or_init(|| {
        Regex::new(
            r"(?i)^(?:\*{1,2}|_{1,2})?(?:subject|scene|setting|style|art\s*style|medium|lighting|light|mood|atmosphere|composition|framing|camera|lens|colors?|color\s*palette|palette|details?|texture|textures|background|foreground|environment|quality|action|pose|expression|clothing|outfit|character|time\s*of\s*day)(?:\*{1,2}|_{1,2})?\s*:\s*(?:\*{1,2}|_{1,2})?",
        )
        .unwrap()
    });

    let lf = normalize_line_endings(raw);
    let mut lines: Vec<String> = lf
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect();

    if lines.is_empty() {
        return String::new();
    }

    // Strip leading preamble prefix (or pure preamble header line)
    while let Some(first) = lines.first().cloned() {
        let stripped = preamble_re.replace(&first, "").trim().to_string();
        if stripped != first {
            if stripped.is_empty() {
                lines.remove(0);
                continue;
            } else {
                lines[0] = stripped;
                break;
            }
        }
        break;
    }

    if lines.is_empty() {
        return String::new();
    }

    // Detect if the model emitted a bulleted or `Field: value` list instead of prose.
    let list_like_count = lines
        .iter()
        .filter(|l| bullet_re.is_match(l) || field_re.is_match(l))
        .count();
    let is_structured_list = lines.len() >= 2 && list_like_count * 2 >= lines.len();

    let joined = if is_structured_list {
        let mut parts: Vec<String> = Vec::with_capacity(lines.len());
        for line in &lines {
            let no_bullet = bullet_re.replace(line, "");
            let no_field = field_re.replace(&no_bullet, "");
            let cleaned = no_field
                .trim()
                .trim_matches('*')
                .trim_end_matches([',', ';'])
                .trim();
            if !cleaned.is_empty() {
                parts.push(cleaned.to_string());
            }
        }
        parts.join(", ")
    } else {
        // Also strip a lone field label if a single line starts with e.g. `Prompt: ...`
        lines.join(" ")
    };

    let unquoted = strip_outer_quotes(joined.trim());
    collapse_inline_spaces(unquoted)
}

fn strip_outer_quotes(s: &str) -> &str {
    let mut cur = s.trim();
    loop {
        let next = if let Some(inner) = cur.strip_prefix('"').and_then(|x| x.strip_suffix('"')) {
            inner.trim()
        } else if let Some(inner) = cur.strip_prefix('“').and_then(|x| x.strip_suffix('”')) {
            inner.trim()
        } else if let Some(inner) = cur.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')) {
            inner.trim()
        } else if let Some(inner) = cur.strip_prefix('‘').and_then(|x| x.strip_suffix('’')) {
            inner.trim()
        } else {
            break;
        };
        if next.is_empty() {
            break;
        }
        cur = next;
    }
    cur
}

fn collapse_inline_spaces(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out.trim().to_string()
}

/// Deterministic snippet extractor for `Ctrl+Shift+↑` (Pull), `Ctrl+Shift+Y` / `/copy` consistency:
/// 1. Latest extracted image prompt card (cleaned).
/// 2. Latest non-Jinrai-meta fenced code/data block (skipping `jinrai-file`, `jinrai-splice`, `jinrai-table`).
/// 3. Trimmed assistant reply text.
pub fn extract_best_snippet(content: &str) -> Option<String> {
    let cards = crate::comfy::extract_prompt_cards(content);
    if let Some(last_card) = cards.into_iter().last() {
        let c = last_card.trim();
        if !c.is_empty() {
            return Some(c.to_string());
        }
    }

    let mut best_code_block: Option<String> = None;
    for (info, body) in crate::workspace::scan_fenced_blocks(content) {
        let tag = info
            .trim()
            .split(|c: char| c.is_whitespace() || c == ':')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if matches!(
            tag.as_str(),
            "jinrai-file" | "jinrai-splice" | "jinrai-table"
        ) {
            continue;
        }
        let trimmed = body.trim();
        if !trimmed.is_empty() {
            best_code_block = Some(trimmed.to_string());
        }
    }
    if best_code_block.is_some() {
        return best_code_block;
    }

    let trimmed = content.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Builds a concise, token-efficient 1-shot repair prompt containing ONLY the exact local
/// validator error and the offending block so the LLM can fix syntax/schema mistakes cleanly.
pub fn build_validator_repair_prompt(
    rel_path: &str,
    target: Option<&str>,
    block_kind: &str,
    error_msg: &str,
    failed_block: &str,
) -> String {
    let target_clause = target
        .filter(|t| !t.trim().is_empty())
        .map(|t| format!(" (target `{t}`)"))
        .unwrap_or_default();
    let fence = if failed_block.contains("```") {
        "````"
    } else {
        "```"
    };
    let attr_key = if block_kind == "jinrai-table" {
        "sheet"
    } else {
        "target"
    };
    format!(
        "Your previous `{block_kind}` block for `{rel_path}`{target_clause} failed local validation:\n\
         Error: {error_msg}\n\n\
         Offending block:\n\
         {fence}\n\
         {}\n\
         {fence}\n\n\
         Emit ONLY the single corrected `{block_kind}` fenced block (with valid syntax and matching `path=\"{rel_path}\"{}`). No extra commentary.",
        failed_block.trim_end(),
        target
            .filter(|t| !t.trim().is_empty())
            .map(|t| format!(" {attr_key}=\"{t}\""))
            .unwrap_or_default()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comfy::extract_prompt_cards;
    use crate::structured::extract_structured_splices;
    use crate::tables::extract_table_patches;
    use crate::workspace::extract_file_proposals;

    // ── Offline Cross-Provider Golden Fixture Suite (Gemma, Qwen, Llama, Claude, GPT, Gemini) ──

    #[test]
    fn golden_qwen_inline_and_unclosed_think_plus_tag_drift() {
        // Qwen-style reply: inline <think>...</think>, tag drift `jinrai_splice`, glued prose+fence.
        let raw = "<think>\nCheck the timeout value and keep indentation.\n</think>\nUpdated timeout:\n```jinrai_splice path=\"config.json\" target=\"server.timeout\"\n30\n```";
        let out = normalize_assistant_output(raw, "");
        assert_eq!(out.thinking, "Check the timeout value and keep indentation.");
        assert!(out.content.contains("Updated timeout:\n\n```jinrai-splice path=\"config.json\" target=\"server.timeout\""));

        let splices = extract_structured_splices(&out.content, None);
        assert_eq!(splices.len(), 1);
        assert_eq!(splices[0].rel_path, "config.json");
        assert_eq!(splices[0].target.as_deref(), Some("server.timeout"));
        assert_eq!(splices[0].replacement.trim(), "30");

        // Unclosed <think> on cancelled/truncated stream
        let truncated = "<think>Still reasoning about the schema...";
        let out2 = normalize_assistant_output(truncated, "");
        assert_eq!(out2.thinking, "Still reasoning about the schema...");
        assert!(out2.content.is_empty());
    }

    #[test]
    fn golden_gemma_glued_gfm_table_and_excess_blank_lines() {
        // Gemma-style reply: prose glued directly onto a GFM table, prose glued after, and 5 blank lines.
        let raw = "Here are the quarterly numbers:\n| Quarter | Revenue |\n| --- | ---: |\n| Q1 | 1200 |\n| Q2 | 1550 |\nRevenue grew 29%.\n\n\n\n\nNext steps below.";
        let out = normalize_assistant_output(raw, "");
        assert!(out.content.contains("Here are the quarterly numbers:\n\n| Quarter | Revenue |"));
        assert!(out.content.contains("| Q2 | 1550 |\n\nRevenue grew 29%."));
        assert!(!out.content.contains("\n\n\n\n"));
        assert!(out.content.contains("Next steps below."));
    }

    #[test]
    fn golden_gpt_outer_markdown_wrapper_unwrap() {
        // GPT-style reply wrapping the entire answer in ```markdown ... ```
        let raw = "```markdown\n# Release Summary\n\nAll tests passed.\n\n| Suite | Count |\n| --- | --- |\n| Core | 80 |\n```";
        let out = normalize_assistant_output(raw, "");
        assert!(out.content.starts_with("# Release Summary"));
        assert!(!out.content.starts_with("```markdown"));
        assert!(!out.content.ends_with("```"));
    }

    #[test]
    fn golden_claude_four_backtick_and_tilde_nested_markdown_edit() {
        // Claude-style 4-backtick jinrai-file containing triple-backtick code examples inside a .md doc.
        let raw = "Updated README with a bash snippet.\n\n````jinrai-file path=\"README.md\"\n# Guide\n\n```bash\ncargo test --workspace\n```\n\nDone.\n````";
        let out = normalize_assistant_output(raw, "");
        let proposals = extract_file_proposals(&out.content, None);
        assert_eq!(proposals.len(), 1);
        assert_eq!(proposals[0].rel_path, "README.md");
        assert!(proposals[0].new_content.contains("```bash\ncargo test --workspace\n```"));
        assert!(proposals[0].new_content.contains("Done."));

        // Tilde fence variant
        let tilde_raw = "~~~JINRAI_FILE path=\"notes.md\"\n# Notes\n\n```json\n{\"ok\": true}\n```\n~~~";
        let out2 = normalize_assistant_output(tilde_raw, "");
        assert!(out2.content.starts_with("~~~jinrai-file path=\"notes.md\""));
        let props2 = extract_file_proposals(&out2.content, None);
        assert_eq!(props2.len(), 1);
        assert_eq!(props2[0].rel_path, "notes.md");
        assert!(props2[0].new_content.contains("{\"ok\": true}"));
    }

    #[test]
    fn golden_llama_unclosed_fence_and_table_tag_drift() {
        // Llama-style truncated stream with unclosed fence & `jinrai_table` tag drift.
        let raw = "Applying row update:\n```jinrai_table path=\"budget.csv\"\n{\"ops\":[{\"op\":\"set_cell\",\"cell\":\"B2\",\"value\":42}]}";
        let out = normalize_assistant_output(raw, "");
        assert!(out.content.ends_with("\n```"));
        let patches = extract_table_patches(&out.content, None);
        assert_eq!(patches.len(), 1);
        assert_eq!(patches[0].rel_path, "budget.csv");
        assert_eq!(patches[0].ops.len(), 1);
    }

    #[test]
    fn golden_gemini_bulleted_prompt_card_cleaning_and_snippet_extraction() {
        // Gemini-style prompt card with `jinrai-prompt` fence, preamble, quotes, and bulleted fields.
        let raw = "Here is a refined caption:\n\n````jinrai-prompt\nHere is your prompt:\n- **Subject:** \"A lone lantern-lit tea house perched on a misty cliff\"\n- **Lighting:** warm golden interior glow against cool twilight fog\n- **Style:** crisp gouache illustration with painterly brushwork\n````";
        let out = normalize_assistant_output(raw, "");
        assert!(out.content.contains("````prompt\n"));

        let cards = extract_prompt_cards(&out.content);
        assert_eq!(cards.len(), 1);
        let card = &cards[0];
        assert!(!card.to_ascii_lowercase().contains("here is your prompt"));
        assert!(!card.contains("**Subject:**"));
        assert!(card.contains("A lone lantern-lit tea house perched on a misty cliff"));
        assert!(card.contains("warm golden interior glow against cool twilight fog"));
        assert!(card.contains("crisp gouache illustration with painterly brushwork"));

        // Snippet extractor prioritizes prompt card over prose
        let best = extract_best_snippet(&out.content).unwrap();
        assert_eq!(best, *card);
    }

    #[test]
    fn code_interior_is_never_mutated_including_blank_lines_and_think_text() {
        let raw = "Example:\n\n```xml\n<think>literal xml tag</think>\n\n\n\n\n<row>| a | b |</row>\n```";
        let out = normalize_assistant_output(raw, "");
        assert!(out.thinking.is_empty());
        assert!(out.content.contains("<think>literal xml tag</think>\n\n\n\n\n<row>| a | b |</row>"));
    }

    #[test]
    fn clean_prompt_card_strips_preamble_and_smart_quotes() {
        let raw = "**Final Prompt:** “A sunlit brass astrolabe resting on weathered oak, shallow depth of field”";
        assert_eq!(
            clean_extracted_prompt_card(raw),
            "A sunlit brass astrolabe resting on weathered oak, shallow depth of field"
        );
    }

    #[test]
    fn validator_repair_prompt_includes_exact_error_and_block() {
        let msg = build_validator_repair_prompt(
            "config.json",
            Some("server.timeout"),
            "jinrai-splice",
            "L14:9 expected `,` or `}`",
            "{\"timeout\": 30,}",
        );
        assert!(msg.contains("config.json"));
        assert!(msg.contains("server.timeout"));
        assert!(msg.contains("L14:9 expected `,` or `}`"));
        assert!(msg.contains("{\"timeout\": 30,}"));
    }

    #[test]
    fn unwraps_hallucinated_dalle_and_tool_call_json_and_flags_raw_json() {
        let dalle_raw = r#"{
  "action": "dalle.text2im",
  "action_input": "{ \"prompt\": \"A 16-bit pixel art chicken soaring over a twilight cityscape.\" }"
}"#;
        let (p, neg) = extract_json_image_prompt(dalle_raw).expect("unwrap dalle.text2im");
        assert_eq!(
            p,
            "A 16-bit pixel art chicken soaring over a twilight cityscape."
        );
        assert_eq!(neg, None);

        // Also unwrapped when wrapped in ```json or inside a ```prompt card
        let fenced_json = format!("```json\n{dalle_raw}\n```");
        assert_eq!(
            extract_json_image_prompt(&fenced_json).map(|(p, _)| p),
            Some("A 16-bit pixel art chicken soaring over a twilight cityscape.".to_string())
        );
        assert_eq!(
            clean_extracted_prompt_card(dalle_raw),
            "A 16-bit pixel art chicken soaring over a twilight cityscape."
        );

        // OpenAI/Qwen tool-call arguments with negative_prompt
        let openai_tool = r#"{"name": "generate_image", "arguments": {"prompt": "Lantern-lit rainy alley", "negative_prompt": "blurry, watermark"}}"#;
        let (p2, neg2) = extract_json_image_prompt(openai_tool).expect("unwrap tool arguments");
        assert_eq!(p2, "Lantern-lit rainy alley");
        assert_eq!(neg2.as_deref(), Some("blurry, watermark"));

        // Un-unwrappable raw JSON and truncated streaming JSON are detected & never returned
        assert_eq!(extract_json_image_prompt(r#"{"foo": "bar"}"#), None);
        assert!(looks_like_raw_json_blob(r#"{"foo": "bar"}"#));
        assert!(looks_like_raw_json_blob(
            r#"{"action": "dalle.text2im", "action_input": "{ \"prompt\": \"truncated"#
        ));
        assert!(!looks_like_raw_json_blob(
            "A sunlit brass astrolabe on worn oak."
        ));
    }
}
