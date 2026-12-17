use anyhow::{Context, Result, anyhow};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use similar::{ChangeTag, TextDiff};
use std::path::{Component, Path, PathBuf};

pub const ALLOWED_EXTENSIONS: &[&str] = &[
    "md", "markdown", "txt", "rst", "org", "log", "json", "yaml", "yml", "toml", "csv", "tsv",
    "ini", "conf", "xml",
];

pub const MAX_WORKSPACE_FILE_BYTES: u64 = 1_048_576; // 1 MiB
pub const BACKUP_DIR_NAME: &str = ".jinrai-backups";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkspaceMode {
    Approval,
    Yolo,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceFileEntry {
    pub rel: String,
    pub size_bytes: u64,
    pub est_tokens: usize,
}

#[derive(Debug, Clone)]
pub struct DiffSummary {
    pub unified: String,
    pub added: usize,
    pub removed: usize,
}

fn is_allowed_extension(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    ALLOWED_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str())
}

fn has_hidden_component(rel: &Path) -> bool {
    rel.components().any(|c| match c {
        Component::Normal(os) => os.to_string_lossy().starts_with('.'),
        _ => false,
    })
}

/// Strictly validates and resolves `rel_path` inside `root` for allowed Markdown/text/data files.
/// Blocks `..`, absolute escapes, symlinks leaving `root`, hidden dotfiles/dotdirs, and code files.
pub fn resolve_workspace_path(
    root: &Path,
    rel_path: &str,
    must_exist: bool,
) -> Result<(PathBuf, String)> {
    let canon_root = root
        .canonicalize()
        .with_context(|| format!("workspace root does not exist: {}", root.display()))?;
    let trimmed = rel_path.trim().trim_start_matches('/');
    if trimmed.is_empty() {
        return Err(anyhow!("empty workspace file path"));
    }
    let rel = Path::new(trimmed);
    if rel.is_absolute()
        || rel
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::RootDir | Component::Prefix(_)))
    {
        return Err(anyhow!("path traversal outside workspace is blocked: {trimmed}"));
    }
    if has_hidden_component(rel) {
        return Err(anyhow!("hidden files/folders are blocked in workspace: {trimmed}"));
    }
    if !is_allowed_extension(rel) {
        return Err(anyhow!(
            "unsupported file type (allowed: Markdown, text, and data files): {trimmed}"
        ));
    }

    let joined = canon_root.join(rel);
    if joined.exists() || joined.symlink_metadata().is_ok() {
        let canon_target = joined
            .canonicalize()
            .with_context(|| format!("failed to canonicalize {trimmed}"))?;
        if !canon_target.starts_with(&canon_root) {
            return Err(anyhow!("symlink escape outside workspace is blocked: {trimmed}"));
        }
        if canon_target.is_dir() {
            return Err(anyhow!("target is a directory, not a file: {trimmed}"));
        }
        let rel_posix = canon_target
            .strip_prefix(&canon_root)?
            .to_string_lossy()
            .replace('\\', "/");
        return Ok((canon_target, rel_posix));
    }

    if must_exist {
        return Err(anyhow!("workspace file not found: {trimmed}"));
    }

    // Walk nearest existing ancestor to ensure no symlinked directory points outside root
    let mut ancestor = joined.parent();
    while let Some(anc) = ancestor {
        if anc.exists() {
            let canon_anc = anc.canonicalize()?;
            if !canon_anc.starts_with(&canon_root) {
                return Err(anyhow!("ancestor symlink escapes workspace: {trimmed}"));
            }
            break;
        }
        ancestor = anc.parent();
    }

    let rel_posix = rel.to_string_lossy().replace('\\', "/");
    Ok((joined, rel_posix))
}

pub fn list_workspace_files(root: &Path, max_files: usize) -> Result<Vec<WorkspaceFileEntry>> {
    let canon_root = root.canonicalize()?;
    let mut entries = Vec::new();
    collect_files(&canon_root, &canon_root, max_files, &mut entries)?;
    entries.sort_by(|a, b| a.rel.to_lowercase().cmp(&b.rel.to_lowercase()));
    Ok(entries)
}

fn collect_files(
    root: &Path,
    dir: &Path,
    max_files: usize,
    out: &mut Vec<WorkspaceFileEntry>,
) -> Result<()> {
    if out.len() >= max_files {
        return Ok(());
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Ok(());
    };
    for item in rd.flatten() {
        if out.len() >= max_files {
            break;
        }
        let path = item.path();
        let name = item.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            collect_files(root, &path, max_files, out)?;
        } else if meta.is_file() && is_allowed_extension(&path) {
            if let Ok(rel) = path.strip_prefix(root) {
                let size_bytes = meta.len();
                out.push(WorkspaceFileEntry {
                    rel: rel.to_string_lossy().replace('\\', "/"),
                    size_bytes,
                    est_tokens: (size_bytes as usize) / 4,
                });
            }
        }
    }
    Ok(())
}

pub fn read_workspace_file(root: &Path, rel_path: &str) -> Result<(String, String)> {
    let (canon, rel_posix) = resolve_workspace_path(root, rel_path, true)?;
    let meta = std::fs::metadata(&canon)?;
    if meta.len() > MAX_WORKSPACE_FILE_BYTES {
        return Err(anyhow!(
            "file exceeds 1 MiB workspace limit ({} bytes): {rel_posix}",
            meta.len()
        ));
    }
    let content = std::fs::read_to_string(&canon)
        .with_context(|| format!("failed to read UTF-8 file {rel_posix}"))?;
    Ok((rel_posix, content))
}

pub fn write_workspace_file(
    root: &Path,
    rel_path: &str,
    new_content: &str,
    create_backup: bool,
) -> Result<(String, DiffSummary)> {
    let (target, rel_posix) = resolve_workspace_path(root, rel_path, false)?;
    let old_content = if target.is_file() {
        std::fs::read_to_string(&target).unwrap_or_default()
    } else {
        String::new()
    };

    if create_backup && target.is_file() && old_content != new_content {
        let backup_root = root.canonicalize()?.join(BACKUP_DIR_NAME);
        std::fs::create_dir_all(&backup_root)?;
        let safe_name = rel_posix.replace('/', "__");
        let ts = Utc::now().format("%Y%m%d_%H%M%S");
        let backup_path = backup_root.join(format!("{ts}_{safe_name}"));
        std::fs::write(backup_path, &old_content)?;
    }

    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&target, new_content)
        .with_context(|| format!("failed to write {rel_posix}"))?;
    let diff = unified_diff(&old_content, new_content, &rel_posix);
    Ok((rel_posix, diff))
}

pub fn unified_diff(old: &str, new: &str, rel_label: &str) -> DiffSummary {
    let diff = TextDiff::from_lines(old, new);
    let mut added = 0usize;
    let mut removed = 0usize;
    for change in diff.iter_all_changes() {
        match change.tag() {
            ChangeTag::Insert => added += 1,
            ChangeTag::Delete => removed += 1,
            ChangeTag::Equal => {}
        }
    }
    let unified = diff
        .unified_diff()
        .context_radius(3)
        .header(&format!("a/{rel_label}"), &format!("b/{rel_label}"))
        .to_string();
    DiffSummary {
        unified,
        added,
        removed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn jail_blocks_traversal_hidden_and_code_files() {
        let dir = TempDir::new().unwrap();
        assert!(resolve_workspace_path(dir.path(), "../escape.md", false).is_err());
        assert!(resolve_workspace_path(dir.path(), ".secret.md", false).is_err());
        assert!(resolve_workspace_path(dir.path(), ".git/config.md", false).is_err());
        assert!(resolve_workspace_path(dir.path(), "script.py", false).is_err());
        assert!(resolve_workspace_path(dir.path(), "main.rs", false).is_err());
        assert!(resolve_workspace_path(dir.path(), "notes/plan.md", false).is_ok());
    }

    #[test]
    fn write_backup_list_and_diff_roundtrip() {
        let dir = TempDir::new().unwrap();
        let (rel, diff1) =
            write_workspace_file(dir.path(), "roadmap.md", "# Roadmap\n- Phase 0\n", true).unwrap();
        assert_eq!(rel, "roadmap.md");
        assert_eq!(diff1.added, 2);

        let (_, diff2) = write_workspace_file(
            dir.path(),
            "roadmap.md",
            "# Roadmap\n- Phase 0\n- Phase 1\n",
            true,
        )
        .unwrap();
        assert_eq!(diff2.added, 1);
        assert_eq!(diff2.removed, 0);
        assert!(diff2.unified.contains("+- Phase 1"));

        let files = list_workspace_files(dir.path(), 100).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].rel, "roadmap.md");

        let backups: Vec<_> = std::fs::read_dir(dir.path().join(BACKUP_DIR_NAME))
            .unwrap()
            .flatten()
            .collect();
        assert_eq!(backups.len(), 1);
    }
}
