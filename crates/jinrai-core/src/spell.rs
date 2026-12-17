use std::collections::HashSet;
use std::ops::Range;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use directories::ProjectDirs;

/// Built-in tech / AI / Jinrai terms that should never be flagged as misspellings.
const TECH_WHITELIST: &[&str] = &[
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
    dirs.extend([
        PathBuf::from("/usr/share/hunspell"),
        PathBuf::from("/usr/share/myspell/dicts"),
        PathBuf::from("/usr/share/myspell"),
        PathBuf::from("/Library/Spelling"),
        PathBuf::from("/opt/homebrew/share/hunspell"),
        PathBuf::from("/usr/local/share/hunspell"),
    ]);
    let names = ["en_US", "en_US-large", "en_GB"];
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

/// Pure-Rust Hunspell spellchecker with personal `~/.config/jinrai/dictionary.txt` support.
pub struct JinraiSpellChecker {
    dict: Option<spellbook::Dictionary>,
    personal: HashSet<String>,
    whitelist: HashSet<&'static str>,
    personal_path: Option<PathBuf>,
}

impl JinraiSpellChecker {
    pub fn load_default() -> Self {
        let personal_path = default_personal_dictionary_path().ok();
        let dict = find_hunspell_dict_pair().and_then(|(aff_p, dic_p)| {
            let aff = std::fs::read_to_string(&aff_p).ok()?;
            let dic = std::fs::read_to_string(&dic_p).ok()?;
            spellbook::Dictionary::new(&aff, &dic).ok()
        });
        Self::from_parts(dict, personal_path)
    }

    pub fn from_parts(
        dict: Option<spellbook::Dictionary>,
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
        Self {
            dict,
            personal,
            whitelist,
            personal_path,
        }
    }

    pub fn has_dictionary(&self) -> bool {
        self.dict.is_some()
    }

    pub fn is_word_correct(&self, word: &str) -> bool {
        let low = word.to_lowercase();
        if self.whitelist.contains(low.as_str()) || self.personal.contains(&low) {
            return true;
        }
        match &self.dict {
            Some(d) => d.check(word) || d.check(&low),
            None => true,
        }
    }

    /// Returns UTF-8 byte ranges of misspelled words in `text`, in ascending order.
    /// Skips URLs, file paths, slash commands, numbers, ALL_CAPS acronyms, and camelCase identifiers.
    pub fn check_text(&self, text: &str) -> Vec<Range<usize>> {
        if self.dict.is_none() || text.trim().is_empty() {
            return Vec::new();
        }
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
            let tok = &text[tok_start..i];
            // Skip slash commands, URLs, file paths, flags, emails, or code with underscores/digits
            if tok.starts_with('/')
                || tok.starts_with("http://")
                || tok.starts_with("https://")
                || tok.starts_with("file://")
                || tok.starts_with("~/")
                || tok.starts_with("--")
                || tok.contains("://")
                || tok.contains('@')
                || tok.contains('/')
                || tok.contains('_')
                || tok.contains('.') && !tok.ends_with('.') && !tok.ends_with("...")
            {
                continue;
            }

            // Scan alphabetic/apostrophe word runs inside the token
            let mut inner = tok_start;
            while inner < i {
                let Some(ch) = text[inner..i].chars().next() else {
                    break;
                };
                if !ch.is_alphabetic() {
                    inner += ch.len_utf8();
                    continue;
                }
                let w_start = inner;
                while inner < i {
                    let Some(c) = text[inner..i].chars().next() else {
                        break;
                    };
                    if c.is_alphabetic() || c == '\'' || c == '’' {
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
        let Some(dict) = &self.dict else {
            return Vec::new();
        };
        let mut suggestions = Vec::new();
        dict.suggest(word, &mut suggestions);
        suggestions.truncate(limit);
        suggestions
    }

    pub fn learn(&mut self, word: &str) -> Result<()> {
        let w = word.trim();
        if w.is_empty() {
            return Ok(());
        }
        let low = w.to_lowercase();
        if !self.personal.insert(low) {
            return Ok(());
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spellchecker_detects_typos_skips_tech_and_learns() {
        let dir = std::env::temp_dir().join(format!("jinrai_spell_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let personal_path = dir.join("dictionary.txt");

        let mut checker = JinraiSpellChecker::from_parts(
            find_hunspell_dict_pair().and_then(|(a, d)| {
                let aff = std::fs::read_to_string(a).ok()?;
                let dic = std::fs::read_to_string(d).ok()?;
                spellbook::Dictionary::new(&aff, &dic).ok()
            }),
            Some(personal_path.clone()),
        );

        if checker.has_dictionary() {
            let text = "Ollama VRAM camelCase /compact teh recieve https://jinr.ai";
            let bad = checker.check_text(text);
            let bad_words: Vec<&str> = bad.iter().map(|r| &text[r.clone()]).collect();
            assert_eq!(bad_words, vec!["teh", "recieve"]);

            let suggs = checker.suggest("recieve", 5);
            assert!(
                suggs.iter().any(|s| s == "receive"),
                "expected 'receive' in suggestions: {suggs:?}"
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
}
