use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context, Result};
use directories::ProjectDirs;
use harper_core::spell::{Dictionary as HarperDictionary, FstDictionary, suggest_correct_spelling_str};

/// Built-in tech / AI / Jinrai terms that should never be flagged as misspellings or grammar errors.
pub const TECH_WHITELIST: &[&str] = &[
    "jinrai",
    "ollama",
    "comfyui",
    "gpui",
    "omarchy",
    "hyprland",
    "wayland",
    "gemma",
    "llama",
    "qwen",
    "mistral",
    "deepseek",
    "claude",
    "gemini",
    "vram",
    "cuda",
    "rocm",
    "gguf",
    "lora",
    "loras",
    "cfg",
    "sqlite",
    "fts",
    "wal",
    "toml",
    "yaml",
    "json",
    "jsonl",
    "ndjson",
    "markdown",
    "md",
    "rust",
    "rustc",
    "cargo",
    "clippy",
    "tokio",
    "async",
    "await",
    "serde",
    "regex",
    "http",
    "https",
    "localhost",
    "api",
    "apis",
    "cli",
    "gui",
    "tui",
    "ui",
    "ux",
    "cpu",
    "gpu",
    "gpus",
    "ssd",
    "ram",
    "svg",
    "png",
    "webp",
    "jpeg",
    "jpg",
    "pdf",
    "csv",
    "tsv",
    "xml",
    "html",
    "css",
    "vim",
    "nvim",
    "neovim",
    "hunspell",
    "spellcheck",
    "autocomplete",
    "keybinding",
    "keybindings",
    "workspace",
    "workspaces",
    "checkpoint",
    "checkpoints",
    "workflow",
    "workflows",
    "sampler",
    "denoising",
    "upscale",
    "upscaler",
    "inpaint",
    "inpainting",
    "controlnet",
    "diff",
    "diffs",
    "repo",
    "repos",
    "git",
    "github",
    "fish",
    "bash",
    "zsh",
    "kitty",
    "alacritty",
    "ghostty",
    "linux",
    "macos",
    "windows",
    "arch",
    "pkgbuild",
    "docx",
    "xlsx",
    "pptx",
    "sdxl",
    "ocr",
    "flux",
    "moss",
];

pub fn default_personal_dictionary_path() -> Result<PathBuf> {
    if let Some(proj) = ProjectDirs::from("ai", "jinr", "jinrai") {
        let dir = proj.config_dir();
        std::fs::create_dir_all(dir)?;
        return Ok(dir.join("dictionary.txt"));
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = home.join(".config").join("jinrai");
    std::fs::create_dir_all(&dir)?;
    Ok(dir.join("dictionary.txt"))
}

fn find_hunspell_dict_pair() -> Option<(PathBuf, PathBuf)> {
    let mut dirs = Vec::new();
    if let Ok(personal) = default_personal_dictionary_path()
        && let Some(parent) = personal.parent()
    {
        dirs.push(parent.join("hunspell"));
    }
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        // macOS per-user Spelling directory (`~/Library/Spelling`)
        dirs.push(home.join("Library").join("Spelling"));
    }
    if let Some(appdata) = std::env::var_os("APPDATA").map(PathBuf::from) {
        dirs.push(appdata.join("hunspell"));
    }
    if let Some(local_appdata) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        dirs.push(local_appdata.join("hunspell"));
    }
    dirs.extend([
        PathBuf::from("/usr/share/hunspell"),
        PathBuf::from("/usr/share/myspell/dicts"),
        PathBuf::from("/usr/share/myspell"),
        PathBuf::from("/Library/Spelling"),
        PathBuf::from("/opt/homebrew/share/hunspell"),
        PathBuf::from("/usr/local/share/hunspell"),
    ]);
    let names = ["en_US-large", "en_US", "en_GB"];
    for dir in dirs {
        for name in names {
            let aff = dir.join(format!("{name}.aff"));
            let dic = dir.join(format!("{name}.dic"));
            if aff.is_file() && dic.is_file() {
                return Some((aff, dic));
            }
        }
    }
    None
}

#[derive(Debug, Clone)]
enum CondToken {
    Any,
    Literal(char),
    Class { negated: bool, chars: Vec<char> },
}

impl CondToken {
    fn matches(&self, ch: char) -> bool {
        match self {
            Self::Any => true,
            Self::Literal(c) => *c == ch,
            Self::Class { negated, chars } => {
                let hit = chars.contains(&ch);
                if *negated { !hit } else { hit }
            }
        }
    }
}

fn parse_cond(cond: &str) -> Vec<CondToken> {
    if cond == "." {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut chars = cond.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '.' {
            out.push(CondToken::Any);
        } else if ch == '[' {
            let negated = matches!(chars.peek(), Some('^'));
            if negated {
                chars.next();
            }
            let mut set = Vec::new();
            for c in chars.by_ref() {
                if c == ']' {
                    break;
                }
                set.push(c);
            }
            out.push(CondToken::Class {
                negated,
                chars: set,
            });
        } else {
            out.push(CondToken::Literal(ch));
        }
    }
    out
}

fn matches_suffix_cond(word: &str, cond: &[CondToken]) -> bool {
    if cond.is_empty() {
        return true;
    }
    let mut w_chars = word.chars().rev();
    for tok in cond.iter().rev() {
        let Some(c) = w_chars.next() else {
            return false;
        };
        if !tok.matches(c) {
            return false;
        }
    }
    true
}

fn matches_prefix_cond(word: &str, cond: &[CondToken]) -> bool {
    if cond.is_empty() {
        return true;
    }
    let mut w_chars = word.chars();
    for tok in cond {
        let Some(c) = w_chars.next() else {
            return false;
        };
        if !tok.matches(c) {
            return false;
        }
    }
    true
}

#[derive(Debug, Clone)]
struct AffixRule {
    strip: String,
    add: String,
    cond: Vec<CondToken>,
}

#[derive(Debug, Clone)]
struct AffixGroup {
    cross: bool,
    rules: Vec<AffixRule>,
}

/// Parses Hunspell `PFX`/`SFX` rules from an `.aff` file and expands `.dic` stems into a sorted,
/// deduplicated lowercase English vocabulary for O(log N) prefix autocomplete (~180k+ words).
fn build_hunspell_vocab(
    aff_text: Option<&str>,
    dic_text: Option<&str>,
    personal: &HashSet<String>,
    whitelist: &HashSet<&'static str>,
) -> Vec<String> {
    let mut pfx_groups: HashMap<char, AffixGroup> = HashMap::new();
    let mut sfx_groups: HashMap<char, AffixGroup> = HashMap::new();
    let mut only_in_compound: Option<char> = None;

    if let Some(aff) = aff_text {
        for raw_line in aff.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 2 && parts[0] == "ONLYINCOMPOUND" {
                only_in_compound = parts[1].chars().next();
                continue;
            }
            if parts.len() == 4 && (parts[0] == "PFX" || parts[0] == "SFX") {
                if let Some(flag) = parts[1].chars().next() {
                    let cross = parts[2] == "Y";
                    let map = if parts[0] == "PFX" {
                        &mut pfx_groups
                    } else {
                        &mut sfx_groups
                    };
                    map.entry(flag).or_insert_with(|| AffixGroup {
                        cross,
                        rules: Vec::new(),
                    });
                }
            } else if parts.len() >= 5 && (parts[0] == "PFX" || parts[0] == "SFX") {
                let Some(flag) = parts[1].chars().next() else {
                    continue;
                };
                let strip = if parts[2] == "0" {
                    String::new()
                } else {
                    parts[2].to_string()
                };
                let add_raw = parts[3].split('/').next().unwrap_or("");
                // Skip possessives / contractions like `'s` so autocomplete stays clean.
                if add_raw.contains('\'') || add_raw.contains('’') {
                    continue;
                }
                let add = if add_raw == "0" {
                    String::new()
                } else {
                    add_raw.to_string()
                };
                let cond = parse_cond(parts[4]);
                let map = if parts[0] == "PFX" {
                    &mut pfx_groups
                } else {
                    &mut sfx_groups
                };
                if let Some(group) = map.get_mut(&flag) {
                    group.rules.push(AffixRule { strip, add, cond });
                }
            }
        }
    }

    let mut words: HashSet<String> = HashSet::with_capacity(160_000);

    if let Some(dic) = dic_text {
        for (idx, raw_line) in dic.lines().enumerate() {
            let line = raw_line.trim();
            if line.is_empty() || (idx == 0 && line.chars().all(|c| c.is_ascii_digit())) {
                continue;
            }
            // Strip morphological comments (after tab/space) before splitting flags
            let head = line.split_whitespace().next().unwrap_or("");
            let (stem, flags_str) = match head.split_once('/') {
                Some((s, f)) => (s, f),
                None => (head, ""),
            };
            if let Some(oic) = only_in_compound
                && flags_str.contains(oic)
            {
                continue;
            }
            // Keep lowercase alphabetic stems >= 2 chars (avoiding proper nouns / digits / abbreviations)
            if stem.len() < 2
                || !stem.chars().all(|c| c.is_ascii_lowercase())
            {
                continue;
            }
            words.insert(stem.to_string());

            if flags_str.is_empty() {
                continue;
            }

            let mut prefixed_cross: Vec<String> = Vec::new();
            for flag in flags_str.chars() {
                if let Some(group) = pfx_groups.get(&flag) {
                    for rule in &group.rules {
                        if matches_prefix_cond(stem, &rule.cond)
                            && let Some(rest) = stem.strip_prefix(&rule.strip)
                        {
                            let cand = format!("{}{}", rule.add, rest);
                            if cand.len() >= 2 && cand.chars().all(|c| c.is_ascii_lowercase()) {
                                if group.cross {
                                    prefixed_cross.push(cand.clone());
                                }
                                words.insert(cand);
                            }
                        }
                    }
                }
            }

            for flag in flags_str.chars() {
                if let Some(group) = sfx_groups.get(&flag) {
                    for rule in &group.rules {
                        if matches_suffix_cond(stem, &rule.cond)
                            && let Some(base) = stem.strip_suffix(&rule.strip)
                        {
                            let cand = format!("{}{}", base, rule.add);
                            if cand.len() >= 2 && cand.chars().all(|c| c.is_ascii_lowercase()) {
                                words.insert(cand);
                            }
                        }
                        if group.cross {
                            for pword in &prefixed_cross {
                                if matches_suffix_cond(pword, &rule.cond)
                                    && let Some(base) = pword.strip_suffix(&rule.strip)
                                {
                                    let cand = format!("{}{}", base, rule.add);
                                    if cand.len() >= 2
                                        && cand.chars().all(|c| c.is_ascii_lowercase())
                                    {
                                        words.insert(cand);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    } else {
        // Always-available embedded English dictionary (Harper's curated FST) so macOS,
        // Windows, and minimal Linux builds have full offline prefix autocomplete with zero
        // external Hunspell `.dic`/`.aff` files required.
        let curated = FstDictionary::curated();
        for chars in curated.words_iter() {
            if chars.len() >= 2 && chars.iter().all(|c| c.is_ascii_alphabetic()) {
                let s: String = chars.iter().map(|c| c.to_ascii_lowercase()).collect();
                words.insert(s);
            }
        }
        // Optional OS plain wordlists merged when present
        for fallback in ["/usr/share/dict/words", "/usr/share/dict/cracklib-small"] {
            if let Ok(content) = std::fs::read_to_string(fallback) {
                for line in content.lines() {
                    let w = line.trim();
                    if w.len() >= 2 && w.chars().all(|c| c.is_ascii_lowercase()) {
                        words.insert(w.to_string());
                    }
                }
                break;
            }
        }
    }

    for &w in whitelist {
        if w.len() >= 2 {
            words.insert(w.to_lowercase());
        }
    }
    for w in personal {
        if w.len() >= 2 {
            words.insert(w.to_lowercase());
        }
    }

    let mut sorted: Vec<String> = words.into_iter().collect();
    sorted.sort_unstable();
    sorted
}

/// Optimal String Alignment (Damerau-Levenshtein) edit distance for typo suggestion re-ranking.
pub fn damerau_levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let m = a.len();
    let n = b.len();
    if m == 0 {
        return n;
    }
    if n == 0 {
        return m;
    }
    let mut dp = vec![vec![0usize; n + 1]; m + 1];
    for (i, row) in dp.iter_mut().enumerate().take(m + 1) {
        row[0] = i;
    }
    for (j, cell) in dp[0].iter_mut().enumerate().take(n + 1) {
        *cell = j;
    }
    for i in 1..=m {
        for j in 1..=n {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut val = (dp[i - 1][j] + 1)
                .min(dp[i][j - 1] + 1)
                .min(dp[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                val = val.min(dp[i - 2][j - 2] + 1);
            }
            dp[i][j] = val;
        }
    }
    dp[m][n]
}

fn match_prefix_case(prefix: &str, word: &str) -> String {
    let is_all_upper = prefix.chars().count() >= 2
        && prefix.chars().all(|c| !c.is_alphabetic() || c.is_uppercase());
    if is_all_upper {
        return word.to_uppercase();
    }
    let is_title = prefix.chars().next().is_some_and(char::is_uppercase);
    if is_title {
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            let mut out = String::with_capacity(word.len());
            for up in first.to_uppercase() {
                out.push(up);
            }
            out.push_str(chars.as_str());
            return out;
        }
    }
    word.to_string()
}

#[derive(Default)]
struct LexiconSpellBridge {
    db_path: Option<PathBuf>,
    store: Option<crate::lexicon::LexiconStore>,
    attempted_open: bool,
    cache: HashMap<String, bool>,
}

impl LexiconSpellBridge {
    fn set_db_path(&mut self, path: Option<PathBuf>) {
        // Always drop any open SQLite handle and clear memoized results so
        // Core -> Full upgrades, reinstalls, or pre-swap handle release take effect immediately.
        self.db_path = path;
        self.store = None;
        self.attempted_open = false;
        self.cache.clear();
    }

    fn check(&mut self, word: &str) -> bool {
        if let Some(&cached) = self.cache.get(word) {
            return cached;
        }
        if !self.attempted_open
            && let Some(ref p) = self.db_path
        {
            self.attempted_open = true;
            if let Ok(st) = crate::lexicon::LexiconStore::open_readonly(p)
                && st.is_installed()
            {
                self.store = Some(st);
            }
        }
        let valid = self
            .store
            .as_ref()
            .is_some_and(|st| st.is_valid_spelled_word(word));
        if self.cache.len() >= 8192 {
            self.cache.clear();
        }
        self.cache.insert(word.to_string(), valid);
        valid
    }
}

/// Pure-Rust layered spellchecker combining:
/// An auto-harvested proper noun or domain term mined from workspace project files
/// (`characters.md`, `glossary.md`, `story-bible/`, `bible/`, or Markdown headings).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectTerm {
    pub display: String,
    pub source_rel: String,
}

/// 1. Built-in tech whitelist, Global `dictionary.txt`, Workspace `.jinrai/dictionary.txt`,
///    Session ignores, and Auto-Harvested Project Terms
/// 2. System Hunspell `.aff`/`.dic` (`spellbook`) when installed
/// 3. Harper's embedded `FstDictionary::curated()` (in-memory union on all OSes)
/// 4. Guarded, case-aware `lexicon.db` fallback (memoized `<0.01 ms`, zero startup I/O)
pub struct JinraiSpellChecker {
    dict: Option<spellbook::Dictionary>,
    vocab_sorted: Vec<String>,
    personal: HashSet<String>,
    workspace_words: HashSet<String>,
    workspace_dict_path: Option<PathBuf>,
    session_ignored: HashSet<String>,
    project_terms: HashMap<String, ProjectTerm>,
    whitelist: HashSet<&'static str>,
    personal_path: Option<PathBuf>,
    lexicon_bridge: Mutex<LexiconSpellBridge>,
}

impl JinraiSpellChecker {
    pub fn load_default() -> Self {
        let personal_path = default_personal_dictionary_path().ok();
        let loaded = find_hunspell_dict_pair().and_then(|(aff_p, dic_p)| {
            let aff = std::fs::read_to_string(&aff_p).ok()?;
            let dic = std::fs::read_to_string(&dic_p).ok()?;
            let dict = spellbook::Dictionary::new(&aff, &dic).ok()?;
            Some((dict, aff, dic))
        });
        let mut checker = match loaded {
            Some((dict, aff, dic)) => {
                Self::from_parts_with_raw(Some(dict), Some(&aff), Some(&dic), personal_path)
            }
            None => Self::from_parts_with_raw(None, None, None, personal_path),
        };
        if let Ok(lex_path) = crate::lexicon::default_lexicon_db_path() {
            checker.set_lexicon_db_path(Some(lex_path));
        }
        checker
    }

    pub fn from_parts(
        dict: Option<spellbook::Dictionary>,
        personal_path: Option<PathBuf>,
    ) -> Self {
        Self::from_parts_with_raw(dict, None, None, personal_path)
    }

    pub fn from_parts_with_raw(
        dict: Option<spellbook::Dictionary>,
        aff_text: Option<&str>,
        dic_text: Option<&str>,
        personal_path: Option<PathBuf>,
    ) -> Self {
        let mut personal = HashSet::new();
        if let Some(path) = &personal_path
            && let Ok(text) = std::fs::read_to_string(path)
        {
            for line in text.lines() {
                let w = line.trim();
                if !w.is_empty() && !w.starts_with('#') {
                    personal.insert(w.to_lowercase());
                }
            }
        }
        let whitelist: HashSet<&'static str> = TECH_WHITELIST.iter().copied().collect();
        let vocab_sorted = build_hunspell_vocab(aff_text, dic_text, &personal, &whitelist);
        Self {
            dict,
            vocab_sorted,
            personal,
            workspace_words: HashSet::new(),
            workspace_dict_path: None,
            session_ignored: HashSet::new(),
            project_terms: HashMap::new(),
            whitelist,
            personal_path,
            lexicon_bridge: Mutex::new(LexiconSpellBridge::default()),
        }
    }

    /// Binds (or detaches) a Workspace folder: loads `<root>/.jinrai/dictionary.txt` into
    /// `workspace_words` and auto-harvests character names, glossary entries, and proper-noun
    /// headings from `story-bible/`, `bible/`, `characters.md`, `glossary.md`, and `.md` files.
    pub fn set_workspace_root(&mut self, root: Option<&Path>) {
        self.workspace_words.clear();
        self.workspace_dict_path = None;
        self.project_terms.clear();
        let Some(ws_root) = root else {
            return;
        };
        let ws_dict = ws_root.join(".jinrai").join("dictionary.txt");
        if let Ok(text) = std::fs::read_to_string(&ws_dict) {
            for line in text.lines() {
                let w = line.trim();
                if !w.is_empty() && !w.starts_with('#') {
                    let low = w.to_lowercase();
                    self.workspace_words.insert(low.clone());
                    if low.len() >= 2
                        && let Err(pos) = self.vocab_sorted.binary_search(&low)
                    {
                        self.vocab_sorted.insert(pos, low);
                    }
                }
            }
        }
        self.workspace_dict_path = Some(ws_dict);
        self.project_terms = harvest_workspace_project_terms(ws_root);
        for low in self.project_terms.keys() {
            if low.len() >= 2
                && let Err(pos) = self.vocab_sorted.binary_search(low)
            {
                self.vocab_sorted.insert(pos, low.clone());
            }
        }
    }

    /// Learns a word into the Workspace-scoped dictionary (`<ws>/.jinrai/dictionary.txt`).
    /// Falls back to global dictionary only if no workspace is attached.
    pub fn learn_workspace(&mut self, word: &str) -> Result<()> {
        let w = word.trim();
        if w.is_empty() {
            return Ok(());
        }
        let Some(path) = self.workspace_dict_path.clone() else {
            return self.learn(w);
        };
        let low = w.to_lowercase();
        if !self.workspace_words.insert(low.clone()) {
            return Ok(());
        }
        if low.len() >= 2
            && let Err(pos) = self.vocab_sorted.binary_search(&low)
        {
            self.vocab_sorted.insert(pos, low);
        }
        save_personal_dictionary(&path, &self.workspace_words)?;
        Ok(())
    }

    /// Temporarily ignores `word` for the active session without modifying disk dictionaries.
    pub fn ignore_for_session(&mut self, word: &str) {
        let low = word.trim().to_lowercase();
        if !low.is_empty() {
            self.session_ignored.insert(low);
        }
    }

    pub fn clear_session_ignores(&mut self) {
        self.session_ignored.clear();
    }

    pub fn workspace_word_count(&self) -> usize {
        self.workspace_words.len()
    }

    pub fn session_ignored_count(&self) -> usize {
        self.session_ignored.len()
    }

    pub fn project_term_count(&self) -> usize {
        self.project_terms.len()
    }

    pub fn project_terms_snapshot(&self) -> Vec<ProjectTerm> {
        let mut out: Vec<ProjectTerm> = self.project_terms.values().cloned().collect();
        out.sort_by(|a, b| a.display.cmp(&b.display));
        out
    }

    /// Finds a close near-miss (`damerau_levenshtein <= 2`) in the auto-harvested project
    /// dictionary (e.g. `"Kaelit"` -> `Some(("Kaelith", "characters.md"))`).
    pub fn find_project_typo_match(&self, word: &str) -> Option<ProjectTerm> {
        let low = word.trim().to_lowercase();
        if low.chars().count() < 4
            || self.project_terms.is_empty()
            || self.project_terms.contains_key(&low)
        {
            return None;
        }
        let low_first = low.chars().next();
        let max_dist = if low.chars().count() >= 6 { 2 } else { 1 };
        let mut best: Option<(usize, u8, &ProjectTerm)> = None;
        for (term_low, term) in &self.project_terms {
            if term_low.chars().count().abs_diff(low.chars().count()) > max_dist {
                continue;
            }
            let d = damerau_levenshtein(&low, term_low);
            if d == 0 || d > max_dist {
                continue;
            }
            let first_miss = u8::from(term_low.chars().next() != low_first);
            if d == 2 && first_miss == 1 {
                continue;
            }
            let better = match best {
                None => true,
                Some((bd, bfm, _)) => (d, first_miss) < (bd, bfm),
            };
            if better {
                best = Some((d, first_miss, term));
            }
        }
        best.map(|(_, _, t)| t.clone())
    }

    /// Configures (or reloads after install) the optional `lexicon.db` fallback path.
    pub fn set_lexicon_db_path(&mut self, path: Option<PathBuf>) {
        if let Ok(mut bridge) = self.lexicon_bridge.lock() {
            bridge.set_db_path(path);
        }
    }

    pub fn has_dictionary(&self) -> bool {
        // Embedded `FstDictionary::curated()` guarantees spellcheck is always available
        // on macOS, Windows, and Linux even when system Hunspell `.aff`/`.dic` files are absent.
        true
    }

    pub fn uses_hunspell(&self) -> bool {
        self.dict.is_some()
    }

    pub fn vocab_len(&self) -> usize {
        self.vocab_sorted.len()
    }

    /// Returns a snapshot of all custom-known words (Global + Workspace + Session + Auto-Harvested
    /// Project Terms) so Harper's grammar engine stays 100% synced and never flags project terms.
    pub fn personal_words(&self) -> Vec<String> {
        let mut union: HashSet<String> = self.personal.clone();
        union.extend(self.workspace_words.iter().cloned());
        union.extend(self.session_ignored.iter().cloned());
        union.extend(self.project_terms.keys().cloned());
        for term in self.project_terms.values() {
            union.insert(term.display.clone());
        }
        let mut out: Vec<String> = union.into_iter().collect();
        out.sort();
        out
    }

    pub fn personal_word_count(&self) -> usize {
        self.personal.len()
            + self.workspace_words.len()
            + self.session_ignored.len()
            + self.project_terms.len()
    }

    /// Returns `(byte_range, top_suggestion)` pairs for up to `max_words` misspelled words so
    /// the local grammar engine can still detect surrounding grammar errors even when a word
    /// in the same phrase or clause is misspelled.
    pub fn spell_hints(&self, text: &str, max_words: usize) -> Vec<(Range<usize>, String)> {
        if max_words == 0 {
            return Vec::new();
        }
        let mut out = Vec::new();
        for range in self.check_text(text).into_iter().take(max_words) {
            if let Some(word) = text.get(range.clone())
                && let Some(best) = self.suggest(word, 1).into_iter().next()
                && !best.is_empty()
                && best != word
            {
                out.push((range, best));
            }
        }
        out
    }

    /// O(log N) prefix autocomplete over the full expanded Hunspell + personal + tech dictionary.
    /// Ranks shortest completions first and preserves caller casing (`Wonderfu` -> `Wonderful`).
    pub fn complete_prefix(&self, prefix: &str, limit: usize) -> Vec<String> {
        if prefix.len() < 2 || limit == 0 || self.vocab_sorted.is_empty() {
            return Vec::new();
        }
        let low = prefix.to_lowercase();
        let pos = self
            .vocab_sorted
            .partition_point(|w| w.as_str() < low.as_str());
        let scan_cap = self.vocab_sorted.len().min(pos + 600);
        let mut hits: Vec<&str> = Vec::new();
        for w in &self.vocab_sorted[pos..scan_cap] {
            if !w.starts_with(&low) {
                break;
            }
            if w.as_str() == low.as_str() {
                continue;
            }
            hits.push(w.as_str());
        }
        hits.sort_by_key(|w| (w.len(), *w));
        hits.into_iter()
            .take(limit)
            .map(|w| match_prefix_case(prefix, w))
            .collect()
    }

    pub fn is_word_correct(&self, word: &str) -> bool {
        let normalized_buf;
        let w = if word.contains('’') {
            normalized_buf = word.replace('’', "'");
            normalized_buf.as_str()
        } else {
            word
        };
        let low = w.to_lowercase();
        // Layer 1: Tech whitelist + Global / Workspace / Session / Project dictionaries
        if self.whitelist.contains(low.as_str())
            || self.personal.contains(&low)
            || self.workspace_words.contains(&low)
            || self.session_ignored.contains(&low)
            || self.project_terms.contains_key(&low)
        {
            return true;
        }
        // Layer 2: System Hunspell (.aff/.dic)
        if let Some(d) = &self.dict
            && (d.check(w) || d.check(&low))
        {
            return true;
        }
        // Layer 3: Harper's embedded curated dictionary (free in-memory union on all OSes)
        let curated = FstDictionary::curated();
        if curated.contains_word_str(w) || curated.contains_word_str(&low) {
            return true;
        }
        // Layer 4: Case-aware, guarded lexicon.db fallback (WordNet + Wiktionary, memoized)
        self.lexicon_bridge
            .lock()
            .is_ok_and(|mut bridge| bridge.check(w))
    }

    /// Returns UTF-8 byte ranges of misspelled words in `text`, in ascending order.
    /// Skips fenced/inline code, URLs, file paths, `@` addresses, slash commands, numbers,
    /// ALL_CAPS acronyms, camelCase identifiers, and `=FORMULA` expressions.
    pub fn check_text(&self, text: &str) -> Vec<Range<usize>> {
        self.check_text_for_file(text, None)
    }

    /// Format-aware spellcheck (`#20`): uses `compute_prose_mask_for_file` to strictly skip code
    /// fences, inline code, URLs, `@file::node` refs, Markdown link destinations, YAML/JSON/TOML
    /// keys, XML tags, and spreadsheet `=FORMULA` expressions.
    pub fn check_text_for_file(&self, text: &str, file_path: Option<&str>) -> Vec<Range<usize>> {
        if text.trim().is_empty() {
            return Vec::new();
        }
        let prose_mask = crate::editorial::compute_prose_mask_for_file(text, file_path);
        let mut out = Vec::new();
        let bytes = text.as_bytes();
        let mut i = 0;

        while i < bytes.len() {
            // Skip whitespace
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= bytes.len() {
                break;
            }
            let tok_start = i;
            while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if !prose_mask.get(tok_start).copied().unwrap_or(false) {
                continue;
            }
            let tok = &text[tok_start..i];
            let tok_trimmed_close = tok.trim_end_matches(|c: char| {
                matches!(c, '"' | '\'' | '”' | '’' | ')' | ']' | ',' | ';' | ':' | '!' | '?')
            });
            // Skip slash commands, URLs, file paths, flags, emails, formulas, or code with underscores/digits
            // Note: check `.` on `tok_trimmed_close` so quoted/parenthesized end-of-sentence typos
            // like `"speling."` or `(recieve.)` are NEVER silently skipped!
            if tok.starts_with('/')
                || tok.starts_with("http://")
                || tok.starts_with("https://")
                || tok.starts_with("file://")
                || tok.starts_with("~/")
                || tok.starts_with("--")
                || tok.starts_with('=')
                || tok.contains("://")
                || tok.contains('@')
                || tok.contains('/')
                || tok.contains('_')
                || (tok_trimmed_close.contains('.')
                    && !tok_trimmed_close.ends_with('.')
                    && !tok_trimmed_close.ends_with("..."))
            {
                continue;
            }

            // Scan alphabetic/apostrophe word runs inside the token
            let mut inner = tok_start;
            while inner < i {
                let Some(ch) = text[inner..i].chars().next() else {
                    break;
                };
                if !ch.is_alphabetic() || !prose_mask.get(inner).copied().unwrap_or(false) {
                    inner += ch.len_utf8();
                    continue;
                }
                let w_start = inner;
                while inner < i {
                    let Some(c) = text[inner..i].chars().next() else {
                        break;
                    };
                    if (c.is_alphabetic() || c == '\'' || c == '’')
                        && prose_mask.get(inner).copied().unwrap_or(false)
                    {
                        inner += c.len_utf8();
                    } else {
                        break;
                    }
                }
                let mut w_end = inner;
                // Trim trailing apostrophes
                while w_end > w_start && text[w_start..w_end].ends_with(['\'', '’']) {
                    w_end -= text[w_start..w_end]
                        .chars()
                        .next_back()
                        .map_or(1, char::len_utf8);
                }
                let word = &text[w_start..w_end];
                if word.chars().count() < 2 {
                    continue;
                }
                // Skip ALL_CAPS acronyms (VRAM, GPU, FTS)
                if word.chars().all(|c| !c.is_alphabetic() || c.is_uppercase()) {
                    continue;
                }
                // Skip camelCase / PascalCase with internal uppercase (e.g., TextView, camelCase)
                let mut chars = word.chars();
                let _first = chars.next();
                if chars.any(char::is_uppercase) {
                    continue;
                }
                if !self.is_word_correct(word) {
                    out.push(w_start..w_end);
                }
            }
        }
        out
    }

    pub fn suggest(&self, word: &str, limit: usize) -> Vec<String> {
        let low = word.to_lowercase();
        let curated = FstDictionary::curated();

        let mut raw: Vec<String> = Vec::new();
        if let Some(dict) = &self.dict {
            dict.suggest(word, &mut raw);
            // Sentence-start Titlecase words like "Hella" make Hunspell bias heavily toward
            // obscure capitalized proper nouns (Hellas, Heller, Bella, Della) and miss common
            // lowercase words like "hello". Always merge lowercase Hunspell suggestions too.
            if low != word {
                let mut lower_raw = Vec::new();
                dict.suggest(&low, &mut lower_raw);
                raw.extend(lower_raw);
            }
        }
        // Merge Harper's curated frequency/phonetic/contraction suggestions (e.g., "Hella" -> "hello",
        // "didnt" -> "didn't", "youre" -> "you're") so common English words are never buried or missed.
        raw.extend(suggest_correct_spelling_str(&low, 48, 2, &*curated));

        let low_first = low.chars().next();
        let mut ranked: Vec<(u8, usize, u8, u8, usize, usize, String)> = raw
            .into_iter()
            .enumerate()
            .map(|(orig_idx, s)| {
                let s_low = s.to_lowercase();
                let split_penalty = u8::from(s.contains(' ') || s.contains('-'));
                let dl = damerau_levenshtein(&low, &s_low);
                let first_miss = u8::from(s_low.chars().next() != low_first);
                let rarity_tier = match curated.get_word_metadata_str(&s_low) {
                    Some(meta) if meta.common && !meta.is_proper_noun() => 0,
                    Some(meta) if !meta.is_proper_noun() => 1,
                    _ => 2,
                };
                let len_diff = low.chars().count().abs_diff(s_low.chars().count());
                (split_penalty, dl, first_miss, rarity_tier, len_diff, orig_idx, s)
            })
            .collect();
        ranked.sort_by_key(|(sp, dl, fm, rt, ld, idx, _)| (*sp, *dl, *fm, *rt, *ld, *idx));
        let mut seen = HashSet::new();
        let mut out = Vec::with_capacity(limit);
        // Prioritize near-miss matches from auto-harvested Project / Story-Bible dictionary!
        if let Some(proj) = self.find_project_typo_match(word)
            && seen.insert(proj.display.to_lowercase())
        {
            out.push(proj.display);
        }
        for (_, _, _, _, _, _, s) in ranked {
            if out.len() >= limit {
                break;
            }
            let matched = match_prefix_case(word, &s);
            if seen.insert(matched.to_lowercase()) {
                out.push(matched);
            }
        }
        out
    }

    pub fn learn(&mut self, word: &str) -> Result<()> {
        let w = word.trim();
        if w.is_empty() {
            return Ok(());
        }
        let low = w.to_lowercase();
        if !self.personal.insert(low.clone()) {
            return Ok(());
        }
        if low.len() >= 2
            && let Err(pos) = self.vocab_sorted.binary_search(&low)
        {
            self.vocab_sorted.insert(pos, low);
        }
        if let Some(path) = &self.personal_path {
            save_personal_dictionary(path, &self.personal)?;
        }
        Ok(())
    }
}

fn save_personal_dictionary(path: &Path, words: &HashSet<String>) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut sorted: Vec<&str> = words.iter().map(String::as_str).collect();
    sorted.sort_unstable();
    let content = format!(
        "# Jinrai personal spellcheck dictionary (1 word per line)\n{}\n",
        sorted.join("\n")
    );
    std::fs::write(path, content)
        .with_context(|| format!("failed to write personal dictionary {}", path.display()))
}

/// Auto-harvests domain terms, character names, places, and glossary entries from workspace
/// files (`characters.md`, `glossary.md`, `story-bible/`, `bible/`, and Markdown headings)
/// in `<5 ms` (capped at 60 files / 2,000 unique terms). Common lowercase English words are
/// skipped so only true project/proper-noun terms are treated as Project Typo targets.
pub fn harvest_workspace_project_terms(workspace_root: &Path) -> HashMap<String, ProjectTerm> {
    let mut out: HashMap<String, ProjectTerm> = HashMap::new();
    let Ok(files) = crate::workspace::list_workspace_files(workspace_root, 200) else {
        return out;
    };
    let curated = FstDictionary::curated();

    let mut prioritized: Vec<(u8, String)> = files
        .into_iter()
        .filter(|f| {
            let low = f.rel.to_ascii_lowercase();
            (low.ends_with(".md") || low.ends_with(".txt")) && f.size_bytes <= 256_000
        })
        .map(|f| {
            let low = f.rel.to_ascii_lowercase();
            let prio = if low.ends_with("characters.md")
                || low.ends_with("glossary.md")
                || low.starts_with("story-bible/")
                || low.starts_with("bible/")
            {
                0u8
            } else {
                1u8
            };
            (prio, f.rel)
        })
        .collect();
    prioritized.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

    let mut add_term = |raw: &str, rel: &str, allow_common_capitalized: bool| {
        if out.len() >= 2000 {
            return;
        }
        let cleaned = raw
            .trim()
            .trim_matches(|c: char| !c.is_alphabetic() && c != '\'' && c != '-');
        if cleaned.chars().count() < 3 || cleaned.chars().count() > 40 {
            return;
        }
        if !cleaned
            .chars()
            .all(|c| c.is_alphabetic() || c == '\'' || c == '’' || c == '-')
        {
            return;
        }
        let low = cleaned.to_lowercase();
        if out.contains_key(&low) {
            return;
        }
        let is_common_english = curated.contains_word_str(&low)
            && curated
                .get_word_metadata_str(&low)
                .is_some_and(|m| m.common && !m.is_proper_noun());
        if is_common_english && !allow_common_capitalized {
            return;
        }
        if !allow_common_capitalized && curated.contains_word_str(&low) {
            return;
        }
        out.insert(
            low,
            ProjectTerm {
                display: cleaned.to_string(),
                source_rel: rel.to_string(),
            },
        );
    };

    for (prio, rel) in prioritized.into_iter().take(60) {
        let Ok(content) = std::fs::read_to_string(workspace_root.join(&rel)) else {
            continue;
        };
        let is_bible_file = prio == 0;
        let mut in_fence = false;
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
                in_fence = !in_fence;
                continue;
            }
            if in_fence || trimmed.is_empty() {
                continue;
            }
            // 1. ATX Headings (`# Kaelith Vance`, `## Storm Harbor`)
            if trimmed.starts_with('#') {
                let heading = trimmed.trim_start_matches('#').trim();
                for word in heading.split_whitespace() {
                    let clean = word.trim_matches(|c: char| !c.is_alphabetic() && c != '-' && c != '\'');
                    if clean.chars().next().is_some_and(char::is_uppercase) {
                        add_term(clean, &rel, false);
                    }
                }
                continue;
            }
            // 2. Bold lead-ins & definition bullets in bible/glossary/characters files
            //    (`- **Kaelith**: ...`, `**Vaeloria** — ...`, `Term: definition`)
            if is_bible_file {
                let stripped = trimmed
                    .trim_start_matches(['-', '*', '•', ' '])
                    .trim_start();
                if let Some(rest) = stripped.strip_prefix("**")
                    && let Some(end) = rest.find("**")
                {
                    for word in rest[..end].split_whitespace() {
                        add_term(word, &rel, false);
                    }
                } else if let Some((lhs, _rhs)) = stripped.split_once(':')
                    && lhs.len() <= 48
                    && !lhs.contains('.')
                {
                    for word in lhs.split_whitespace() {
                        let clean = word.trim_matches(['*', '`', '_', '"', '\'']);
                        if clean.chars().next().is_some_and(char::is_uppercase) {
                            add_term(clean, &rel, false);
                        }
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spellchecker_detects_typos_skips_tech_and_learns() {
        let dir = std::env::temp_dir().join(format!("jinrai_spell_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let personal_path = dir.join("dictionary.txt");

        let loaded = find_hunspell_dict_pair().and_then(|(a, d)| {
            let aff = std::fs::read_to_string(a).ok()?;
            let dic = std::fs::read_to_string(d).ok()?;
            let dict = spellbook::Dictionary::new(&aff, &dic).ok()?;
            Some((dict, aff, dic))
        });
        let mut checker = match loaded {
            Some((dict, aff, dic)) => JinraiSpellChecker::from_parts_with_raw(
                Some(dict),
                Some(&aff),
                Some(&dic),
                Some(personal_path.clone()),
            ),
            None => JinraiSpellChecker::from_parts(None, Some(personal_path.clone())),
        };

        if checker.has_dictionary() {
            assert!(
                checker.vocab_len() > 50_000,
                "expected expanded Hunspell prefix vocab > 50k words, got {}",
                checker.vocab_len()
            );

            // Prefix completion over full Hunspell dictionary (including affixed forms like wonderfully!)
            let wonder = checker.complete_prefix("wonderfu", 6);
            assert!(
                wonder.first().map(String::as_str) == Some("wonderful"),
                "expected 'wonderful' #1 for 'wonderfu', got {wonder:?}"
            );
            assert!(
                wonder.iter().any(|w| w == "wonderfully"),
                "expected affixed form 'wonderfully' in {wonder:?}"
            );
            assert_eq!(
                checker.complete_prefix("Wonderfu", 1),
                vec!["Wonderful".to_string()]
            );
            assert_eq!(
                checker.complete_prefix("WONDERFU", 1),
                vec!["WONDERFUL".to_string()]
            );

            let text = "Ollama VRAM camelCase /compact teh recieve https://jinr.ai";
            let bad = checker.check_text(text);
            let bad_words: Vec<&str> = bad.iter().map(|r| &text[r.clone()]).collect();
            assert_eq!(bad_words, vec!["teh", "recieve"]);

            let suggs = checker.suggest("recieve", 5);
            assert_eq!(
                suggs.first().map(String::as_str),
                Some("receive"),
                "expected 'receive' #1 in DL-ranked suggestions: {suggs:?}"
            );
            let teh_suggs = checker.suggest("teh", 5);
            assert_eq!(
                teh_suggs.first().map(String::as_str),
                Some("the"),
                "expected 'the' #1 for 'teh': {teh_suggs:?}"
            );
            // Sentence-start Titlecase typos MUST prioritize everyday common words over obscure proper nouns!
            let hella_suggs = checker.suggest("Hella", 6);
            assert_eq!(
                hella_suggs.first().map(String::as_str),
                Some("Hello"),
                "expected 'Hello' #1 for sentence-start 'Hella' (not Hellas/Heller/Bella): {hella_suggs:?}"
            );
            assert_eq!(
                checker.suggest("hella", 6).first().map(String::as_str),
                Some("hello")
            );
            assert_eq!(
                checker.suggest("Didnt", 6).first().map(String::as_str),
                Some("Didn't")
            );
            assert_eq!(
                checker.suggest("Definitly", 6).first().map(String::as_str),
                Some("Definitely")
            );

            checker.learn("teh").unwrap();
            let bad_after = checker.check_text(text);
            let bad_words_after: Vec<&str> = bad_after.iter().map(|r| &text[r.clone()]).collect();
            assert_eq!(bad_words_after, vec!["recieve"]);
            assert!(
                std::fs::read_to_string(&personal_path)
                    .unwrap()
                    .contains("teh")
            );
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn embedded_fallback_dictionary_works_without_hunspell_files() {
        let dir = std::env::temp_dir().join(format!("jinrai_spell_fb_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let personal_path = dir.join("dictionary.txt");

        // Simulates macOS / Windows where no system Hunspell `.aff`/`.dic` exists on disk.
        let mut checker = JinraiSpellChecker::from_parts(None, Some(personal_path));
        assert!(checker.has_dictionary());
        assert!(!checker.uses_hunspell());
        assert!(
            checker.vocab_len() > 50_000,
            "expected embedded curated vocab > 50k words, got {}",
            checker.vocab_len()
        );

        let sample = "This is a test of the speling engine with jinrai.";
        let bad = checker.check_text(sample);
        let bad_words: Vec<&str> = bad.iter().map(|r| &sample[r.clone()]).collect();
        assert_eq!(bad_words, vec!["speling"]);

        let clause = "He didnt went to school.";
        let hints = checker.spell_hints(clause, 4);
        assert!(
            hints.iter().any(|(r, s)| &clause[r.clone()] == "didnt" && s.eq_ignore_ascii_case("didn't")),
            "expected spell hint for 'didnt' -> 'didn't', got {hints:?}"
        );

        let hella = checker.suggest("Hella", 5);
        assert!(
            hella.iter().any(|s| s == "Hello"),
            "expected 'Hello' for 'Hella', got {hella:?}"
        );

        let wonder = checker.complete_prefix("wonderfu", 6);
        assert!(
            wonder.iter().any(|w| w == "wonderful"),
            "expected 'wonderful' in fallback completions, got {wonder:?}"
        );

        assert!(!checker.is_word_correct("quuxblarg"));
        checker.learn("quuxblarg").unwrap();
        assert!(checker.is_word_correct("quuxblarg"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unified_spellcheck_lexicon_bridge_accepts_ribbit_and_inflections_but_rejects_typos_and_surnames() {
        let dir = std::env::temp_dir().join(format!("jinrai_spell_lex_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let personal_path = dir.join("dictionary.txt");
        let lex_path = dir.join("lexicon.db");

        {
            let mut lstore = crate::lexicon::LexiconStore::create_fresh(&lex_path).unwrap();
            let wk = concat!(
                r#"{"word":"ribbit","pos":"noun","senses":[{"glosses":["The vocal sound made by a frog or toad."]}]}"#, "\n",
                r#"{"word":"ribbit","pos":"verb","senses":[{"glosses":["To make the sound of a frog or toad."]}]}"#, "\n",
                r#"{"word":"petrichor","pos":"noun","senses":[{"glosses":["The earthy scent after rain falls on dry soil."]}]}"#, "\n",
                r#"{"word":"Teh","pos":"noun","senses":[{"glosses":["A surname from Hokkien."]}]}"#, "\n",
                r#"{"word":"TEH","pos":"noun","senses":[{"glosses":["Trans Europe Halles, a European cultural organization."]}]}"#, "\n",
                r#"{"word":"recieve","pos":"verb","senses":[{"glosses":["Misspelling of receive."]}]}"#, "\n",
                r#"{"word":"zlorp","pos":"adj","senses":[{"glosses":["Obsolete spelling of zlorp."],"tags":["obsolete"]}]}"#, "\n"
            );
            lstore.import_kaikki_reader(wk.as_bytes()).unwrap();
            lstore.create_indexes().unwrap();
            lstore.set_meta("pack", "full").unwrap();
        }

        let mut checker = JinraiSpellChecker::from_parts(None, Some(personal_path));
        // Without lexicon bridge, ribbit and petrichor are missing from conservative dictionaries
        checker.set_lexicon_db_path(Some(lex_path));

        // Valid Lexicon words + sentence-initial Title Case + POS-gated regular inflections
        for good in [
            "ribbit",
            "Ribbit",
            "ribbits",
            "ribbited",
            "ribbitted",
            "ribbiting",
            "ribbit's",
            "ribbit’s",
            "petrichor",
            "Petrichor",
            "petrichors",
        ] {
            assert!(
                checker.is_word_correct(good),
                "expected unified spellchecker to accept '{good}'"
            );
        }

        // Typos, proper-noun-only surname/acronym coincidences, misspellings & obsolete tags stay flagged!
        for bad in ["teh", "Teh", "recieve", "zlorp", "quuxblarg", "ribbitly"] {
            assert!(
                !checker.is_word_correct(bad),
                "expected unified spellchecker to reject '{bad}'"
            );
        }

        // Upgrading/reinstalling lexicon.db in place at the exact same path must invalidate cached misses
        assert!(!checker.is_word_correct("sonder"));
        checker.set_lexicon_db_path(None);
        {
            let mut lstore = crate::lexicon::LexiconStore::create_fresh(&dir.join("lexicon.db")).unwrap();
            let wk = r#"{"word":"sonder","pos":"noun","senses":[{"glosses":["The profound feeling of realizing everyone has a complex life."]}]}"#;
            lstore.import_kaikki_reader(wk.as_bytes()).unwrap();
            lstore.create_indexes().unwrap();
            lstore.set_meta("pack", "full").unwrap();
        }
        checker.set_lexicon_db_path(Some(dir.join("lexicon.db")));
        assert!(
            checker.is_word_correct("sonder"),
            "expected reloaded lexicon.db at same path to clear stale cache and accept 'sonder'"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scoped_dictionaries_project_harvest_and_format_aware_smart_skip_work() {
        let dir = std::env::temp_dir().join(format!("jinrai_spell_11a_{}", uuid::Uuid::new_v4()));
        let ws = dir.join("ws");
        std::fs::create_dir_all(&ws).unwrap();
        let personal_path = dir.join("global_dict.txt");

        std::fs::write(
            ws.join("characters.md"),
            "# Cast\n\n- **Kaelith**: Airship navigator\n- **Vaeloria**: Northern citadel\n",
        )
        .unwrap();
        std::fs::write(
            ws.join("glossary.md"),
            "# Terms\n\nAetherium: Volatile sky-crystal used in turbines.\n",
        )
        .unwrap();

        let mut checker = JinraiSpellChecker::from_parts(None, Some(personal_path.clone()));
        assert!(!checker.is_word_correct("Kaelith"));
        assert!(!checker.is_word_correct("Vaeloria"));
        assert!(!checker.is_word_correct("Aetherium"));

        // Attach workspace -> auto-harvests characters.md & glossary.md
        checker.set_workspace_root(Some(&ws));
        assert!(checker.is_word_correct("Kaelith"));
        assert!(checker.is_word_correct("Vaeloria"));
        assert!(checker.is_word_correct("Aetherium"));
        assert!(checker.project_term_count() >= 3);

        // Near-miss Project Typo detection & #1 suggestion promotion
        let pm = checker
            .find_project_typo_match("Kaelit")
            .expect("expected Project Typo match for Kaelit -> Kaelith");
        assert_eq!(pm.display, "Kaelith");
        assert_eq!(pm.source_rel, "characters.md");
        let suggs = checker.suggest("Kaelit", 3);
        assert_eq!(suggs.first().map(String::as_str), Some("Kaelith"));

        // Scoped Workspace dictionary persists to <ws>/.jinrai/dictionary.txt
        assert!(!checker.is_word_correct("zylophone"));
        checker.learn_workspace("zylophone").unwrap();
        assert!(checker.is_word_correct("zylophone"));
        let ws_dict = ws.join(".jinrai").join("dictionary.txt");
        assert!(ws_dict.exists());
        assert!(std::fs::read_to_string(&ws_dict).unwrap().contains("zylophone"));
        // Global dictionary file must NOT be polluted by workspace learn
        assert!(!personal_path.exists());

        // Session-only ignore disappears on clear_session_ignores()
        assert!(!checker.is_word_correct("florbish"));
        checker.ignore_for_session("florbish");
        assert!(checker.is_word_correct("florbish"));
        checker.clear_session_ignores();
        assert!(!checker.is_word_correct("florbish"));

        // Detaching workspace unloads workspace & project terms cleanly
        checker.set_workspace_root(None);
        assert!(!checker.is_word_correct("zylophone"));
        assert!(!checker.is_word_correct("Kaelith"));

        // Re-attaching workspace reloads <ws>/.jinrai/dictionary.txt automatically
        checker.set_workspace_root(Some(&ws));
        assert!(checker.is_word_correct("zylophone"));

        // Format-aware smart-skip (#20): YAML keys, JSON keys, XML tags, formulas, code fences, URLs
        let yaml = "xzykey_bad: This sentense is checked.\n";
        let yaml_bad: Vec<&str> = checker
            .check_text_for_file(yaml, Some("config.yaml"))
            .into_iter()
            .map(|r| &yaml[r])
            .collect();
        assert_eq!(yaml_bad, vec!["sentense"]);

        let json = r#"{"xzykey": "Another speling error"}"#;
        let json_bad: Vec<&str> = checker
            .check_text_for_file(json, Some("data.json"))
            .into_iter()
            .map(|r| &json[r])
            .collect();
        assert_eq!(json_bad, vec!["speling"]);

        let xml = "<xzytag attr=\"xzyattr\">Hello speling world</xzytag>";
        let xml_bad: Vec<&str> = checker
            .check_text_for_file(xml, Some("note.xml"))
            .into_iter()
            .map(|r| &xml[r])
            .collect();
        assert_eq!(xml_bad, vec!["speling"]);

        let md = "Check `xzyinline` and @budget.xlsx::Sheet.column[xzycol] and =VLOOKUP(A1,B2:C9,2,FALSE) plus speling.\n```rust\nlet xzycode = 1;\n```\n";
        let md_bad: Vec<&str> = checker
            .check_text_for_file(md, Some("notes.md"))
            .into_iter()
            .map(|r| &md[r])
            .collect();
        assert_eq!(md_bad, vec!["speling"]);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn phase_1_4b_quoted_punctuation_and_tech_whitelist() {
        let aff = "SET UTF-8\nTRY esianrtolcdugmphbyfvkwz\n";
        let dic = "8\nHello\nworld\nquoted\nsentence\ninside\nparens\ndoc\ncheck\n";
        let dict = spellbook::Dictionary::new(aff, dic).unwrap();
        let checker = JinraiSpellChecker::from_parts(Some(dict), None);

        // Typos immediately before closing quotes/parens at end of sentence must be caught
        let sample = "Hello \"speling.\" And (recieve.)";
        let bad: Vec<&str> = checker
            .check_text(sample)
            .into_iter()
            .map(|r| &sample[r])
            .collect();
        assert_eq!(bad, vec!["speling", "recieve"]);

        // Newly whitelisted tech/creative terms must never be flagged
        for ok in ["docx", "xlsx", "pptx", "sdxl", "ocr", "flux", "moss"] {
            assert!(
                checker.is_word_correct(ok),
                "expected {ok:?} to be whitelisted"
            );
        }
    }
}
