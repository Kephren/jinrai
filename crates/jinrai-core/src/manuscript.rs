use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};

use crate::lexicon::LexiconRegister;
use crate::ollama::ChatMessage;
use crate::workspace::{list_workspace_files, write_workspace_file};

const STOP_WORDS: &[&str] = &[
    "the", "and", "that", "have", "for", "not", "with", "you", "this", "but", "his", "from",
    "they", "say", "her", "she", "will", "one", "all", "would", "there", "their", "what", "out",
    "about", "who", "get", "which", "when", "make", "can", "like", "time", "just", "him", "know",
    "take", "into", "year", "your", "some", "could", "them", "see", "other", "than", "then", "now",
    "look", "only", "come", "its", "over", "also", "back", "after", "use", "two", "how", "our",
    "way", "even", "new", "want", "because", "any", "these", "give", "most", "were", "was", "been",
    "are", "had", "has", "did", "does", "done", "still", "very", "much", "more", "down", "upon",
    "through", "before", "where", "while", "around", "again", "under", "between", "every", "never",
    "always", "something", "nothing", "everything", "without", "across", "behind", "toward",
    "towards", "against", "inside", "outside", "above", "below", "along", "until", "since",
];

const FILTER_WORDS: &[&str] = &[
    "felt", "feel", "feels", "feeling", "seemed", "seem", "seems", "saw", "seen", "heard",
    "noticed", "notice", "realized", "realize", "wondered", "wonder", "knew", "thought", "decided",
    "watched", "smelled", "tasted", "appeared",
];

const NON_ADVERB_LY: &[&str] = &[
    "only", "early", "family", "belly", "reply", "rally", "lonely", "holy", "daily", "friendly",
    "lovely", "likely", "unlikely", "ugly", "silly", "chilly", "hilly", "jelly", "folly", "tally",
    "alley", "valley", "fly", "ply", "rely", "apply", "supply", "imply", "comply", "july", "italy",
    "assembly", "butterfly", "firefly", "elderly", "orderly", "costly", "deadly", "ghostly",
    "heavenly", "earthly", "worldly", "monthly", "weekly", "yearly", "hourly", "timely",
];

#[derive(Debug, Clone)]
pub struct ManuscriptChapterInfo {
    pub rel_path: String,
    pub words: usize,
}

#[derive(Debug, Clone)]
pub struct ManuscriptStats {
    pub is_structured: bool,
    pub chapter_count: usize,
    pub doc_count: usize,
    pub total_words: usize,
    pub chapter_words: usize,
    pub bible_files: usize,
    pub has_style_guide: bool,
    pub has_summaries: bool,
    pub chapters: Vec<ManuscriptChapterInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProseEcho {
    pub word: String,
    pub count: usize,
    pub first_line: usize,
    pub last_line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProseFlag {
    pub word: String,
    pub count: usize,
    pub sample_lines: Vec<usize>,
}

#[derive(Debug, Clone)]
pub struct ProseReport {
    pub word_count: usize,
    pub sentence_count: usize,
    pub avg_sentence_words: f32,
    pub longest_sentence_words: usize,
    pub dialogue_pct: u32,
    pub monotony_runs: usize,
    pub echoes: Vec<ProseEcho>,
    pub filter_words: Vec<ProseFlag>,
    pub weak_adverbs: Vec<ProseFlag>,
    pub banned_hits: Vec<ProseFlag>,
}

impl ProseReport {
    pub fn format_markdown(&self, doc_label: &str) -> String {
        let mut out = format!("### Prose Radar — `{doc_label}`\n\n");
        out.push_str(&format!(
            "- **Length:** {} words across {} sentences (avg **{:.1}** words/sentence, longest **{}**)\n",
            self.word_count, self.sentence_count, self.avg_sentence_words, self.longest_sentence_words
        ));
        out.push_str(&format!(
            "- **Dialogue ratio:** ~{}% • **Flat-cadence runs (4+ similar-length sentences):** {}\n",
            self.dialogue_pct, self.monotony_runs
        ));

        if !self.banned_hits.is_empty() {
            out.push_str("\n#### Style-Guide Avoid / Banned Words\n");
            for b in self.banned_hits.iter().take(12) {
                let lines = b
                    .sample_lines
                    .iter()
                    .map(|l| format!("L{l}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                out.push_str(&format!("- **`{}`** ×{} ({lines})\n", b.word, b.count));
            }
        }

        if !self.echoes.is_empty() {
            out.push_str("\n#### Word Echoes *(3+ repeats within ~90 words)*\n");
            for e in self.echoes.iter().take(12) {
                out.push_str(&format!(
                    "- **`{}`** ×{} (lines {}–{}) — *press `{}G` + `K` in Vim for synonyms*\n",
                    e.word, e.count, e.first_line, e.last_line, e.first_line
                ));
            }
        } else {
            out.push_str("\n#### Word Echoes\n- None detected—clean lexical variety.\n");
        }

        if !self.filter_words.is_empty() {
            let items: Vec<String> = self
                .filter_words
                .iter()
                .take(10)
                .map(|f| {
                    let ls = f
                        .sample_lines
                        .iter()
                        .take(3)
                        .map(|l| format!("L{l}"))
                        .collect::<Vec<_>>()
                        .join(",");
                    format!("`{}` ×{} ({ls})", f.word, f.count)
                })
                .collect();
            out.push_str(&format!("\n#### Filter / Distancing Verbs\n- {}\n", items.join(" • ")));
        }

        if !self.weak_adverbs.is_empty() {
            let items: Vec<String> = self
                .weak_adverbs
                .iter()
                .take(10)
                .map(|f| format!("`{}` ×{}", f.word, f.count))
                .collect();
            out.push_str(&format!("\n#### Frequent `-ly` Adverbs\n- {}\n", items.join(" • ")));
        }
        out
    }
}

#[derive(Debug, Clone)]
pub struct ManuscriptContextPack {
    /// KV-cache-friendly stable prefix (`style-guide` + `summaries`) — stays identical across turns!
    pub stable_prefix: String,
    /// Dynamic scene-matched `bible/` entries + active chapter text.
    pub scene_context: String,
    pub est_tokens: usize,
    pub matched_bible_entries: Vec<String>,
    pub included_style_guide: bool,
    pub included_summaries: bool,
}

impl ManuscriptContextPack {
    pub fn combined_system_message(&self) -> String {
        let mut s = String::new();
        if !self.stable_prefix.is_empty() {
            s.push_str(&self.stable_prefix);
        }
        if !self.scene_context.is_empty() {
            if !s.is_empty() {
                s.push_str("\n\n");
            }
            s.push_str(&self.scene_context);
        }
        s
    }
}

#[derive(Debug, Clone)]
pub struct ContinuityHit {
    pub rel_path: String,
    pub line_no: usize,
    pub snippet: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectScaffoldKind {
    Novel,
    ShortStory,
    BusinessPlan,
}

impl ProjectScaffoldKind {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "novel" | "book" | "manuscript" => Some(Self::Novel),
            "story" | "short" | "short-story" | "shortstory" => Some(Self::ShortStory),
            "business" | "biz" | "plan" | "business-plan" | "startup" => Some(Self::BusinessPlan),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Novel => "Novel / Manuscript",
            Self::ShortStory => "Short Story",
            Self::BusinessPlan => "Business Plan",
        }
    }

    pub fn default_open_file(self) -> &'static str {
        match self {
            Self::Novel => "chapters/01-opening.md",
            Self::ShortStory => "draft.md",
            Self::BusinessPlan => "01-executive-summary.md",
        }
    }
}

/// Returns true if the workspace has a structured project layout
/// (Novel: `bible/`/`chapters/`/`outline/`, Short Story: `style-guide.md`/`premise.md`,
/// or Business Plan: `assumptions.yaml`/`01-executive-summary.md`).
pub fn is_manuscript_workspace(workspace_dir: &Path) -> bool {
    workspace_dir.join("bible").is_dir()
        || workspace_dir.join("chapters").is_dir()
        || workspace_dir.join("outline").is_dir()
        || workspace_dir.join("style-guide.md").is_file()
        || workspace_dir.join("premise.md").is_file()
        || workspace_dir.join("assumptions.yaml").is_file()
        || workspace_dir.join("01-executive-summary.md").is_file()
}

/// Natural numeric sort key so `02-harbor.md` precedes `10-finale.md`.
fn natural_sort_key(s: &str) -> Vec<(u8, u64, String)> {
    let mut out = Vec::new();
    let mut chars = s.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_ascii_digit() {
            let mut num = 0u64;
            while let Some(&d) = chars.peek() {
                if let Some(dig) = d.to_digit(10) {
                    num = num.saturating_mul(10).saturating_add(u64::from(dig));
                    chars.next();
                } else {
                    break;
                }
            }
            out.push((0, num, String::new()));
        } else {
            let mut txt = String::new();
            while let Some(&ch) = chars.peek() {
                if ch.is_ascii_digit() {
                    break;
                }
                txt.push(ch.to_ascii_lowercase());
                chars.next();
            }
            out.push((1, 0, txt));
        }
    }
    out
}

/// Scaffolds a clean, Git-friendly plain-Markdown novel/long-form workspace without overwriting existing files.
pub fn scaffold_manuscript_workspace(workspace_dir: &Path) -> Result<Vec<String>> {
    let templates: &[(&str, &str)] = &[
        (
            "bible/style-guide.md",
            "# Style Guide\n\n\
             - **POV:** Third-person limited\n\
             - **Tense:** Past tense\n\
             - **Register:** Prose\n\
             - **Voice:** Grounded, sensory, concrete imagery; crisp dialogue pacing.\n\n\
             ## Avoid / Banned Words\n\
             - delve\n\
             - tapestry\n\
             - palpable\n\
             - suddenly\n",
        ),
        (
            "bible/characters.md",
            "# Characters\n\n\
             ## Protagonist\n\
             - **Role:** Lead character\n\
             - **Voice & Quirks:** Direct, observant, distrusts easy answers.\n\
             - **Arc:** Learns what to protect vs what to let go.\n",
        ),
        (
            "bible/world.md",
            "# World & Setting\n\n\
             ## Primary Setting\n\
             Key locations, atmosphere, rules, and timeline anchors.\n",
        ),
        (
            "bible/glossary.md",
            "# Project Glossary\n\n\
             - **Example Term**: Custom terms defined here automatically pin to the top of Jinrai's `K` / `Alt+L` Lexicon popover.\n",
        ),
        (
            "outline/plot.md",
            "# Plot Outline\n\n\
             ## Act I\n\
             - Opening image & inciting incident.\n\n\
             ## Act II\n\
             - Rising complications & midpoint turn.\n\n\
             ## Act III\n\
             - Climax & resolution.\n",
        ),
        (
            "outline/summaries.md",
            "# Chapter Summaries\n\n\
             *Run `/summarize` on any active chapter to append or refresh its continuity summary here.*\n",
        ),
        (
            "chapters/01-opening.md",
            "# Chapter 1 — Opening\n\n\
             Begin your scene here.\n",
        ),
    ];

    let mut created = Vec::new();
    for (rel, body) in templates {
        let target = workspace_dir.join(rel);
        if !target.exists() {
            write_workspace_file(workspace_dir, rel, body, false)?;
            created.push((*rel).to_string());
        }
    }
    Ok(created)
}

/// Scaffolds a Novel, Short Story, or Business Plan workspace without overwriting existing files.
pub fn scaffold_project_workspace(
    workspace_dir: &Path,
    kind: ProjectScaffoldKind,
) -> Result<Vec<String>> {
    if kind == ProjectScaffoldKind::Novel {
        return scaffold_manuscript_workspace(workspace_dir);
    }
    let templates: &[(&str, &str)] = match kind {
        ProjectScaffoldKind::Novel => unreachable!(),
        ProjectScaffoldKind::ShortStory => &[
            (
                "style-guide.md",
                "# Short Story Style Guide\n\n\
                 - **POV:** Close third-person\n\
                 - **Tense:** Past tense\n\
                 - **Register:** Prose\n\
                 - **Target words:** 3500\n\
                 - **Tone:** Tight, evocative, every scene earns its keep.\n\n\
                 ## Avoid / Banned Words\n\
                 - suddenly\n\
                 - delve\n\
                 - palpable\n",
            ),
            (
                "premise.md",
                "# Premise & Theme\n\n\
                 - **Logline:** One sentence hooking protagonist, tension, and stakes.\n\
                 - **Central Question:** What changes by the final line?\n\
                 - **Setting & Mood:** Place, time, and sensory anchor.\n",
            ),
            (
                "characters.md",
                "# Characters\n\n\
                 ## Lead\n\
                 - **Want:** Immediate concrete goal.\n\
                 - **Friction:** Internal flaw or external obstacle.\n\
                 - **Voice:** Speech cadence and tell.\n",
            ),
            (
                "beats.md",
                "# Scene Beats\n\n\
                 1. **Opening Hook** — Establish voice, place, and disturbance.\n\
                 2. **Escalation** — First choice creates sharper complication.\n\
                 3. **Turn / Climax** — Irreversible decision.\n\
                 4. **Resonant Ending** — Echo opening image in a new light.\n",
            ),
            (
                "draft.md",
                "# Untitled Short Story\n\n\
                 Begin on the first beat.\n",
            ),
        ],
        ProjectScaffoldKind::BusinessPlan => &[
            (
                "01-executive-summary.md",
                "# Executive Summary\n\n\
                 - **Company / Initiative:**\n\
                 - **Problem:** What costly pain exists today?\n\
                 - **Solution:** How we solve it 10x better.\n\
                 - **Target Customer (ICP):**\n\
                 - **Business Model & Ask:**\n",
            ),
            (
                "02-market-icp.md",
                "# Market & Ideal Customer Profile\n\n\
                 ## Target Segments\n\
                 - Primary buyer, budget owner, and trigger events.\n\n\
                 ## Competitive Landscape\n\
                 | Alternative | Strength | Gap We Exploit |\n\
                 | --- | --- | --- |\n\
                 | Status quo | Familiar | Slow / manual |\n",
            ),
            (
                "03-product-moat.md",
                "# Product & Defensibility\n\n\
                 - **Core Workflow:**\n\
                 - **Technical / Distribution Moat:**\n\
                 - **90-Day Milestones:**\n",
            ),
            (
                "04-go-to-market.md",
                "# Go-To-Market & Pricing\n\n\
                 - **Acquisition Channels:**\n\
                 - **Pricing Tiers:**\n\
                 - **Key Conversion Metrics:**\n",
            ),
            (
                "05-financials.csv",
                "month,new_customers,churned_customers,active_customers,arpu_usd,mrr_usd,operating_cost_usd,net_cashflow_usd\n\
                 2026-01,5,0,5,99,495,2500,-2005\n\
                 2026-02,8,0,13,99,1287,2500,-1213\n\
                 2026-03,12,1,24,99,2376,2800,-424\n",
            ),
            (
                "assumptions.yaml",
                "# Core Business Assumptions (pinned automatically in Context Pack)\n\
                 currency: USD\n\
                 pricing:\n\
                   starter_monthly: 49\n\
                   pro_monthly: 99\n\
                   team_monthly: 299\n\
                 unit_economics:\n\
                   target_cac: 180\n\
                   monthly_churn_pct: 3.5\n\
                   gross_margin_pct: 82\n",
            ),
            (
                "glossary.md",
                "# Business & Domain Glossary\n\n\
                 - **ICP**: Ideal Customer Profile — the buyer segment with highest conversion and retention.\n\
                 - **MRR**: Monthly Recurring Revenue.\n",
            ),
        ],
    };

    let mut created = Vec::new();
    for (rel, body) in templates {
        let target = workspace_dir.join(rel);
        if !target.exists() {
            write_workspace_file(workspace_dir, rel, body, false)?;
            created.push((*rel).to_string());
        }
    }
    Ok(created)
}

/// Parses an optional `Target words: 3500` (or `Word target: 4000`) goal from `style-guide.md`.
pub fn parse_style_guide_target_words(style_guide: &str) -> Option<usize> {
    for line in style_guide.lines() {
        let clean = line.replace('*', "").replace('`', "");
        let lower = clean.to_ascii_lowercase();
        if let Some(pos) = lower
            .find("target words:")
            .or_else(|| lower.find("word target:"))
            .or_else(|| lower.find("word goal:"))
        {
            let rest = &clean[pos..];
            if let Some((_, val)) = rest.split_once(':') {
                let digits: String = val
                    .trim()
                    .chars()
                    .take_while(|c| c.is_ascii_digit() || *c == ',' || *c == '_')
                    .filter(|c| c.is_ascii_digit())
                    .collect();
                if let Ok(n) = digits.parse::<usize>()
                    && n > 0
                {
                    return Some(n);
                }
            }
        }
    }
    None
}

/// Estimates reading time in minutes at ~250 words per minute.
pub fn estimate_reading_minutes(words: usize) -> usize {
    if words == 0 {
        0
    } else {
        ((words + 124) / 250).max(1)
    }
}

/// Computes instant zero-token manuscript statistics across the attached workspace.
pub fn analyze_manuscript(workspace_dir: &Path) -> ManuscriptStats {
    let files = list_workspace_files(workspace_dir, 500).unwrap_or_default();
    let mut chapters = Vec::new();
    let mut total_words = 0usize;
    let mut chapter_words = 0usize;
    let mut bible_files = 0usize;
    let mut has_style_guide = false;
    let mut has_summaries = false;

    for f in &files {
        let rel = f.rel.replace('\\', "/");
        if rel == "manuscript-export.md" {
            continue;
        }
        let words = std::fs::read_to_string(workspace_dir.join(&f.rel))
            .map(|c| c.split_whitespace().count())
            .unwrap_or(0);
        total_words += words;

        if rel.starts_with("chapters/") {
            chapter_words += words;
            chapters.push(ManuscriptChapterInfo {
                rel_path: rel,
                words,
            });
        } else if rel.starts_with("bible/") {
            bible_files += 1;
            if rel.eq_ignore_ascii_case("bible/style-guide.md") {
                has_style_guide = true;
            }
        } else if rel.eq_ignore_ascii_case("style-guide.md") {
            has_style_guide = true;
        } else if rel.eq_ignore_ascii_case("outline/summaries.md")
            || rel.eq_ignore_ascii_case("summaries.md")
        {
            has_summaries = true;
        }
    }

    chapters.sort_by(|a, b| natural_sort_key(&a.rel_path).cmp(&natural_sort_key(&b.rel_path)));
    let is_structured = is_manuscript_workspace(workspace_dir);

    ManuscriptStats {
        is_structured,
        chapter_count: chapters.len(),
        doc_count: files.len(),
        total_words,
        chapter_words,
        bible_files,
        has_style_guide,
        has_summaries,
        chapters,
    }
}

/// Reads `bible/style-guide.md` (or root `style-guide.md`) if present.
pub fn read_style_guide(workspace_dir: &Path) -> Option<String> {
    for rel in ["bible/style-guide.md", "style-guide.md"] {
        let p = workspace_dir.join(rel);
        if let Ok(txt) = std::fs::read_to_string(&p)
            && !txt.trim().is_empty()
        {
            return Some(txt);
        }
    }
    None
}

/// Reads `Register: <Prose|Ideation|Literary|Technical>` from `style-guide.md` if specified.
pub fn detect_style_guide_register(workspace_dir: &Path) -> Option<LexiconRegister> {
    let txt = read_style_guide(workspace_dir)?;
    for line in txt.lines() {
        let low = line.to_lowercase();
        if low.contains("register") {
            if low.contains("literary") || low.contains("archaic") || low.contains("poetic") {
                return Some(LexiconRegister::Literary);
            }
            if low.contains("technical") {
                return Some(LexiconRegister::Technical);
            }
            if low.contains("ideation") {
                return Some(LexiconRegister::Ideation);
            }
            if low.contains("prose") {
                return Some(LexiconRegister::Prose);
            }
        }
    }
    None
}

/// Extracts custom banned/avoid words from `## Avoid` / `## Banned Words` in `style-guide.md`.
pub fn parse_style_guide_banned_words(style_guide: &str) -> Vec<String> {
    let mut in_section = false;
    let mut out = Vec::new();
    for line in style_guide.lines() {
        let t = line.trim();
        if t.starts_with('#') {
            let low = t.to_lowercase();
            in_section = low.contains("avoid") || low.contains("banned") || low.contains("cliche");
            continue;
        }
        if !in_section {
            continue;
        }
        let cleaned = t
            .trim_start_matches(['-', '*', '•'])
            .trim()
            .trim_matches(['`', '"', '\''])
            .trim();
        if cleaned.is_empty() {
            continue;
        }
        // Support comma-separated lists or single bulleted words
        for part in cleaned.split(',') {
            let w = part.trim().trim_matches(['`', '"', '\'']).to_lowercase();
            if w.len() >= 2 && w.chars().all(|c| c.is_alphabetic() || c == '-' || c == ' ') {
                out.push(w);
            }
        }
    }
    out
}

/// Pure-Rust zero-token Prose Radar: word echoes, filter words, `-ly` adverbs, dialogue %,
/// sentence pacing monotony, and `style-guide.md` banned words.
pub fn analyze_prose(text: &str, banned_words: &[String]) -> ProseReport {
    let stop_set: HashSet<&str> = STOP_WORDS.iter().copied().collect();
    let filter_set: HashSet<&str> = FILTER_WORDS.iter().copied().collect();
    let non_adv_set: HashSet<&str> = NON_ADVERB_LY.iter().copied().collect();
    let banned_set: HashSet<String> = banned_words.iter().map(|s| s.to_lowercase()).collect();

    // Tokenize with line numbers
    let mut tokens: Vec<(String, usize)> = Vec::new();
    let mut filter_map: HashMap<String, (usize, Vec<usize>)> = HashMap::new();
    let mut adverb_map: HashMap<String, (usize, Vec<usize>)> = HashMap::new();
    let mut banned_map: HashMap<String, (usize, Vec<usize>)> = HashMap::new();

    let mut dialogue_words = 0usize;
    let mut in_quotes = false;

    for (line_idx, line) in text.lines().enumerate() {
        let line_no = line_idx + 1;
        let trimmed = line.trim();
        // Skip Markdown headings and code fences from prose echo noise
        if trimmed.starts_with('#') || trimmed.starts_with("```") {
            continue;
        }
        for raw in trimmed.split_whitespace() {
            let starts_q = raw.starts_with('"') || raw.starts_with('“');
            let ends_q = raw.ends_with('"') || raw.ends_with('”');
            if starts_q {
                in_quotes = true;
            }
            let w = raw
                .trim_matches(|c: char| !c.is_alphabetic() && c != '-' && c != '\'')
                .to_lowercase();
            if !w.is_empty() {
                if in_quotes {
                    dialogue_words += 1;
                }
                tokens.push((w.clone(), line_no));
                if filter_set.contains(w.as_str()) {
                    let e = filter_map.entry(w.clone()).or_insert((0, Vec::new()));
                    e.0 += 1;
                    if e.1.len() < 5 && !e.1.contains(&line_no) {
                        e.1.push(line_no);
                    }
                }
                if w.len() >= 5 && w.ends_with("ly") && !non_adv_set.contains(w.as_str()) {
                    let e = adverb_map.entry(w.clone()).or_insert((0, Vec::new()));
                    e.0 += 1;
                    if e.1.len() < 5 && !e.1.contains(&line_no) {
                        e.1.push(line_no);
                    }
                }
                if banned_set.contains(&w) {
                    let e = banned_map.entry(w.clone()).or_insert((0, Vec::new()));
                    e.0 += 1;
                    if e.1.len() < 6 && !e.1.contains(&line_no) {
                        e.1.push(line_no);
                    }
                }
            }
            if ends_q {
                in_quotes = false;
            }
        }
    }

    let word_count = tokens.len();

    // Sliding 90-word window echo detection (content words >= 4 chars repeated >= 3 times)
    const WINDOW: usize = 90;
    let mut best_echo: HashMap<String, ProseEcho> = HashMap::new();
    let mut positions: HashMap<&str, Vec<(usize, usize)>> = HashMap::new(); // word -> [(tok_idx, line)]
    for (idx, (w, line_no)) in tokens.iter().enumerate() {
        if w.len() < 4 || stop_set.contains(w.as_str()) {
            continue;
        }
        let list = positions.entry(w.as_str()).or_default();
        list.push((idx, *line_no));
        // Trim entries older than WINDOW tokens
        while list.first().map(|(ti, _)| idx - *ti > WINDOW).unwrap_or(false) {
            list.remove(0);
        }
        if list.len() >= 3 {
            let first_line = list.first().map(|(_, l)| *l).unwrap_or(*line_no);
            let count = list.len();
            let entry = best_echo.entry(w.clone()).or_insert(ProseEcho {
                word: w.clone(),
                count,
                first_line,
                last_line: *line_no,
            });
            if count > entry.count {
                entry.count = count;
                entry.first_line = first_line;
                entry.last_line = *line_no;
            }
        }
    }
    let mut echoes: Vec<ProseEcho> = best_echo.into_values().collect();
    echoes.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.first_line.cmp(&b.first_line)));

    // Sentence length & cadence monotony (4+ consecutive sentences within +/- 2 words)
    let mut sent_lens: Vec<usize> = Vec::new();
    let mut cur_len = 0usize;
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') || t.starts_with("```") {
            if cur_len > 0 {
                sent_lens.push(cur_len);
                cur_len = 0;
            }
            continue;
        }
        for tok in t.split_whitespace() {
            cur_len += 1;
            let trimmed = tok.trim_end_matches(['"', '”', '\'', ')', ']']);
            if trimmed.ends_with('.') || trimmed.ends_with('!') || trimmed.ends_with('?') {
                sent_lens.push(cur_len);
                cur_len = 0;
            }
        }
    }
    if cur_len > 0 {
        sent_lens.push(cur_len);
    }

    let sentence_count = sent_lens.len();
    let longest_sentence_words = sent_lens.iter().copied().max().unwrap_or(0);
    let avg_sentence_words = if sentence_count > 0 {
        sent_lens.iter().sum::<usize>() as f32 / sentence_count as f32
    } else {
        0.0
    };

    let mut monotony_runs = 0usize;
    let mut run = 1usize;
    for w in sent_lens.windows(2) {
        if w[0].abs_diff(w[1]) <= 2 && w[0] >= 5 {
            run += 1;
            if run == 4 {
                monotony_runs += 1;
            }
        } else {
            run = 1;
        }
    }

    let dialogue_pct = if word_count > 0 {
        ((dialogue_words as f32 / word_count as f32) * 100.0).round() as u32
    } else {
        0
    };

    let to_sorted_flags = |m: HashMap<String, (usize, Vec<usize>)>| -> Vec<ProseFlag> {
        let mut v: Vec<ProseFlag> = m
            .into_iter()
            .map(|(word, (count, sample_lines))| ProseFlag {
                word,
                count,
                sample_lines,
            })
            .collect();
        v.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.word.cmp(&b.word)));
        v
    };

    ProseReport {
        word_count,
        sentence_count,
        avg_sentence_words,
        longest_sentence_words,
        dialogue_pct,
        monotony_runs,
        echoes,
        filter_words: to_sorted_flags(filter_map),
        weak_adverbs: to_sorted_flags(adverb_map),
        banned_hits: to_sorted_flags(banned_map),
    }
}

/// Splits a `bible/*.md` file into `(section_title, section_body)` blocks by `## ` / `### ` headings
/// or `- **Name**: ...` bullets so ONLY scene-relevant entities are injected into the Context Pack.
fn extract_bible_sections(content: &str) -> Vec<(String, String)> {
    let mut sections: Vec<(String, String)> = Vec::new();
    let mut cur_title: Option<String> = None;
    let mut cur_lines: Vec<String> = Vec::new();

    for line in content.lines() {
        let t = line.trim();
        if let Some(h) = t.strip_prefix("### ").or_else(|| t.strip_prefix("## ")) {
            if let Some(prev_title) = cur_title.take() {
                let body = cur_lines.join("\n").trim().to_string();
                if !body.is_empty() {
                    sections.push((prev_title, body));
                }
                cur_lines.clear();
            }
            cur_title = Some(h.trim().to_string());
        } else if cur_title.is_none() {
            let stripped = t.trim_start_matches(['-', '*', '•']).trim();
            if let Some(rest) = stripped.strip_prefix("**")
                && let Some(end_b) = rest.find("**")
            {
                let name = rest[..end_b].trim().trim_end_matches(':').to_string();
                if name.len() >= 2 {
                    sections.push((name, t.to_string()));
                }
            }
        } else {
            cur_lines.push(line.to_string());
        }
    }
    if let Some(prev_title) = cur_title {
        let body = cur_lines.join("\n").trim().to_string();
        if !body.is_empty() {
            sections.push((prev_title, body));
        }
    }
    sections
}

fn truncate_chars_budget(s: &str, max_chars: usize) -> String {
    if s.len() <= max_chars {
        return s.to_string();
    }
    let mut cut = max_chars;
    while cut > 0 && !s.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{}\n…[trimmed to fit local context budget]", &s[..cut])
}

/// Builds a surgical, KV-cache-friendly Context Pack for novel/long-form projects.
/// Stable prefix (`style-guide.md` + `outline/summaries.md`) comes FIRST so Ollama reuses KV cache
/// across turns on the same chapter; scene-matched `bible/` entries + active doc follow!
pub fn build_manuscript_context_pack(
    workspace_dir: &Path,
    active_doc_rel: Option<&str>,
    active_doc_content: &str,
    user_prompt: &str,
    max_pack_tokens: usize,
) -> Option<ManuscriptContextPack> {
    if !is_manuscript_workspace(workspace_dir) {
        return None;
    }

    let total_char_budget = (max_pack_tokens.clamp(2000, 14_000)) * 4;
    let mut stable = String::new();
    let mut included_style_guide = false;
    let mut included_summaries = false;

    // 1. Style guide (stable across whole book)
    if let Some(sg) = read_style_guide(workspace_dir) {
        let trimmed = truncate_chars_budget(sg.trim(), total_char_budget / 6);
        stable.push_str("=== MANUSCRIPT STYLE GUIDE ===\n");
        stable.push_str(&trimmed);
        included_style_guide = true;
    }

    // 2. Rolling chapter summaries OR Business Plan / Short Story stable anchors
    for rel in ["outline/summaries.md", "summaries.md"] {
        let p = workspace_dir.join(rel);
        if let Ok(sum) = std::fs::read_to_string(&p)
            && !sum.trim().is_empty()
        {
            if !stable.is_empty() {
                stable.push_str("\n\n");
            }
            let trimmed = truncate_chars_budget(sum.trim(), total_char_budget / 3);
            stable.push_str("=== PRIOR CHAPTER SUMMARIES ===\n");
            stable.push_str(&trimmed);
            included_summaries = true;
            break;
        }
    }

    // Business Plan & Short Story stable prefix anchors (never duplicate the active file)
    let active_norm = active_doc_rel.unwrap_or("").replace('\\', "/");
    for (rel, heading) in [
        ("assumptions.yaml", "=== BUSINESS ASSUMPTIONS (assumptions.yaml) ==="),
        ("01-executive-summary.md", "=== EXECUTIVE SUMMARY (01-executive-summary.md) ==="),
        ("premise.md", "=== STORY PREMISE (premise.md) ==="),
        ("characters.md", "=== STORY CHARACTERS (characters.md) ==="),
        ("glossary.md", "=== PROJECT GLOSSARY (glossary.md) ==="),
    ] {
        if active_norm.eq_ignore_ascii_case(rel) {
            continue;
        }
        let p = workspace_dir.join(rel);
        if let Ok(txt) = std::fs::read_to_string(&p)
            && !txt.trim().is_empty()
        {
            if !stable.is_empty() {
                stable.push_str("\n\n");
            }
            let trimmed = truncate_chars_budget(txt.trim(), total_char_budget / 6);
            stable.push_str(heading);
            stable.push('\n');
            stable.push_str(&trimmed);
        }
    }

    // 3. Entity-matched bible entries (ONLY characters/locations/glossary terms appearing in active scene or prompt!)
    let mut scene = String::new();
    let mut matched_bible_entries = Vec::new();
    let haystack_lower = format!("{}\n{}", active_doc_content, user_prompt).to_lowercase();
    let bible_dir = workspace_dir.join("bible");
    if bible_dir.is_dir() {
        let bible_budget = total_char_budget / 4;
        let mut bible_used = 0usize;
        let mut bible_buf = String::new();
        let mut entries: Vec<PathBuf> = std::fs::read_dir(&bible_dir)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && p.extension()
                        .and_then(|e| e.to_str())
                        .map(|e| e.eq_ignore_ascii_case("md"))
                        .unwrap_or(false)
                    && !p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(|n| n.eq_ignore_ascii_case("style-guide.md"))
                        .unwrap_or(false)
            })
            .collect();
        entries.sort();

        for path in entries {
            let Ok(content) = std::fs::read_to_string(&path) else {
                continue;
            };
            let fname = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("bible.md");
            for (title, body) in extract_bible_sections(&content) {
                // Match either the full title or its primary proper name (>= 3 chars)
                let key_full = title.to_lowercase();
                let key_first = title
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_matches(|c: char| !c.is_alphabetic())
                    .to_lowercase();
                let matched = (key_full.len() >= 3 && haystack_lower.contains(&key_full))
                    || (key_first.len() >= 3
                        && !STOP_WORDS.contains(&key_first.as_str())
                        && haystack_lower.contains(&key_first));
                if matched {
                    let block = format!("## {title} ({fname})\n{body}\n\n");
                    if bible_used + block.len() <= bible_budget {
                        bible_buf.push_str(&block);
                        bible_used += block.len();
                        matched_bible_entries.push(title);
                    }
                }
            }
        }
        if !bible_buf.is_empty() {
            scene.push_str("=== SCENE-MATCHED STORY BIBLE ===\n");
            scene.push_str(bible_buf.trim_end());
        }
    }

    // 4. Active chapter/document (remaining budget)
    let used = stable.len() + scene.len();
    let active_budget = total_char_budget.saturating_sub(used).max(4000);
    if let Some(rel) = active_doc_rel
        && !active_doc_content.trim().is_empty()
    {
        if !scene.is_empty() {
            scene.push_str("\n\n");
        }
        scene.push_str(&format!("=== ACTIVE DOCUMENT ({rel}) ===\n"));
        scene.push_str(&truncate_chars_budget(active_doc_content.trim(), active_budget));
    }

    if stable.is_empty() && scene.is_empty() {
        return None;
    }
    let est_tokens = ((stable.len() + scene.len()) / 4).max(1);
    Some(ManuscriptContextPack {
        stable_prefix: stable,
        scene_context: scene,
        est_tokens,
        matched_bible_entries,
        included_style_guide,
        included_summaries,
    })
}

/// Builds a concise prompt for Ollama to generate a ~120-word chapter continuity summary.
pub fn build_chapter_summary_prompt(chapter_rel: &str, content: &str) -> Vec<ChatMessage> {
    let trimmed = truncate_chars_budget(content.trim(), 24_000);
    vec![
        ChatMessage {
            role: "system".to_string(),
            content: "You are a continuity editor. Summarize the provided chapter in 90–140 words using plain Markdown: 1 short paragraph of key plot beats, followed by 2–4 concise bullets for **Characters**, **Locations**, and **Continuity Facts** (injuries, items, promises, timeline). No preamble.".to_string(),
        },
        ChatMessage {
            role: "user".to_string(),
            content: format!("Chapter file: {chapter_rel}\n\n{trimmed}"),
        },
    ]
}

/// Upserts `## <chapter_rel>` inside `outline/summaries.md` (creating the file if needed)
/// while preserving all other chapters' summaries untouched.
pub fn upsert_chapter_summary(
    workspace_dir: &Path,
    chapter_rel: &str,
    summary_body: &str,
) -> Result<String> {
    let target_rel = "outline/summaries.md";
    let existing = std::fs::read_to_string(workspace_dir.join(target_rel))
        .unwrap_or_else(|_| "# Chapter Summaries\n".to_string());
    let heading = format!("## {chapter_rel}");
    let clean_body = summary_body.trim();

    let mut out_lines: Vec<String> = Vec::new();
    let mut replaced = false;
    let mut skipping = false;

    for line in existing.lines() {
        let trimmed = line.trim();
        if trimmed == heading {
            replaced = true;
            skipping = true;
            out_lines.push(heading.clone());
            out_lines.push(clean_body.to_string());
            out_lines.push(String::new());
            continue;
        }
        if skipping && trimmed.starts_with("## ") {
            skipping = false;
        }
        if !skipping {
            out_lines.push(line.to_string());
        }
    }

    if !replaced {
        if !out_lines.last().map(|l| l.is_empty()).unwrap_or(true) {
            out_lines.push(String::new());
        }
        out_lines.push(heading);
        out_lines.push(clean_body.to_string());
        out_lines.push(String::new());
    }

    let final_md = format!("{}\n", out_lines.join("\n").trim_end());
    write_workspace_file(workspace_dir, target_rel, &final_md, true)?;
    Ok(target_rel.to_string())
}

/// Instant pure-Rust cross-manuscript continuity search across every Markdown file in the workspace.
pub fn search_manuscript_continuity(
    workspace_dir: &Path,
    query: &str,
    limit: usize,
) -> Vec<ContinuityHit> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let mut files = list_workspace_files(workspace_dir, 500).unwrap_or_default();
    files.sort_by(|a, b| natural_sort_key(&a.rel).cmp(&natural_sort_key(&b.rel)));

    let mut hits = Vec::new();
    for f in files {
        if f.rel == "manuscript-export.md" {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(workspace_dir.join(&f.rel)) else {
            continue;
        };
        for (idx, line) in content.lines().enumerate() {
            if line.to_lowercase().contains(&q) {
                let cleaned = line.trim();
                let snippet: String = if cleaned.chars().count() > 140 {
                    format!("{}…", cleaned.chars().take(140).collect::<String>())
                } else {
                    cleaned.to_string()
                };
                hits.push(ContinuityHit {
                    rel_path: f.rel.clone(),
                    line_no: idx + 1,
                    snippet,
                });
                if hits.len() >= limit {
                    return hits;
                }
            }
        }
    }
    hits
}

/// Stitches all `chapters/*.md` (in natural numeric order) into a single compiled Markdown file.
pub fn export_manuscript_markdown(
    workspace_dir: &Path,
    output_rel: &str,
) -> Result<(String, usize, usize)> {
    let stats = analyze_manuscript(workspace_dir);
    if stats.chapters.is_empty() {
        return Err(anyhow!(
            "No chapters found under chapters/*.md — run `/manuscript init` or add Markdown chapters"
        ));
    }
    let out_rel = if output_rel.trim().is_empty() {
        "manuscript-export.md"
    } else {
        output_rel.trim()
    };

    let mut stitched = String::new();
    let mut total_words = 0usize;
    for (idx, ch) in stats.chapters.iter().enumerate() {
        let body = std::fs::read_to_string(workspace_dir.join(&ch.rel_path))
            .with_context(|| format!("failed to read {}", ch.rel_path))?;
        total_words += body.split_whitespace().count();
        if idx > 0 {
            stitched.push_str("\n\n---\n\n");
        }
        stitched.push_str(body.trim());
    }
    stitched.push('\n');

    write_workspace_file(workspace_dir, out_rel, &stitched, true)?;
    Ok((out_rel.to_string(), stats.chapters.len(), total_words))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn scaffolds_analyzes_builds_kv_context_pack_and_exports_manuscript() {
        let dir = TempDir::new().unwrap();
        let created = scaffold_manuscript_workspace(dir.path()).unwrap();
        assert!(created.len() >= 6);
        assert!(is_manuscript_workspace(dir.path()));
        assert_eq!(
            detect_style_guide_register(dir.path()),
            Some(LexiconRegister::Prose)
        );

        // Add custom bible entries & two chapters
        write_workspace_file(
            dir.path(),
            "bible/characters.md",
            "# Characters\n\n## Mara\nA storm cartographer carrying a brass compass.\n\n## Orin\nAn unused side character from Book 2.\n",
            false,
        )
        .unwrap();
        write_workspace_file(
            dir.path(),
            "chapters/01-opening.md",
            "# Chapter 1\n\nMara checked the brass compass under the iron lantern.\n",
            false,
        )
        .unwrap();
        write_workspace_file(
            dir.path(),
            "chapters/02-harbor.md",
            "# Chapter 2\n\nThe harbor fog rolled in while Mara waited.\n",
            false,
        )
        .unwrap();

        let stats = analyze_manuscript(dir.path());
        assert_eq!(stats.chapter_count, 2);
        assert_eq!(stats.chapters[0].rel_path, "chapters/01-opening.md");
        assert_eq!(stats.chapters[1].rel_path, "chapters/02-harbor.md");

        // Context Pack must inject Mara (mentioned in scene) and SKIP Orin (not in scene)!
        let active_txt = std::fs::read_to_string(dir.path().join("chapters/01-opening.md")).unwrap();
        let pack = build_manuscript_context_pack(
            dir.path(),
            Some("chapters/01-opening.md"),
            &active_txt,
            "Tighten the opening line.",
            6000,
        )
        .unwrap();
        assert!(pack.included_style_guide);
        assert!(pack.included_summaries);
        assert!(pack.matched_bible_entries.contains(&"Mara".to_string()));
        assert!(!pack.matched_bible_entries.contains(&"Orin".to_string()));
        let combined = pack.combined_system_message();
        assert!(combined.find("STYLE GUIDE").unwrap() < combined.find("ACTIVE DOCUMENT").unwrap());

        // Upsert chapter summary twice -> replaces cleanly without duplicating heading
        upsert_chapter_summary(dir.path(), "chapters/01-opening.md", "First summary.").unwrap();
        upsert_chapter_summary(dir.path(), "chapters/01-opening.md", "Updated summary.").unwrap();
        let sums = std::fs::read_to_string(dir.path().join("outline/summaries.md")).unwrap();
        assert_eq!(sums.matches("## chapters/01-opening.md").count(), 1);
        assert!(sums.contains("Updated summary."));

        // Continuity search finds brass compass across bible & chapter 1
        let hits = search_manuscript_continuity(dir.path(), "brass compass", 20);
        assert_eq!(hits.len(), 2);

        // Export stitches both chapters cleanly
        let (out_rel, ch_n, words) = export_manuscript_markdown(dir.path(), "").unwrap();
        assert_eq!(out_rel, "manuscript-export.md");
        assert_eq!(ch_n, 2);
        assert!(words >= 15);
    }

    #[test]
    fn prose_radar_detects_echoes_filters_adverbs_and_banned_words() {
        let prose = "\
# Chapter 3

Mara stared into the shadow beside the door. A cold shadow crept across the floor. \
She felt the shadow deepen slowly and suddenly knew it was too late. \
\"Stay quiet,\" she whispered softly. \
Her family arrived early, only watching the lantern.\n";

        let report = analyze_prose(prose, &["suddenly".to_string(), "delve".to_string()]);
        assert!(report.echoes.iter().any(|e| e.word == "shadow" && e.count == 3));
        assert!(report.filter_words.iter().any(|f| f.word == "felt"));
        assert!(report.filter_words.iter().any(|f| f.word == "knew"));
        assert!(report.weak_adverbs.iter().any(|a| a.word == "slowly"));
        assert!(report.weak_adverbs.iter().any(|a| a.word == "softly"));
        // Non-adverbs ending in -ly must NOT be flagged!
        assert!(!report.weak_adverbs.iter().any(|a| a.word == "family" || a.word == "early" || a.word == "only"));
        assert!(report.banned_hits.iter().any(|b| b.word == "suddenly"));
        assert!(report.dialogue_pct > 0);
    }

    #[test]
    fn scaffolds_short_story_and_business_plan_with_kv_context_and_target_words() {
        let story_dir = TempDir::new().unwrap();
        let created_story =
            scaffold_project_workspace(story_dir.path(), ProjectScaffoldKind::ShortStory).unwrap();
        assert!(created_story.iter().any(|p| p == "draft.md"));
        assert!(created_story.iter().any(|p| p == "premise.md"));
        let sg = read_style_guide(story_dir.path()).unwrap();
        assert_eq!(parse_style_guide_target_words(&sg), Some(3500));
        assert_eq!(estimate_reading_minutes(500), 2);
        let story_pack = build_manuscript_context_pack(
            story_dir.path(),
            Some("draft.md"),
            "The clock stopped at midnight.",
            "Tighten the opening.",
            8192,
        )
        .unwrap();
        assert!(story_pack.stable_prefix.contains("STORY PREMISE"));

        let biz_dir = TempDir::new().unwrap();
        let created_biz =
            scaffold_project_workspace(biz_dir.path(), ProjectScaffoldKind::BusinessPlan).unwrap();
        assert!(created_biz.iter().any(|p| p == "assumptions.yaml"));
        assert!(created_biz.iter().any(|p| p == "05-financials.csv"));
        let biz_pack = build_manuscript_context_pack(
            biz_dir.path(),
            Some("04-go-to-market.md"),
            "Pricing tiers...",
            "Check alignment with assumptions",
            8192,
        )
        .unwrap();
        assert!(biz_pack.stable_prefix.contains("BUSINESS ASSUMPTIONS"));
        assert!(biz_pack.stable_prefix.contains("EXECUTIVE SUMMARY"));
    }
}
