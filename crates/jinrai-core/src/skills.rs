use crate::config::JinraiConfig;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillEntry {
    pub name: String,
    pub description: String,
    pub path: PathBuf,
    pub est_tokens: usize,
    pub body: String,
    pub auto_feature: Option<String>,
}

pub fn parse_skill_file(path: &Path) -> Option<SkillEntry> {
    if !path.is_file() {
        return None;
    }
    let raw = std::fs::read_to_string(path).ok()?;
    let (mut name, mut description, body) = split_frontmatter(&raw);
    if name.is_empty() {
        let fname = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();
        if matches!(fname.as_str(), "skill.md" | "skills.md") {
            name = path
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
                .unwrap_or("skill")
                .to_string();
        } else {
            name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("skill")
                .to_string();
        }
    }
    if description.is_empty() {
        description = body
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty() && !l.starts_with('#'))
            .unwrap_or("")
            .chars()
            .take(120)
            .collect();
    }
    let est_tokens = if body.is_empty() {
        0
    } else {
        (body.len() / 4).max(1)
    };
    Some(SkillEntry {
        name,
        description,
        path: path.to_path_buf(),
        est_tokens,
        body,
        auto_feature: None,
    })
}

fn split_frontmatter(raw: &str) -> (String, String, String) {
    let trimmed = raw.trim_start_matches('\u{feff}');
    if let Some(rest) = trimmed
        .strip_prefix("---\n")
        .or_else(|| trimmed.strip_prefix("---\r\n"))
        && let Some(end_idx) = rest.find("\n---")
    {
        let fm = &rest[..end_idx];
        let after = &rest[end_idx + 4..];
        let body = after.trim_start_matches(['\r', '\n']).trim().to_string();
        let mut name = String::new();
        let mut desc = String::new();
        for line in fm.lines() {
            let l = line.trim();
            if let Some(v) = l.strip_prefix("name:") {
                name = v.trim().trim_matches('"').trim_matches('\'').to_string();
            } else if let Some(v) = l.strip_prefix("description:") {
                desc = v.trim().trim_matches('"').trim_matches('\'').to_string();
            }
        }
        return (name, desc, body);
    }
    (String::new(), String::new(), trimmed.trim().to_string())
}

pub fn bundled_skills_dir() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("skills"));
            candidates.push(dir.join("../Resources/skills"));
            candidates.push(dir.join("../share/jinrai/skills"));
            candidates.push(dir.join("../../skills"));
            candidates.push(dir.join("../../../skills"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("skills"));
    }
    if let Some(home) = std::env::var_os("HOME") {
        candidates.push(PathBuf::from(home).join(".local/share/jinrai/skills"));
    }
    candidates.push(PathBuf::from("/usr/share/jinrai/skills"));
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../skills"));

    candidates
        .into_iter()
        .find(|p| p.is_dir() && p.join("comfyui/SKILL.md").is_file())
}

/// Bundled feature skills that are auto-attached by feature toggles (Workspace / Diffusion / Online)
/// rather than listed as manual toggleable skills in the Skills Manager.
const AUTO_MANAGED_BUNDLED_SKILLS: &[&str] = &["workspace", "comfyui", "web-search", "image-search"];

pub fn discover_user_skills() -> Vec<SkillEntry> {
    let mut dirs = Vec::new();
    if let Ok(cfg_dir) = JinraiConfig::default_config_dir() {
        dirs.push(cfg_dir.join("skills"));
    }
    if let Some(home) = std::env::var_os("HOME") {
        let h = PathBuf::from(home);
        dirs.push(h.join(".agents/skills"));
        dirs.push(h.join(".config/ollama-gui/skills"));
    }
    let mut found = discover_skills_in_dirs(&dirs);
    let mut seen_names: HashSet<String> = found
        .iter()
        .map(|s| s.name.trim().to_ascii_lowercase())
        .collect();

    // Also include optional bundled skills packaged with Jinr.ai (e.g. moss, qwen-image, clean-markdown),
    // skipping the 4 auto-managed feature skills and deferring to any user-overridden skill of the same name.
    if let Some(bundled_dir) = bundled_skills_dir() {
        for entry in discover_skills_in_dirs(&[bundled_dir]) {
            let folder_key = entry
                .path
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let name_key = entry.name.trim().to_ascii_lowercase();
            if AUTO_MANAGED_BUNDLED_SKILLS.contains(&folder_key.as_str())
                || AUTO_MANAGED_BUNDLED_SKILLS.contains(&name_key.as_str())
            {
                continue;
            }
            if seen_names.insert(name_key) {
                found.push(entry);
            }
        }
        found.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    }
    found
}

pub fn discover_skills_in_dirs(dirs: &[PathBuf]) -> Vec<SkillEntry> {
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut seen_names: HashSet<String> = HashSet::new();
    let mut found = Vec::new();

    for base in dirs {
        if !base.is_dir() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(base) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|ent| ent.path())).collect();
        paths.sort();

        for p in paths {
            if p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("md"))
                    .unwrap_or(false)
            {
                let canon = std::fs::canonicalize(&p).unwrap_or(p.clone());
                if seen.insert(canon)
                    && let Some(entry) = parse_skill_file(&p)
                    && seen_names.insert(entry.name.trim().to_ascii_lowercase())
                {
                    found.push(entry);
                }
            } else if p.is_dir() {
                for fname in ["SKILL.md", "SKILLS.md", "skill.md", "skills.md"] {
                    let cand = p.join(fname);
                    if cand.is_file() {
                        let canon = std::fs::canonicalize(&cand).unwrap_or(cand.clone());
                        if seen.insert(canon)
                            && let Some(entry) = parse_skill_file(&cand)
                            && seen_names.insert(entry.name.trim().to_ascii_lowercase())
                        {
                            found.push(entry);
                        }
                        break;
                    }
                }
            }
        }
    }
    found.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    found
}

pub fn auto_feature_skills(
    online_enabled: bool,
    comfy_enabled: bool,
    workspace_enabled: bool,
) -> Vec<SkillEntry> {
    let Some(base) = bundled_skills_dir() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let specs: &[(bool, &str, &str)] = &[
        (workspace_enabled, "Workspace", "workspace/SKILL.md"),
        (comfy_enabled, "Diffusion", "comfyui/SKILL.md"),
        (online_enabled, "Online", "web-search/SKILL.md"),
        (online_enabled, "Online", "image-search/SKILL.md"),
    ];
    for &(enabled, label, rel) in specs {
        if !enabled {
            continue;
        }
        let p = base.join(rel);
        if let Some(mut entry) = parse_skill_file(&p) {
            entry.auto_feature = Some(label.to_string());
            out.push(entry);
        }
    }
    out
}

/// Returns `true` for Diffusion / image-prompt-crafting skills (both the auto-loaded
/// `comfyui` skill and manual prompt-enhancer skills like `moss` or `qwen-image`) that should
/// only ride along on image-related turns so they never hijack normal chat, document edits, or
/// web searches.
pub fn is_diffusion_prompt_skill(entry: &SkillEntry) -> bool {
    if entry
        .auto_feature
        .as_deref()
        .is_some_and(|f| f.eq_ignore_ascii_case("Diffusion"))
    {
        return true;
    }
    let name = entry.name.trim().to_ascii_lowercase();
    let folder = entry
        .path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let desc = entry.description.to_ascii_lowercase();

    matches!(
        name.as_str(),
        "comfyui" | "moss" | "qwen-image" | "moss-image-prompt-enhancer" | "qwen-image-prompt-enhancer"
    ) || matches!(folder.as_str(), "comfyui" | "moss" | "qwen-image")
        || name.contains("image-prompt")
        || name.contains("prompt-enhancer")
        || name.contains("comfyui")
        || (desc.contains("caption prompt")
            && (desc.contains("image") || desc.contains("moss") || desc.contains("qwen")))
}

pub fn build_effective_skill_system_message(
    manual_paths: &[String],
    online_enabled: bool,
    comfy_enabled: bool,
    workspace_enabled: bool,
) -> Option<(String, usize)> {
    build_effective_skill_system_message_scoped(
        manual_paths,
        online_enabled,
        comfy_enabled,
        workspace_enabled,
        true,
    )
}

/// Intent-scoped skill builder: when `include_diffusion_skills` is `false` (e.g. normal `Chat`,
/// `WebSearch`, or `WorkspaceEdit` turns), Diffusion/image-prompt-enhancer skills (`comfyui`,
/// `moss`, `qwen-image`) are withheld for that turn while all general/writing/workspace/search
/// skills remain active.
pub fn build_effective_skill_system_message_scoped(
    manual_paths: &[String],
    online_enabled: bool,
    comfy_enabled: bool,
    workspace_enabled: bool,
    include_diffusion_skills: bool,
) -> Option<(String, usize)> {
    build_effective_skill_system_message_for_turn(
        manual_paths,
        online_enabled,
        comfy_enabled,
        workspace_enabled,
        include_diffusion_skills,
        None,
    )
}

/// Phase 1.4C turn-aware skill builder:
/// - Scopes `workspace_skill_enabled` strictly so `skills/workspace/SKILL.md` (`jinrai-file`
///   full-file rewrite instructions) never conflicts with `TablePatch`, `StructuredSplice`,
///   `ComfyDraw`, or `WebSearch` turns.
/// - When `preferred_diffusion_skill` is `Some("moss")` or `Some("qwen-image")`, withholds the
///   opposing prompt-enhancer skill so both conflicting style guides are never injected together.
pub fn build_effective_skill_system_message_for_turn(
    manual_paths: &[String],
    online_enabled: bool,
    comfy_enabled: bool,
    workspace_skill_enabled: bool,
    include_diffusion_skills: bool,
    preferred_diffusion_skill: Option<&str>,
) -> Option<(String, usize)> {
    let mut sections = Vec::new();
    let mut total_tokens = 0usize;
    let mut seen_names: HashSet<String> = HashSet::new();

    for raw_p in manual_paths {
        let p = Path::new(raw_p);
        if let Some(entry) = parse_skill_file(p)
            && !entry.body.is_empty()
        {
            if !include_diffusion_skills && is_diffusion_prompt_skill(&entry) {
                continue;
            }
            if include_diffusion_skills
                && let Some(pref) = preferred_diffusion_skill
            {
                let name_low = entry.name.trim().to_ascii_lowercase();
                let folder_low = entry
                    .path
                    .parent()
                    .and_then(|p| p.file_name())
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let is_moss = name_low.contains("moss") || folder_low == "moss";
                let is_qwen = name_low.contains("qwen") || folder_low == "qwen-image";
                if (pref == "moss" && is_qwen) || (pref == "qwen-image" && is_moss) {
                    continue;
                }
            }
            seen_names.insert(entry.name.trim().to_lowercase());
            total_tokens += entry.est_tokens;
            sections.push(format!("## Skill: {}\n\n{}", entry.name, entry.body));
        }
    }

    for entry in auto_feature_skills(
        online_enabled,
        comfy_enabled && include_diffusion_skills,
        workspace_skill_enabled,
    ) {
        let key = entry.name.trim().to_lowercase();
        if seen_names.contains(&key) || entry.body.is_empty() {
            continue;
        }
        seen_names.insert(key);
        total_tokens += entry.est_tokens;
        sections.push(format!("## Skill: {}\n\n{}", entry.name, entry.body));
    }

    if sections.is_empty() {
        return None;
    }
    let content = format!(
        "Follow the active skill instructions below for this session:\n\n{}",
        sections.join("\n\n---\n\n")
    );
    Some((content, total_tokens))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn parses_skill_frontmatter_and_auto_enables_bundled_skills() {
        let dir = TempDir::new().unwrap();
        let sub = dir.path().join("my-custom");
        std::fs::create_dir_all(&sub).unwrap();
        let skill_path = sub.join("SKILL.md");
        std::fs::write(
            &skill_path,
            "---\nname: custom-writer\ndescription: Crisp technical prose\n---\n\nAlways be concise.",
        )
        .unwrap();

        let found = discover_skills_in_dirs(&[dir.path().to_path_buf()]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "custom-writer");
        assert_eq!(found[0].description, "Crisp technical prose");
        assert_eq!(found[0].body, "Always be concise.");

        // Auto skills turn on strictly with toggles
        let none = auto_feature_skills(false, false, false);
        assert!(none.is_empty());

        let online_only = auto_feature_skills(true, false, false);
        assert_eq!(online_only.len(), 2);

        let (sys_msg, tok) = build_effective_skill_system_message(
            &[skill_path.to_string_lossy().to_string()],
            false,
            true,
            false,
        )
        .unwrap();
        assert!(sys_msg.contains("## Skill: custom-writer"));
        assert!(sys_msg.contains("Always be concise."));
        assert!(tok > 0);

        // Optional bundled skills (moss, qwen-image, clean-markdown) are packaged and discoverable
        // while the 4 auto-managed feature skills stay excluded from the manual toggle list.
        let discovered = discover_user_skills();
        let names: Vec<String> = discovered.iter().map(|s| s.name.clone()).collect();
        assert!(
            names.iter().any(|n| n == "moss-image-prompt-enhancer"),
            "expected bundled moss skill in {names:?}"
        );
        assert!(
            names.iter().any(|n| n == "qwen-image-prompt-enhancer"),
            "expected bundled qwen-image skill in {names:?}"
        );
        assert!(
            names.iter().any(|n| n == "clean-markdown"),
            "expected bundled clean-markdown skill in {names:?}"
        );
        assert!(!names.iter().any(|n| n == "comfyui"));
        assert!(!names.iter().any(|n| n == "workspace"));
        assert_eq!(
            names
                .iter()
                .filter(|n| n.as_str() == "moss-image-prompt-enhancer")
                .count(),
            1
        );

        // Intent-scoped skill builder: withhold diffusion prompt-enhancers on non-image turns
        // while preserving general manual skills!
        let moss_dir = dir.path().join("moss");
        std::fs::create_dir_all(&moss_dir).unwrap();
        let moss_path = moss_dir.join("SKILL.md");
        std::fs::write(
            &moss_path,
            "---\nname: moss-image-prompt-enhancer\ndescription: Craft caption prompts for MOSS-Image\n---\n\nRewrite user text into a visual caption.",
        )
        .unwrap();
        let manual = vec![
            skill_path.to_string_lossy().to_string(),
            moss_path.to_string_lossy().to_string(),
        ];
        let (chat_msg, _) =
            build_effective_skill_system_message_scoped(&manual, false, true, false, false)
                .unwrap();
        assert!(chat_msg.contains("custom-writer"));
        assert!(!chat_msg.contains("moss-image-prompt-enhancer"));
        assert!(!chat_msg.contains("ComfyUI Prompt Drafting"));

        let (img_msg, _) =
            build_effective_skill_system_message_scoped(&manual, false, true, false, true)
                .unwrap();
        assert!(img_msg.contains("custom-writer"));
        assert!(img_msg.contains("moss-image-prompt-enhancer"));
    }
}
