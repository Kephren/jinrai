//! Pure-Rust Keep-a-Changelog parser and search filter for Jinr.ai's embedded `CHANGELOG.md`.

/// A single bulleted entry inside a changelog subsection (e.g., `Added`, `Fixed`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangelogItem {
    /// Optional bold lead-in title (extracted from `- **Title:** Body`).
    pub lead: Option<String>,
    /// Remaining description text with light inline markdown syntax stripped for clean UI display.
    pub body: String,
}

/// A subsection under a release heading (`Highlights`, `Added`, `Changed`, `Fixed`, etc.).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangelogSection {
    pub heading: String,
    pub items: Vec<ChangelogItem>,
}

/// One release entry (`## [0.28.248] — 2026-12-25` or `## [Unreleased]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangelogRelease {
    pub version: String,
    pub date: Option<String>,
    pub is_unreleased: bool,
    pub sections: Vec<ChangelogSection>,
}

impl ChangelogRelease {
    pub fn item_count(&self) -> usize {
        self.sections.iter().map(|s| s.items.len()).sum()
    }
}

/// Parse a Keep-a-Changelog formatted Markdown string into structured release cards.
///
/// Empty `## [Unreleased]` sections are omitted automatically so shipped builds show
/// only populated entries.
pub fn parse_changelog(md: &str) -> Vec<ChangelogRelease> {
    let mut releases: Vec<ChangelogRelease> = Vec::new();
    let mut current_release: Option<ChangelogRelease> = None;
    let mut current_section: Option<ChangelogSection> = None;

    let flush_section = |rel: &mut Option<ChangelogRelease>, sec: &mut Option<ChangelogSection>| {
        if let (Some(r), Some(s)) = (rel.as_mut(), sec.take()) {
            if !s.items.is_empty() {
                r.sections.push(s);
            }
        }
    };

    let flush_release = |out: &mut Vec<ChangelogRelease>,
                         rel: &mut Option<ChangelogRelease>,
                         sec: &mut Option<ChangelogSection>| {
        flush_section(rel, sec);
        if let Some(r) = rel.take() {
            if !r.sections.is_empty() {
                out.push(r);
            }
        }
    };

    for raw_line in md.lines() {
        let line = raw_line.trim();

        if let Some(rest) = line.strip_prefix("## ") {
            flush_release(&mut releases, &mut current_release, &mut current_section);
            if let Some((version, date)) = parse_release_heading(rest) {
                let is_unreleased = version.eq_ignore_ascii_case("unreleased");
                current_release = Some(ChangelogRelease {
                    version,
                    date,
                    is_unreleased,
                    sections: Vec::new(),
                });
            }
            continue;
        }

        if let Some(rest) = line.strip_prefix("### ") {
            if current_release.is_some() {
                flush_section(&mut current_release, &mut current_section);
                let heading = rest.trim().to_string();
                if !heading.is_empty() {
                    current_section = Some(ChangelogSection {
                        heading,
                        items: Vec::new(),
                    });
                }
            }
            continue;
        }

        if let Some(bullet) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            if let Some(sec) = current_section.as_mut() {
                if let Some(item) = parse_changelog_item(bullet) {
                    sec.items.push(item);
                }
            }
        }
    }

    flush_release(&mut releases, &mut current_release, &mut current_section);
    releases
}

/// Filter parsed changelog releases by a case-insensitive multi-token search query.
///
/// If all query tokens match a release's version/date header (e.g. `"0.28"` or `"2026-12-25"`),
/// all sections and items in that release are retained; otherwise only matching items are kept.
pub fn filter_changelog(releases: &[ChangelogRelease], query: &str) -> Vec<ChangelogRelease> {
    let tokens: Vec<String> = query
        .split_whitespace()
        .map(|t| t.trim().to_ascii_lowercase())
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.is_empty() {
        return releases.to_vec();
    }

    let mut out = Vec::new();
    for rel in releases {
        let header_hay = format!(
            "{} {}",
            rel.version.to_ascii_lowercase(),
            rel.date.as_deref().unwrap_or("").to_ascii_lowercase()
        );
        if tokens.iter().all(|tok| header_hay.contains(tok.as_str())) {
            out.push(rel.clone());
            continue;
        }

        let mut matched_sections = Vec::new();
        for sec in &rel.sections {
            let sec_lc = sec.heading.to_ascii_lowercase();
            let matched_items: Vec<ChangelogItem> = sec
                .items
                .iter()
                .filter(|item| {
                    let item_hay = format!(
                        "{} {} {} {}",
                        header_hay,
                        sec_lc,
                        item.lead.as_deref().unwrap_or("").to_ascii_lowercase(),
                        item.body.to_ascii_lowercase()
                    );
                    tokens.iter().all(|tok| item_hay.contains(tok.as_str()))
                })
                .cloned()
                .collect();
            if !matched_items.is_empty() {
                matched_sections.push(ChangelogSection {
                    heading: sec.heading.clone(),
                    items: matched_items,
                });
            }
        }

        if !matched_sections.is_empty() {
            out.push(ChangelogRelease {
                version: rel.version.clone(),
                date: rel.date.clone(),
                is_unreleased: rel.is_unreleased,
                sections: matched_sections,
            });
        }
    }
    out
}

/// Extract the raw Markdown body for a specific `## [<version>]` section from `CHANGELOG.md`.
pub fn extract_release_notes_markdown(md: &str, version: &str) -> Option<String> {
    let target_prefix = format!("## [{version}]");
    let mut in_section = false;
    let mut lines: Vec<&str> = Vec::new();

    for line in md.lines() {
        if line.starts_with("## [") {
            if in_section {
                break;
            }
            if line.starts_with(&target_prefix) {
                in_section = true;
                continue;
            }
        }
        if in_section {
            lines.push(line);
        }
    }

    let joined = lines.join("\n").trim().to_string();
    if joined.is_empty() {
        None
    } else {
        Some(joined)
    }
}

fn parse_release_heading(rest: &str) -> Option<(String, Option<String>)> {
    let trimmed = rest.trim();
    if let Some(after_open) = trimmed.strip_prefix('[') {
        let close = after_open.find(']')?;
        let version = after_open[..close].trim().to_string();
        if version.is_empty() {
            return None;
        }
        let trailing = after_open[close + 1..].trim();
        let date = trailing
            .trim_start_matches(['—', '–', '-', ' '])
            .trim()
            .to_string();
        let date = if date.is_empty() { None } else { Some(date) };
        Some((version, date))
    } else if !trimmed.is_empty() {
        Some((trimmed.to_string(), None))
    } else {
        None
    }
}

fn parse_changelog_item(bullet: &str) -> Option<ChangelogItem> {
    let trimmed = bullet.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Some(after_bold) = trimmed.strip_prefix("**") {
        if let Some(end_bold) = after_bold.find("**") {
            let raw_lead = after_bold[..end_bold].trim();
            let rest = after_bold[end_bold + 2..].trim();
            let lead = raw_lead.trim_end_matches(':').trim();
            let body = rest.strip_prefix(':').unwrap_or(rest).trim();
            if !lead.is_empty() && !body.is_empty() {
                return Some(ChangelogItem {
                    lead: Some(clean_inline_markdown(lead)),
                    body: clean_inline_markdown(body),
                });
            }
        }
    }

    Some(ChangelogItem {
        lead: None,
        body: clean_inline_markdown(trimmed),
    })
}

fn clean_inline_markdown(text: &str) -> String {
    text.replace("**", "")
        .replace("````", "")
        .replace("```", "")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"# Changelog

## [Unreleased]

## [0.28.248] — 2026-12-25

### Highlights
- **Foldable Timeline:** Scrub across session milestones and queue items.

### Fixed
- **Card Clipping:** Fixed vertical sizing on render cards.

## [0.27.237] — 2026-12-23

### Added
- **Living Active Prompt:** Keeps manual edits synchronized with LLM context.
"#;

    #[test]
    fn parses_releases_and_skips_empty_unreleased() {
        let parsed = parse_changelog(SAMPLE);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].version, "0.28.248");
        assert_eq!(parsed[0].date.as_deref(), Some("2026-12-25"));
        assert!(!parsed[0].is_unreleased);
        assert_eq!(parsed[0].sections.len(), 2);
        assert_eq!(parsed[0].sections[0].heading, "Highlights");
        assert_eq!(
            parsed[0].sections[0].items[0].lead.as_deref(),
            Some("Foldable Timeline")
        );
        assert_eq!(
            parsed[0].sections[0].items[0].body,
            "Scrub across session milestones and queue items."
        );
    }

    #[test]
    fn filters_by_feature_and_by_version() {
        let parsed = parse_changelog(SAMPLE);
        let by_feat = filter_changelog(&parsed, "active prompt");
        assert_eq!(by_feat.len(), 1);
        assert_eq!(by_feat[0].version, "0.27.237");

        let by_ver = filter_changelog(&parsed, "0.28.248");
        assert_eq!(by_ver.len(), 1);
        assert_eq!(by_ver[0].sections.len(), 2);

        let none = filter_changelog(&parsed, "nonexistent_xyz");
        assert!(none.is_empty());
    }

    #[test]
    fn extracts_raw_release_notes_markdown() {
        let notes = extract_release_notes_markdown(SAMPLE, "0.28.248").expect("section");
        assert!(notes.contains("### Highlights"));
        assert!(notes.contains("Foldable Timeline"));
        assert!(!notes.contains("0.27.237"));
        assert!(extract_release_notes_markdown(SAMPLE, "9.9.9").is_none());
    }

    #[test]
    fn parses_real_workspace_changelog() {
        const WORKSPACE_CHANGELOG: &str =
            include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../CHANGELOG.md"));
        let parsed = parse_changelog(WORKSPACE_CHANGELOG);
        assert!(
            parsed.len() >= 20,
            "expected full phase backfill in CHANGELOG.md, got {} releases",
            parsed.len()
        );
        assert!(
            parsed.iter().any(|r| r.version == "0.28.248"),
            "expected 0.28.248 in CHANGELOG.md"
        );
        let notes = extract_release_notes_markdown(WORKSPACE_CHANGELOG, "0.28.248")
            .expect("0.28.248 notes");
        assert!(notes.contains("Foldable Horizontal Timeline"));
    }
}
