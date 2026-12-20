//! Phase 18: Real-time streaming degeneration / thinking-ceiling guard and
//! model-family sampling hints for local & cloud LLMs.

/// Default thinking token ceiling (~16,384 estimated tokens ≈ 65,536 chars).
/// Set `ollama.max_thinking_tokens = 0` in `config.toml` to disable the ceiling.
pub const DEFAULT_MAX_THINKING_TOKENS: u32 = 16_384;

#[derive(Debug, Clone, PartialEq)]
pub struct ModelFamilyHint {
    pub family: &'static str,
    pub recommended_temp: f32,
    pub recommended_rep: f32,
    pub note: &'static str,
}

/// Returns recommended sampling defaults for well-known local/open-weight model families.
/// Used purely as guidance in tooltips, warnings, and Auto (`✦`) labels — never forces values
/// behind the user's back.
pub fn model_family_hint(model: &str) -> Option<ModelFamilyHint> {
    let low = model.trim().to_ascii_lowercase();
    if low.is_empty() {
        return None;
    }
    if low.contains("gemma4") || low.contains("gemma-4") || low.contains("gemma_4") {
        return Some(ModelFamilyHint {
            family: "Gemma 4",
            recommended_temp: 1.0,
            recommended_rep: 1.0,
            note: "Gemma 4 works best with Temp 1.0 and Rep 1.0 (high repeat penalty can trap thinking exit tokens).",
        });
    }
    if low.contains("qwen3") || low.contains("qwen-3") {
        return Some(ModelFamilyHint {
            family: "Qwen 3",
            recommended_temp: 0.6,
            recommended_rep: 1.05,
            note: "Qwen 3 reasoning works best around Temp 0.6–0.7 and Rep 1.0–1.05.",
        });
    }
    if low.contains("deepseek-r1") || low.contains("qwq") {
        return Some(ModelFamilyHint {
            family: "DeepSeek-R1 / QwQ",
            recommended_temp: 0.6,
            recommended_rep: 1.0,
            note: "Reasoning models work best around Temp 0.6 and Rep 1.0 (avoid high repeat penalty).",
        });
    }
    if low.contains("qwen2.5") || low.contains("qwen-2.5") {
        return Some(ModelFamilyHint {
            family: "Qwen 2.5",
            recommended_temp: 0.7,
            recommended_rep: 1.05,
            note: "Qwen 2.5 works well around Temp 0.7 and Rep 1.05.",
        });
    }
    if low.contains("llama3") || low.contains("llama-3") || low.contains("llama4") || low.contains("llama-4") {
        return Some(ModelFamilyHint {
            family: "Llama",
            recommended_temp: 0.7,
            recommended_rep: 1.05,
            note: "Llama models work well around Temp 0.6–0.8 and Rep 1.05.",
        });
    }
    if low.contains("mistral") || low.contains("mixtral") || low.contains("ministral") {
        return Some(ModelFamilyHint {
            family: "Mistral",
            recommended_temp: 0.7,
            recommended_rep: 1.05,
            note: "Mistral models work well around Temp 0.7 and Rep 1.05.",
        });
    }
    None
}

/// Returns a gentle warning string when the user's explicit repeat penalty is known to cause
/// thinking-exit or formatting degeneration on the active model family (e.g., `rep >= 1.1` on Gemma 4).
pub fn repeat_penalty_warning(model: &str, repeat_penalty: Option<f32>) -> Option<String> {
    let rep = repeat_penalty?;
    let hint = model_family_hint(model)?;
    if hint.recommended_rep <= 1.01 && rep >= 1.09 {
        return Some(format!(
            "{} recommends Rep {:.2} (current {:.2} can cause thinking loops — press Alt+Shift+R for Auto)",
            hint.family, hint.recommended_rep, rep
        ));
    }
    None
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuardTripReason {
    ThinkingCeiling {
        est_tokens: usize,
        limit_tokens: u32,
    },
    RepetitionLoop {
        in_thinking: bool,
        sample: String,
    },
}

impl GuardTripReason {
    /// Formats a machine-recognizable diagnostic string fed through `diagnose_error` so
    /// the Results error card classifies it cleanly as `ErrorCategory::StreamGuard`.
    pub fn to_error_string(&self) -> String {
        match self {
            Self::ThinkingCeiling {
                est_tokens,
                limit_tokens,
            } => format!(
                "Stream guard stopped runaway thinking: reached ~{est_tokens} tokens (limit {limit_tokens} tok)."
            ),
            Self::RepetitionLoop {
                in_thinking,
                sample,
            } => {
                let where_lbl = if *in_thinking { "thinking" } else { "response" };
                format!(
                    "Stream guard stopped repetition loop in {where_lbl}: repeated \"{sample}\"."
                )
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuardStatus {
    Ok,
    SoftWarn(String),
    HardStop(GuardTripReason),
}

/// Lightweight, allocation-conscious streaming guard that inspects the tail of incoming
/// thinking and content buffers every ~128 bytes to catch runaway repetition loops and
/// thinking-token spirals early.
#[derive(Debug, Clone)]
pub struct StreamGuard {
    max_thinking_tokens: u32,
    last_think_checked_len: usize,
    last_content_checked_len: usize,
    soft_warned_thinking: bool,
}

impl StreamGuard {
    pub fn new(max_thinking_tokens: u32) -> Self {
        Self {
            max_thinking_tokens,
            last_think_checked_len: 0,
            last_content_checked_len: 0,
            soft_warned_thinking: false,
        }
    }

    /// Inspects the accumulated `thinking` stream. Returns `Ok`, `SoftWarn`, or `HardStop`.
    pub fn check_thinking(&mut self, full_thinking: &str) -> GuardStatus {
        let len = full_thinking.len();
        if len.saturating_sub(self.last_think_checked_len) < 128 {
            return GuardStatus::Ok;
        }
        self.last_think_checked_len = len;

        // 1. Check hard repetition loop first (catches spirals within seconds)
        if let Some(sample) = detect_tail_repetition(full_thinking) {
            return GuardStatus::HardStop(GuardTripReason::RepetitionLoop {
                in_thinking: true,
                sample,
            });
        }

        // 2. Check configurable thinking ceiling (est. 4 chars/token)
        if self.max_thinking_tokens > 0 {
            let est_tokens = len / 4;
            let limit = self.max_thinking_tokens as usize;
            if est_tokens >= limit {
                return GuardStatus::HardStop(GuardTripReason::ThinkingCeiling {
                    est_tokens,
                    limit_tokens: self.max_thinking_tokens,
                });
            }
            if !self.soft_warned_thinking && est_tokens >= (limit / 2) {
                self.soft_warned_thinking = true;
                return GuardStatus::SoftWarn(format!(
                    "Long thinking (~{}k / {}k tok) — press Esc to stop early",
                    est_tokens / 1000,
                    limit / 1000
                ));
            }
        }
        GuardStatus::Ok
    }

    /// Inspects the accumulated `content` stream for degeneration loops.
    pub fn check_content(&mut self, full_content: &str) -> GuardStatus {
        let len = full_content.len();
        if len.saturating_sub(self.last_content_checked_len) < 160 {
            return GuardStatus::Ok;
        }
        self.last_content_checked_len = len;

        if let Some(sample) = detect_tail_repetition(full_content) {
            return GuardStatus::HardStop(GuardTripReason::RepetitionLoop {
                in_thinking: false,
                sample,
            });
        }
        GuardStatus::Ok
    }
}

/// Detects genuine degeneration loops in the tail of a stream while avoiding false positives on
/// Markdown tables (`|---|---|`), code indentation, numeric rows, or normal prose.
pub fn detect_tail_repetition(text: &str) -> Option<String> {
    if text.len() < 120 {
        return None;
    }
    // Slice cleanly on a UTF-8 char boundary over the last ~2,400 bytes
    let start = floor_char_boundary(text, text.len().saturating_sub(2400));
    let tail = &text[start..];

    // Skip if tail is predominantly a Markdown table divider or pure punctuation/digits
    if is_structured_data_tail(tail) {
        return None;
    }

    // Check 1: Consecutive short-token / n-gram stutter (1..=6 words repeated >= need_reps times in a row)
    // Scans anywhere in the recent tail so a trailing word like `(Proceeding).*` after a stutter
    // cannot mask `Final Final Final Final Final Final Final Final`!
    let words: Vec<&str> = tail
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| matches!(c, '*' | '_' | '`' | '(' | ')' | '[' | ']' | '.' | ',' | ':' | ';')))
        .filter(|w| !w.is_empty() && w.chars().any(|c| c.is_alphabetic()))
        .collect();
    if words.len() >= 10 {
        let recent = &words[words.len().saturating_sub(140)..];
        for n in 1..=6usize {
            let need_reps = if n == 1 { 8 } else { 5 };
            if recent.len() < n * need_reps {
                continue;
            }
            let mut i = 0usize;
            while i + n * need_reps <= recent.len() {
                let pat = &recent[i..i + n];
                if n == 1 && pat[0].len() < 2 {
                    i += 1;
                    continue;
                }
                let mut reps = 1usize;
                let mut pos = i + n;
                while pos + n <= recent.len()
                    && recent[pos..pos + n]
                        .iter()
                        .zip(pat.iter())
                        .all(|(a, b)| a.eq_ignore_ascii_case(b))
                {
                    reps += 1;
                    pos += n;
                }
                if reps >= need_reps {
                    return Some(pat.join(" "));
                }
                i += 1;
            }
        }
    }

    // Check 2: Longer phrase/paragraph cycle (48..=180 char chunk repeated >= 3 times consecutively or >= 4 times in tail)
    let compact: String = tail.split_whitespace().collect::<Vec<_>>().join(" ");
    let c_bytes = compact.as_bytes();
    if c_bytes.len() >= 220 {
        // Test candidate period lengths from 32 to 220 bytes ending at the tail
        for period in (32..=220usize).step_by(2) {
            if c_bytes.len() < period * 3 {
                continue;
            }
            let s3 = c_bytes.len() - period;
            let s2 = s3 - period;
            let s1 = s2 - period;
            if c_bytes[s3..] == c_bytes[s2..s3] && c_bytes[s2..s3] == c_bytes[s1..s2] {
                let sample_start = floor_char_boundary(&compact, s3);
                let sample_end = floor_char_boundary(&compact, (sample_start + 56).min(compact.len()));
                let sample = compact[sample_start..sample_end].trim();
                if sample.chars().any(|c| c.is_alphabetic()) {
                    return Some(sample.to_string());
                }
            }
        }
    }

    None
}

fn floor_char_boundary(s: &str, mut idx: usize) -> usize {
    if idx >= s.len() {
        return s.len();
    }
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn is_structured_data_tail(tail: &str) -> bool {
    let lines: Vec<&str> = tail.lines().rev().take(8).collect();
    if lines.is_empty() {
        return false;
    }
    let table_or_csv_lines = lines
        .iter()
        .filter(|l| {
            let t = l.trim();
            (t.starts_with('|') && t.ends_with('|'))
                || (t.matches(',').count() >= 4 && !t.contains("  "))
        })
        .count();
    table_or_csv_lines >= 5
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_real_gemma4_thinking_collapse_and_proceeding_spiral() {
        let mut guard = StreamGuard::new(DEFAULT_MAX_THINKING_TOKENS);
        let collapse = concat!(
            "1. Analyze request. Tropical frog on touring motorcycle.\n\n",
            "*Proceeding.* (Proceeding).*\n\n",
            "*Final Final Final Final Final Final Final Final Final Final Final Final* (Proceeding).*\n"
        );
        match guard.check_thinking(collapse) {
            GuardStatus::HardStop(GuardTripReason::RepetitionLoop {
                in_thinking: true,
                sample,
            }) => {
                assert!(sample.to_ascii_lowercase().contains("final"), "got {sample}");
            }
            other => panic!("expected RepetitionLoop HardStop, got {other:?}"),
        }

        let mut guard2 = StreamGuard::new(DEFAULT_MAX_THINKING_TOKENS);
        let proceeding_loop = "Drafting thoughts carefully. ".to_string()
            + &"*Proceeding.* (Proceeding).* ".repeat(10);
        assert!(matches!(
            guard2.check_thinking(&proceeding_loop),
            GuardStatus::HardStop(GuardTripReason::RepetitionLoop {
                in_thinking: true,
                ..
            })
        ));
    }

    #[test]
    fn enforces_soft_warn_at_half_and_hard_stop_at_16k_thinking_ceiling() {
        let mut guard = StreamGuard::new(16_384);
        // Unique non-repeating prose paragraphs totaling ~9k tokens (36,000 chars) -> SoftWarn
        let mut buf = String::new();
        for i in 0..700 {
            buf.push_str(&format!(
                "Paragraph {i}: exploring lighting composition angle {a} and palette tone {b}.\n",
                a = i * 7 + 3,
                b = i * 13 + 5
            ));
        }
        assert!(matches!(guard.check_thinking(&buf), GuardStatus::SoftWarn(_)));
        // Push past 16,384 tokens (~66,000 chars) -> HardStop ThinkingCeiling
        for i in 700..1500 {
            buf.push_str(&format!(
                "Paragraph {i}: exploring lighting composition angle {a} and palette tone {b}.\n",
                a = i * 7 + 3,
                b = i * 13 + 5
            ));
        }
        assert!(matches!(
            guard.check_thinking(&buf),
            GuardStatus::HardStop(GuardTripReason::ThinkingCeiling {
                limit_tokens: 16_384,
                ..
            })
        ));
    }

    #[test]
    fn avoids_false_positives_on_markdown_tables_and_csv_rows() {
        let mut table = String::from("| Month | Channel | Orders | Revenue |\n|---|---|---|---|\n");
        for m in 1..=20 {
            table.push_str(&format!("| 2026-{m:02} | DTC Subscription | 100 | $2000 |\n"));
        }
        assert_eq!(detect_tail_repetition(&table), None);

        let mut csv = String::from("a,b,c,d,e\n");
        for i in 1..=20 {
            csv.push_str(&format!("row{i},same,same,same,same\n"));
        }
        assert_eq!(detect_tail_repetition(&csv), None);
    }

    #[test]
    fn family_hints_and_gemma4_repeat_penalty_warning_work() {
        let hint = model_family_hint("gemma4-26b-a4b-uncensored-balanced:IQ4_XS").unwrap();
        assert_eq!(hint.family, "Gemma 4");
        assert_eq!(hint.recommended_rep, 1.0);
        assert!(repeat_penalty_warning("gemma4-26b-a4b:IQ4_XS", Some(1.15)).is_some());
        assert!(repeat_penalty_warning("gemma4-26b-a4b:IQ4_XS", Some(1.0)).is_none());
        assert!(repeat_penalty_warning("qwen3:32b", Some(1.15)).is_none());
    }
}
