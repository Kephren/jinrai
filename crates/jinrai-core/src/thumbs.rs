use anyhow::{Context, Result, anyhow};
use directories::ProjectDirs;
use image::imageops::FilterType;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Reads image pixel dimensions `(width, height)` from file headers without decoding full pixels.
pub fn read_image_dimensions(path: &Path) -> Option<(u32, u32)> {
    image::image_dimensions(path).ok()
}

pub fn default_thumbs_cache_dir() -> Result<PathBuf> {
    let proj = ProjectDirs::from("ai", "jinr", "jinrai")
        .ok_or_else(|| anyhow!("could not resolve OS cache directory for jinrai"))?;
    let dir = proj.cache_dir().join("thumbs");
    std::fs::create_dir_all(&dir)
        .with_context(|| format!("failed to create thumbs dir {}", dir.display()))?;
    Ok(dir)
}

/// Returns the cached thumbnail path if already generated, or generates a resized PNG thumbnail
/// bounded to `max_px` (width/height) inside `cache_dir`. Leaves originals untouched.
pub fn ensure_thumbnail(src: &Path, cache_dir: &Path, max_px: u32) -> Result<PathBuf> {
    let max_px = max_px.clamp(96, 1200);
    let meta = std::fs::metadata(src)
        .with_context(|| format!("missing image file {}", src.display()))?;
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);

    let mut hasher = DefaultHasher::new();
    src.to_string_lossy().hash(&mut hasher);
    mtime_ns.hash(&mut hasher);
    meta.len().hash(&mut hasher);
    max_px.hash(&mut hasher);
    let key = format!("{:016x}_{max_px}.png", hasher.finish());

    std::fs::create_dir_all(cache_dir)?;
    let dst = cache_dir.join(key);
    if dst.is_file() {
        return Ok(dst);
    }

    let img = image::open(src)
        .with_context(|| format!("failed to decode image {}", src.display()))?;
    if img.width() <= max_px && img.height() <= max_px {
        return Ok(src.to_path_buf());
    }
    let resized = img.resize(max_px, max_px, FilterType::Triangle);
    let tmp = dst.with_extension("png.tmp");
    resized
        .save_with_format(&tmp, image::ImageFormat::Png)
        .with_context(|| format!("failed to save thumbnail {}", tmp.display()))?;
    std::fs::rename(&tmp, &dst)?;
    Ok(dst)
}

/// Non-blocking cache lookup: returns the cached thumbnail path if it already exists on disk.
pub fn lookup_cached_thumbnail(src: &Path, cache_dir: &Path, max_px: u32) -> Option<PathBuf> {
    let max_px = max_px.clamp(96, 1200);
    let meta = std::fs::metadata(src).ok()?;
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);

    let mut hasher = DefaultHasher::new();
    src.to_string_lossy().hash(&mut hasher);
    mtime_ns.hash(&mut hasher);
    meta.len().hash(&mut hasher);
    max_px.hash(&mut hasher);
    let dst = cache_dir.join(format!("{:016x}_{max_px}.png", hasher.finish()));
    dst.is_file().then_some(dst)
}

/// Extracts local `file://` image paths from a Markdown transcript so they can be pre-thumbnailed in background.
pub fn extract_local_file_paths(markdown: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut rest = markdown;
    while let Some(pos) = rest.find("file://") {
        let after = &rest[pos + 7..];
        let end = after
            .find(|c: char| matches!(c, ')' | ']' | '"' | '\'' | ' ' | '\n' | '\r' | '\t'))
            .unwrap_or(after.len());
        let raw_path = &after[..end];
        let low = raw_path.to_ascii_lowercase();
        if low.ends_with(".png")
            || low.ends_with(".jpg")
            || low.ends_with(".jpeg")
            || low.ends_with(".webp")
        {
            let p = PathBuf::from(raw_path);
            if !out.contains(&p) {
                out.push(p);
            }
        }
        rest = &after[end..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};
    use tempfile::TempDir;

    #[test]
    fn generates_and_caches_resized_thumbnail() {
        let dir = TempDir::new().unwrap();
        let src = dir.path().join("big.png");
        let cache = dir.path().join("thumbs");
        let img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::new(800, 600);
        img.save(&src).unwrap();

        assert!(lookup_cached_thumbnail(&src, &cache, 320).is_none());
        let thumb1 = ensure_thumbnail(&src, &cache, 320).unwrap();
        assert!(thumb1.is_file());
        let dims = image::image_dimensions(&thumb1).unwrap();
        assert_eq!(dims, (320, 240));

        // Second call hits cache instantly
        let cached = lookup_cached_thumbnail(&src, &cache, 320).unwrap();
        assert_eq!(cached, thumb1);
    }

    #[test]
    fn extracts_local_image_paths_deduped() {
        let md = "[![a](file:///tmp/x.png)](file:///tmp/x.png) [folder](file:///tmp) ![b](file:///tmp/y.webp)";
        let paths = extract_local_file_paths(md);
        assert_eq!(paths, vec![PathBuf::from("/tmp/x.png"), PathBuf::from("/tmp/y.webp")]);
    }
}
