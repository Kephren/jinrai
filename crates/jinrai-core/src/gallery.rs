//! Phase 20: Pure-Rust PNG `tEXt`/`iTXt` ComfyUI metadata extractor, Deck gallery scanner,
//! A/B metadata diffing, recoverable `.trash/` lifecycle, and `/deck matrix` spec parser.

use anyhow::{Context, Result, anyhow};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::comfy::{COMFY_DEFAULT_ASPECT_RATIOS, expand_tilde_path};
use crate::prompt_engine::sanitize_session_folder;
use crate::thumbs::lookup_cached_thumbnail;

pub const DECK_TRASH_DIR_NAME: &str = ".trash";
/// Number of newest items whose PNG header metadata is eagerly parsed during a scan;
/// older items are parsed lazily as the user paginates or inspects them.
pub const DECK_EAGER_META_LIMIT: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeckScope {
    Session,
    Starred,
    All,
    Trash,
}

impl DeckScope {
    pub fn label(self) -> &'static str {
        match self {
            Self::Session => "Session",
            Self::Starred => "Favorites",
            Self::All => "All",
            Self::Trash => "Trash",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatrixAxis {
    Seeds,
    Workflows,
    AspectRatios,
}

impl MatrixAxis {
    pub fn label(self) -> &'static str {
        match self {
            Self::Seeds => "Seeds",
            Self::Workflows => "Workflows",
            Self::AspectRatios => "Aspect Ratios",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatrixRunSpec {
    pub axis: MatrixAxis,
    pub values: Vec<String>,
    pub seed_count: usize,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PngComfyMeta {
    pub width: u32,
    pub height: u32,
    pub workflow: String,
    pub prompt_text: String,
    pub negative_text: String,
    pub seed: Option<u64>,
    pub steps: Option<u32>,
    pub cfg: Option<f64>,
    pub sampler: Option<String>,
    pub scheduler: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DeckItem {
    /// Absolute path on disk (inside `output_dir/<Session>/` or `output_dir/.trash/`).
    pub path: PathBuf,
    /// Pre-generated disk thumbnail path for Grid view, or `None` while lazy background
    /// thumbnail generation is pending (never blocks the UI thread decoding full PNGs!).
    pub thumb_path: Option<PathBuf>,
    /// Stable relative key under `output_dir` (e.g. `Test/moss_20261220_01.png`), used for SQLite stars.
    pub rel_key: String,
    /// Original session folder name (parsed from parent dir or `.trash/<Session>__<file>`).
    pub session_folder: String,
    pub filename: String,
    pub mtime_secs: u64,
    pub size_bytes: u64,
    pub starred: bool,
    pub in_trash: bool,
    pub meta_loaded: bool,
    pub meta: PngComfyMeta,
}

impl DeckItem {
    pub fn summary_line(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if !self.meta.workflow.is_empty() {
            parts.push(self.meta.workflow.clone());
        }
        if self.meta.width > 0 && self.meta.height > 0 {
            parts.push(format!("{}×{}", self.meta.width, self.meta.height));
        }
        if let Some(seed) = self.meta.seed {
            parts.push(format!("seed {seed}"));
        }
        if let Some(steps) = self.meta.steps {
            parts.push(format!("{steps} steps"));
        }
        if let Some(cfg) = self.meta.cfg {
            parts.push(format!("cfg {:.1}", cfg));
        }
        if let Some(ref s) = self.meta.sampler {
            let sched = self
                .meta
                .scheduler
                .as_deref()
                .map(|sc| format!("/{sc}"))
                .unwrap_or_default();
            parts.push(format!("{s}{sched}"));
        }
        if parts.is_empty() {
            self.filename.clone()
        } else {
            parts.join(" • ")
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeckMetaDiffEntry {
    pub field: &'static str,
    pub left: String,
    pub right: String,
}

/// Pure-Rust PNG header + `tEXt`/`iTXt` chunk scanner that skips `IDAT` image bytes completely.
/// Extracts ComfyUI's embedded `prompt` node graph + dimensions in `<0.2 ms` per image.
pub fn extract_png_comfy_meta(path: &Path) -> PngComfyMeta {
    let mut meta = PngComfyMeta::default();
    if let Some(fname) = path.file_name().and_then(|s| s.to_str()) {
        meta.workflow = infer_workflow_from_filename(fname);
    }

    let Ok(mut f) = File::open(path) else {
        return meta;
    };
    let mut sig = [0u8; 8];
    if f.read_exact(&mut sig).is_err() || sig != *b"\x89PNG\r\n\x1a\n" {
        if let Ok((w, h)) = image::image_dimensions(path) {
            meta.width = w;
            meta.height = h;
        }
        return meta;
    }

    let mut prompt_json_raw: Option<String> = None;
    let mut workflow_json_raw: Option<String> = None;

    loop {
        let mut hdr = [0u8; 8];
        if f.read_exact(&mut hdr).is_err() {
            break;
        }
        let len = u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]) as u64;
        let ctype = [hdr[4], hdr[5], hdr[6], hdr[7]];

        match &ctype {
            b"IHDR" if len >= 8 => {
                let mut ihdr = [0u8; 8];
                if f.read_exact(&mut ihdr).is_ok() {
                    meta.width = u32::from_be_bytes([ihdr[0], ihdr[1], ihdr[2], ihdr[3]]);
                    meta.height = u32::from_be_bytes([ihdr[4], ihdr[5], ihdr[6], ihdr[7]]);
                }
                let rem = (len - 8) + 4; // remaining bytes + CRC
                if f.seek(SeekFrom::Current(rem as i64)).is_err() {
                    break;
                }
            }
            b"tEXt" if len <= 2_000_000 => {
                let mut buf = vec![0u8; len as usize];
                if f.read_exact(&mut buf).is_err() {
                    break;
                }
                let _ = f.seek(SeekFrom::Current(4)); // CRC
                if let Some(nul) = buf.iter().position(|&b| b == 0) {
                    let key = String::from_utf8_lossy(&buf[..nul]).to_ascii_lowercase();
                    let val = String::from_utf8_lossy(&buf[nul + 1..]).to_string();
                    if key == "prompt" {
                        prompt_json_raw = Some(val);
                    } else if key == "workflow" {
                        workflow_json_raw = Some(val);
                    }
                }
            }
            b"iTXt" if len <= 2_000_000 => {
                let mut buf = vec![0u8; len as usize];
                if f.read_exact(&mut buf).is_err() {
                    break;
                }
                let _ = f.seek(SeekFrom::Current(4)); // CRC
                if let Some((key, val)) = parse_uncompressed_itxt(&buf) {
                    if key == "prompt" {
                        prompt_json_raw = Some(val);
                    } else if key == "workflow" {
                        workflow_json_raw = Some(val);
                    }
                }
            }
            b"IEND" => break,
            _ => {
                // Skip IDAT and any other chunk payload + 4-byte CRC in O(1) seek
                if f.seek(SeekFrom::Current((len + 4) as i64)).is_err() {
                    break;
                }
            }
        }
    }

    if let Some(raw) = prompt_json_raw.as_deref()
        && let Ok(val) = serde_json::from_str::<Value>(raw)
    {
        populate_meta_from_comfy_prompt_graph(&val, &mut meta);
    } else if let Some(raw) = workflow_json_raw.as_deref()
        && let Ok(val) = serde_json::from_str::<Value>(raw)
    {
        populate_meta_from_comfy_prompt_graph(&val, &mut meta);
    }

    meta
}

fn parse_uncompressed_itxt(buf: &[u8]) -> Option<(String, String)> {
    // Format: keyword \0 compression_flag(1) compression_method(1) lang_tag \0 translated_kw \0 text
    let nul1 = buf.iter().position(|&b| b == 0)?;
    let key = String::from_utf8_lossy(&buf[..nul1]).to_ascii_lowercase();
    if nul1 + 3 >= buf.len() {
        return None;
    }
    let comp_flag = buf[nul1 + 1];
    if comp_flag != 0 {
        return None;
    }
    let rest = &buf[nul1 + 3..];
    let nul2 = rest.iter().position(|&b| b == 0)?;
    let rest2 = &rest[nul2 + 1..];
    let nul3 = rest2.iter().position(|&b| b == 0)?;
    let text = String::from_utf8_lossy(&rest2[nul3 + 1..]).to_string();
    Some((key, text))
}

fn infer_workflow_from_filename(filename: &str) -> String {
    let clean = filename
        .split_once("__")
        .map(|(_, rest)| rest)
        .unwrap_or(filename);
    let stem = Path::new(clean)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(clean);
    // Pattern: `<workflow>_YYYYMMDD_HHMMSS_01`
    let parts: Vec<&str> = stem.split('_').collect();
    if parts.len() >= 4 {
        let last = parts[parts.len() - 1];
        let time = parts[parts.len() - 2];
        let date = parts[parts.len() - 3];
        if date.len() == 8
            && date.chars().all(|c| c.is_ascii_digit())
            && time.len() == 6
            && time.chars().all(|c| c.is_ascii_digit())
            && last.chars().all(|c| c.is_ascii_digit())
        {
            return parts[..parts.len() - 3].join("_");
        }
    }
    String::new()
}

fn populate_meta_from_comfy_prompt_graph(graph: &Value, meta: &mut PngComfyMeta) {
    let Some(obj) = graph.as_object() else {
        return;
    };
    let mut positive_candidates: Vec<(usize, String)> = Vec::new();
    let mut negative_candidates: Vec<String> = Vec::new();

    for node in obj.values() {
        let class_type = node
            .get("class_type")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        let title = node
            .get("_meta")
            .and_then(|m| m.get("title"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        let Some(inputs) = node.get("inputs").and_then(Value::as_object) else {
            continue;
        };

        // Sampler parameters
        if class_type.contains("sampler") || inputs.contains_key("sampler_name") || inputs.contains_key("steps") {
            if meta.seed.is_none() {
                meta.seed = inputs
                    .get("seed")
                    .or_else(|| inputs.get("noise_seed"))
                    .and_then(Value::as_u64);
            }
            if meta.steps.is_none() {
                meta.steps = inputs.get("steps").and_then(Value::as_u64).map(|v| v as u32);
            }
            if meta.cfg.is_none() {
                meta.cfg = inputs.get("cfg").and_then(Value::as_f64);
            }
            if meta.sampler.is_none() {
                meta.sampler = inputs
                    .get("sampler_name")
                    .and_then(Value::as_str)
                    .map(str::to_string);
            }
            if meta.scheduler.is_none() {
                meta.scheduler = inputs
                    .get("scheduler")
                    .and_then(Value::as_str)
                    .map(str::to_string);
            }
        }
        // Standalone seed node (e.g. RandomNoise / Seed)
        if meta.seed.is_none() && (class_type.contains("noise") || class_type.contains("seed")) {
            meta.seed = inputs
                .get("noise_seed")
                .or_else(|| inputs.get("seed"))
                .and_then(Value::as_u64);
        }

        // Prompt text nodes
        for field in ["text", "prompt", "string", "value"] {
            if let Some(txt) = inputs.get(field).and_then(Value::as_str) {
                let trimmed = txt.trim();
                if trimmed.len() < 4 {
                    continue;
                }
                if title.contains("negative") || class_type.contains("negative") {
                    negative_candidates.push(trimmed.to_string());
                } else if class_type.contains("cliptextencode")
                    || class_type.contains("prompt")
                    || title.contains("positive")
                    || title.contains("prompt")
                {
                    let prio = if title.contains("positive") { 2 } else { 1 };
                    positive_candidates.push((prio, trimmed.to_string()));
                }
            }
        }
    }

    if !positive_candidates.is_empty() {
        positive_candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.len().cmp(&a.1.len())));
        meta.prompt_text = positive_candidates.remove(0).1;
    }
    if let Some(neg) = negative_candidates.into_iter().next() {
        meta.negative_text = neg;
    }
}

/// Computes a clean diff list containing ONLY the fields that differ between Render A and Render B.
pub fn diff_deck_items(a: &DeckItem, b: &DeckItem) -> Vec<DeckMetaDiffEntry> {
    let mut diffs = Vec::new();
    let wf_a = if a.meta.workflow.is_empty() { "—" } else { &a.meta.workflow };
    let wf_b = if b.meta.workflow.is_empty() { "—" } else { &b.meta.workflow };
    if wf_a != wf_b {
        diffs.push(DeckMetaDiffEntry {
            field: "workflow",
            left: wf_a.to_string(),
            right: wf_b.to_string(),
        });
    }
    let dim_a = format!("{}×{}", a.meta.width, a.meta.height);
    let dim_b = format!("{}×{}", b.meta.width, b.meta.height);
    if dim_a != dim_b {
        diffs.push(DeckMetaDiffEntry {
            field: "size",
            left: dim_a,
            right: dim_b,
        });
    }
    if a.meta.seed != b.meta.seed {
        diffs.push(DeckMetaDiffEntry {
            field: "seed",
            left: a.meta.seed.map(|s| s.to_string()).unwrap_or_else(|| "—".into()),
            right: b.meta.seed.map(|s| s.to_string()).unwrap_or_else(|| "—".into()),
        });
    }
    if a.meta.steps != b.meta.steps {
        diffs.push(DeckMetaDiffEntry {
            field: "steps",
            left: a.meta.steps.map(|s| s.to_string()).unwrap_or_else(|| "—".into()),
            right: b.meta.steps.map(|s| s.to_string()).unwrap_or_else(|| "—".into()),
        });
    }
    let cfg_differs = match (a.meta.cfg, b.meta.cfg) {
        (Some(x), Some(y)) => (x - y).abs() > 0.01,
        (None, None) => false,
        _ => true,
    };
    if cfg_differs {
        diffs.push(DeckMetaDiffEntry {
            field: "cfg",
            left: a.meta.cfg.map(|v| format!("{v:.1}")).unwrap_or_else(|| "—".into()),
            right: b.meta.cfg.map(|v| format!("{v:.1}")).unwrap_or_else(|| "—".into()),
        });
    }
    if a.meta.sampler != b.meta.sampler || a.meta.scheduler != b.meta.scheduler {
        let fmt = |s: &Option<String>, sc: &Option<String>| match (s, sc) {
            (Some(a), Some(b)) => format!("{a}/{b}"),
            (Some(a), None) => a.clone(),
            _ => "—".into(),
        };
        diffs.push(DeckMetaDiffEntry {
            field: "sampler",
            left: fmt(&a.meta.sampler, &a.meta.scheduler),
            right: fmt(&b.meta.sampler, &b.meta.scheduler),
        });
    }
    if a.meta.prompt_text.trim() != b.meta.prompt_text.trim() {
        let clip = |s: &str| {
            let t = s.trim();
            if t.is_empty() {
                "—".to_string()
            } else if t.chars().count() > 48 {
                format!("{}…", t.chars().take(48).collect::<String>())
            } else {
                t.to_string()
            }
        };
        diffs.push(DeckMetaDiffEntry {
            field: "prompt",
            left: clip(&a.meta.prompt_text),
            right: clip(&b.meta.prompt_text),
        });
    }
    diffs
}

pub fn is_supported_image_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .is_some_and(|e| matches!(e.as_str(), "png" | "jpg" | "jpeg" | "webp"))
}

/// Copies one or more external image files (or immediate image files inside dropped folders)
/// into the active session's Deck Gallery folder (`<output_dir>/<session_slug>/`) using
/// collision-safe filenames so existing renders are never overwritten.
///
/// If a source image already resides inside the target session folder, it is returned as-is
/// without creating a redundant copy.
pub fn import_images_into_session_gallery(
    output_dir_raw: &str,
    active_session_name: &str,
    sources: &[PathBuf],
) -> anyhow::Result<Vec<PathBuf>> {
    const MAX_IMPORT_BATCH: usize = 100;
    let base_dir = expand_tilde_path(output_dir_raw);
    let session_slug = sanitize_session_folder(active_session_name);
    let dest_dir = base_dir.join(&session_slug);
    std::fs::create_dir_all(&dest_dir)?;

    let mut candidates: Vec<PathBuf> = Vec::new();
    for src in sources {
        if candidates.len() >= MAX_IMPORT_BATCH {
            break;
        }
        if src.is_file() && is_supported_image_ext(src) {
            candidates.push(src.clone());
        } else if src.is_dir()
            && let Ok(entries) = std::fs::read_dir(src)
        {
            let mut dir_imgs: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file() && is_supported_image_ext(p))
                .collect();
            dir_imgs.sort();
            for p in dir_imgs {
                if candidates.len() >= MAX_IMPORT_BATCH {
                    break;
                }
                candidates.push(p);
            }
        }
    }

    let canon_dest = std::fs::canonicalize(&dest_dir).unwrap_or_else(|_| dest_dir.clone());
    let mut imported: Vec<PathBuf> = Vec::new();
    for src in candidates {
        // Already inside this session's gallery folder? Keep without duplicating.
        if let Ok(canon_src) = std::fs::canonicalize(&src)
            && canon_src.parent().is_some_and(|p| p == canon_dest)
        {
            imported.push(canon_src);
            continue;
        }
        let stem = src
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("imported_image");
        let ext = src
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("png")
            .to_ascii_lowercase();
        let mut dst = dest_dir.join(format!("{stem}.{ext}"));
        let mut suffix = 2u32;
        while dst.exists() {
            dst = dest_dir.join(format!("{stem}_{suffix}.{ext}"));
            suffix += 1;
        }
        std::fs::copy(&src, &dst)?;
        imported.push(dst);
    }
    Ok(imported)
}

/// Scans rendered images in `output_dir` for the requested [`DeckScope`], returning newest-first
/// items with cached thumbnails and parsed PNG metadata.
pub fn scan_deck_items(
    output_dir_raw: &str,
    active_session_name: &str,
    scope: DeckScope,
    starred_keys: &HashSet<String>,
    thumbs_dir: Option<&Path>,
    thumb_px: u32,
    meta_cache: &mut HashMap<(PathBuf, u64, u64), PngComfyMeta>,
) -> Vec<DeckItem> {
    let base_dir = expand_tilde_path(output_dir_raw);
    if !base_dir.is_dir() {
        return Vec::new();
    }
    let session_slug = sanitize_session_folder(active_session_name);
    let mut raw_files: Vec<(PathBuf, String, String, bool)> = Vec::new(); // (abs, rel_key, session_folder, in_trash)

    match scope {
        DeckScope::Trash => {
            let trash_dir = base_dir.join(DECK_TRASH_DIR_NAME);
            if let Ok(entries) = std::fs::read_dir(&trash_dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if !p.is_file() || !is_supported_image_ext(&p) {
                        continue;
                    }
                    let fname = p
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_string();
                    let (orig_sess, orig_name) = fname
                        .split_once("__")
                        .map(|(s, f)| (sanitize_session_folder(s), f.to_string()))
                        .unwrap_or_else(|| (session_slug.clone(), fname.clone()));
                    // Trash is strictly per-session so Session A never sees or deletes Session B's trashed renders.
                    if orig_sess != session_slug {
                        continue;
                    }
                    let rel_key = format!("{orig_sess}/{orig_name}");
                    raw_files.push((p, rel_key, orig_sess, true));
                }
            }
        }
        DeckScope::Session | DeckScope::Starred => {
            // Both Session and Favorites are strictly scoped to the active session's folder.
            // Cross-session browsing remains available explicitly via `DeckScope::All`.
            let sess_dir = base_dir.join(&session_slug);
            if let Ok(entries) = std::fs::read_dir(&sess_dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if !p.is_file() || !is_supported_image_ext(&p) {
                        continue;
                    }
                    let fname = p
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_string();
                    let rel_key = format!("{session_slug}/{fname}");
                    raw_files.push((p, rel_key, session_slug.clone(), false));
                }
            }
        }
        DeckScope::All => {
            if let Ok(top_entries) = std::fs::read_dir(&base_dir) {
                for entry in top_entries.flatten() {
                    let p = entry.path();
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.starts_with('.') {
                        continue; // skip .trash and hidden dirs
                    }
                    if p.is_file() && is_supported_image_ext(&p) {
                        raw_files.push((p, name.clone(), "Root".to_string(), false));
                    } else if p.is_dir()
                        && let Ok(sub) = std::fs::read_dir(&p)
                    {
                        for child in sub.flatten() {
                            let cp = child.path();
                            if !cp.is_file() || !is_supported_image_ext(&cp) {
                                continue;
                            }
                            let fname = cp
                                .file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("")
                                .to_string();
                            let rel_key = format!("{name}/{fname}");
                            raw_files.push((cp, rel_key, name.clone(), false));
                        }
                    }
                }
            }
        }
    }

    // Phase 1: Pure `stat()` pass only (zero file reads, zero image decodes!) so sorting
    // newest-first across thousands of renders finishes in a few milliseconds.
    struct RawEntry {
        abs_path: PathBuf,
        rel_key: String,
        sess_folder: String,
        filename: String,
        mtime_secs: u64,
        size_bytes: u64,
        starred: bool,
        in_trash: bool,
    }
    let mut entries = Vec::with_capacity(raw_files.len());
    for (abs_path, rel_key, sess_folder, in_trash) in raw_files {
        let starred = starred_keys.contains(&rel_key);
        if scope == DeckScope::Starred && !starred {
            continue;
        }
        let Ok(fs_meta) = std::fs::metadata(&abs_path) else {
            continue;
        };
        let mtime_secs = fs_meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let size_bytes = fs_meta.len();
        let filename = abs_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        entries.push(RawEntry {
            abs_path,
            rel_key,
            sess_folder,
            filename,
            mtime_secs,
            size_bytes,
            starred,
            in_trash,
        });
    }

    entries.sort_by(|a, b| {
        b.mtime_secs
            .cmp(&a.mtime_secs)
            .then_with(|| b.filename.cmp(&a.filename))
    });

    // Phase 2: Check disk thumbnail cache ONLY (never decode/resize images here!) and
    // parse PNG tEXt metadata eagerly ONLY for the newest `DECK_EAGER_META_LIMIT` items
    // (plus anything already cached). Older items hydrate lazily on pagination/inspect.
    let clamped_px = thumb_px.clamp(160, 480);
    let mut items = Vec::with_capacity(entries.len());
    for (idx, e) in entries.into_iter().enumerate() {
        let cache_key = (e.abs_path.clone(), e.mtime_secs, e.size_bytes);
        let (meta_loaded, comfy_meta) = if let Some(cached) = meta_cache.get(&cache_key) {
            (true, cached.clone())
        } else if idx < DECK_EAGER_META_LIMIT {
            let parsed = extract_png_comfy_meta(&e.abs_path);
            meta_cache.insert(cache_key, parsed.clone());
            (true, parsed)
        } else {
            (false, PngComfyMeta::default())
        };

        let thumb_path = thumbs_dir
            .and_then(|td| lookup_cached_thumbnail(&e.abs_path, td, clamped_px))
            .or_else(|| (e.size_bytes <= 150_000).then(|| e.abs_path.clone()));

        items.push(DeckItem {
            path: e.abs_path,
            thumb_path,
            rel_key: e.rel_key,
            session_folder: e.sess_folder,
            filename: e.filename,
            mtime_secs: e.mtime_secs,
            size_bytes: e.size_bytes,
            starred: e.starred,
            in_trash: e.in_trash,
            meta_loaded,
            meta: comfy_meta,
        });
    }

    items
}

/// Counts images currently sitting in `output_dir/.trash/` across all sessions.
pub fn count_deck_trash(output_dir_raw: &str) -> usize {
    let trash_dir = expand_tilde_path(output_dir_raw).join(DECK_TRASH_DIR_NAME);
    std::fs::read_dir(&trash_dir)
        .ok()
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().is_file() && is_supported_image_ext(&e.path()))
                .count()
        })
        .unwrap_or(0)
}

/// Counts trashed images in `output_dir/.trash/` belonging to `active_session_name`.
pub fn count_deck_trash_for_session(output_dir_raw: &str, active_session_name: &str) -> usize {
    let session_slug = sanitize_session_folder(active_session_name);
    let trash_dir = expand_tilde_path(output_dir_raw).join(DECK_TRASH_DIR_NAME);
    std::fs::read_dir(&trash_dir)
        .ok()
        .map(|rd| {
            rd.flatten()
                .filter(|e| {
                    let p = e.path();
                    if !p.is_file() || !is_supported_image_ext(&p) {
                        return false;
                    }
                    let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                    match fname.split_once("__") {
                        Some((s, _)) => sanitize_session_folder(s) == session_slug,
                        None => false,
                    }
                })
                .count()
        })
        .unwrap_or(0)
}

/// Moves a rendered image safely into `<output_dir>/.trash/<Session>__<filename>` (recoverable!).
pub fn trash_deck_image(output_dir_raw: &str, image_path: &Path) -> Result<PathBuf> {
    let base_dir = expand_tilde_path(output_dir_raw)
        .canonicalize()
        .with_context(|| format!("output_dir not found: {output_dir_raw}"))?;
    let canon_img = image_path
        .canonicalize()
        .with_context(|| format!("image not found: {}", image_path.display()))?;
    if !canon_img.starts_with(&base_dir) {
        return Err(anyhow!("refusing to trash file outside ComfyUI output_dir"));
    }
    let rel = canon_img
        .strip_prefix(&base_dir)
        .map_err(|_| anyhow!("path strip failed"))?;
    let fname = canon_img
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| anyhow!("invalid image filename"))?;
    let sess = rel
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("Default");
    let trash_dir = base_dir.join(DECK_TRASH_DIR_NAME);
    std::fs::create_dir_all(&trash_dir)?;
    let mut dest = trash_dir.join(format!("{sess}__{fname}"));
    if dest.exists() {
        let stem = Path::new(fname).file_stem().and_then(|s| s.to_str()).unwrap_or("img");
        let ext = Path::new(fname).extension().and_then(|s| s.to_str()).unwrap_or("png");
        let mut n = 2usize;
        while dest.exists() {
            dest = trash_dir.join(format!("{sess}__{stem}_{n}.{ext}"));
            n += 1;
        }
    }
    std::fs::rename(&canon_img, &dest)
        .or_else(|_| {
            std::fs::copy(&canon_img, &dest)?;
            std::fs::remove_file(&canon_img)
        })
        .with_context(|| format!("failed to move {} to trash", canon_img.display()))?;
    Ok(dest)
}

/// Restores a trashed image from `<output_dir>/.trash/<Session>__<filename>` back into `<output_dir>/<Session>/<filename>`.
pub fn restore_trashed_deck_image(output_dir_raw: &str, trashed_path: &Path) -> Result<PathBuf> {
    let base_dir = expand_tilde_path(output_dir_raw)
        .canonicalize()
        .with_context(|| format!("output_dir not found: {output_dir_raw}"))?;
    let trash_dir = base_dir.join(DECK_TRASH_DIR_NAME).canonicalize()?;
    let canon_src = trashed_path.canonicalize()?;
    if !canon_src.starts_with(&trash_dir) {
        return Err(anyhow!("file is not inside Deck Trash"));
    }
    let fname = canon_src
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| anyhow!("invalid trash filename"))?;
    let (sess, orig_name) = fname
        .split_once("__")
        .map(|(s, f)| (sanitize_session_folder(s), f.to_string()))
        .unwrap_or_else(|| ("Default".to_string(), fname.to_string()));
    let target_dir = base_dir.join(&sess);
    std::fs::create_dir_all(&target_dir)?;
    let mut dest = target_dir.join(&orig_name);
    if dest.exists() {
        let stem = Path::new(&orig_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("img");
        let ext = Path::new(&orig_name)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("png");
        let mut n = 2usize;
        while dest.exists() {
            dest = target_dir.join(format!("{stem}_restored_{n}.{ext}"));
            n += 1;
        }
    }
    std::fs::rename(&canon_src, &dest).or_else(|_| {
        std::fs::copy(&canon_src, &dest)?;
        std::fs::remove_file(&canon_src)
    })?;
    Ok(dest)
}

/// Permanently deletes a single trashed image inside `<output_dir>/.trash/`.
/// Refuses any path outside `.trash/` or non-image files. Returns the original filename.
pub fn delete_trashed_deck_image(output_dir_raw: &str, trashed_path: &Path) -> Result<String> {
    let base_dir = expand_tilde_path(output_dir_raw)
        .canonicalize()
        .with_context(|| format!("output_dir not found: {output_dir_raw}"))?;
    let trash_dir = base_dir
        .join(DECK_TRASH_DIR_NAME)
        .canonicalize()
        .with_context(|| "Deck Trash directory not found")?;
    let canon_src = trashed_path
        .canonicalize()
        .with_context(|| format!("trashed image not found: {}", trashed_path.display()))?;
    if !canon_src.starts_with(&trash_dir) {
        return Err(anyhow!("refusing to permanently delete file outside Deck Trash"));
    }
    if !canon_src.is_file() || !is_supported_image_ext(&canon_src) {
        return Err(anyhow!("target is not a supported trashed image file"));
    }
    let fname = canon_src
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| anyhow!("invalid trash filename"))?;
    let orig_name = fname
        .split_once("__")
        .map(|(_, f)| f.to_string())
        .unwrap_or_else(|| fname.to_string());
    std::fs::remove_file(&canon_src)
        .with_context(|| format!("failed to permanently delete {}", canon_src.display()))?;
    Ok(orig_name)
}

/// Permanently deletes every image inside `<output_dir>/.trash/`. Returns count deleted.
pub fn empty_deck_trash(output_dir_raw: &str) -> Result<usize> {
    let trash_dir = expand_tilde_path(output_dir_raw).join(DECK_TRASH_DIR_NAME);
    if !trash_dir.is_dir() {
        return Ok(0);
    }
    let mut deleted = 0usize;
    for entry in std::fs::read_dir(&trash_dir)?.flatten() {
        let p = entry.path();
        if p.is_file() && is_supported_image_ext(&p) && std::fs::remove_file(&p).is_ok() {
            deleted += 1;
        }
    }
    Ok(deleted)
}

/// Permanently deletes only the trashed images inside `<output_dir>/.trash/` belonging to
/// `active_session_name`, leaving every other session's trashed renders untouched.
pub fn empty_deck_trash_for_session(
    output_dir_raw: &str,
    active_session_name: &str,
) -> Result<usize> {
    let session_slug = sanitize_session_folder(active_session_name);
    let trash_dir = expand_tilde_path(output_dir_raw).join(DECK_TRASH_DIR_NAME);
    if !trash_dir.is_dir() {
        return Ok(0);
    }
    let mut deleted = 0usize;
    for entry in std::fs::read_dir(&trash_dir)?.flatten() {
        let p = entry.path();
        if !p.is_file() || !is_supported_image_ext(&p) {
            continue;
        }
        let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
        let belongs = fname
            .split_once("__")
            .is_some_and(|(s, _)| sanitize_session_folder(s) == session_slug);
        if belongs && std::fs::remove_file(&p).is_ok() {
            deleted += 1;
        }
    }
    Ok(deleted)
}

/// Migrates a session's rendered image subfolder (`<output_dir>/<old_slug>/` ->
/// `<output_dir>/<new_slug>/`) and any matching `<output_dir>/.trash/<old_slug>__<file>` entries
/// when a session is renamed so the session's Gallery, Favorites, Trash, and Results image links
/// remain intact. Returns `Ok(Some((old_dir, new_dir, old_slug, new_slug)))` when the folder slug
/// changed and migration was attempted.
pub fn rename_session_image_folder(
    output_dir_raw: &str,
    old_session_name: &str,
    new_session_name: &str,
) -> Result<Option<(PathBuf, PathBuf, String, String)>> {
    let old_slug = sanitize_session_folder(old_session_name);
    let new_slug = sanitize_session_folder(new_session_name);
    if old_slug == new_slug {
        return Ok(None);
    }
    let base_dir = expand_tilde_path(output_dir_raw);
    let old_dir = base_dir.join(&old_slug);
    let new_dir = base_dir.join(&new_slug);

    if old_dir.is_dir() {
        if !new_dir.exists() {
            if std::fs::rename(&old_dir, &new_dir).is_err() {
                std::fs::create_dir_all(&new_dir)?;
                for entry in std::fs::read_dir(&old_dir)?.flatten() {
                    let src = entry.path();
                    if src.is_file()
                        && let Some(name) = src.file_name()
                    {
                        let dst = new_dir.join(name);
                        if !dst.exists() {
                            let _ = std::fs::rename(&src, &dst).or_else(|_| {
                                std::fs::copy(&src, &dst)?;
                                std::fs::remove_file(&src)
                            });
                        }
                    }
                }
                let _ = std::fs::remove_dir(&old_dir);
            }
        } else {
            // Merge without clobbering existing files in destination folder
            for entry in std::fs::read_dir(&old_dir)?.flatten() {
                let src = entry.path();
                if src.is_file()
                    && let Some(name) = src.file_name()
                {
                    let dst = new_dir.join(name);
                    if !dst.exists() {
                        let _ = std::fs::rename(&src, &dst).or_else(|_| {
                            std::fs::copy(&src, &dst)?;
                            std::fs::remove_file(&src)
                        });
                    }
                }
            }
            let _ = std::fs::remove_dir(&old_dir);
        }
    }

    // Also update `<old_slug>__<fname>` prefixes inside `.trash/` so trashed items follow the session
    let trash_dir = base_dir.join(DECK_TRASH_DIR_NAME);
    if trash_dir.is_dir() {
        for entry in std::fs::read_dir(&trash_dir)?.flatten() {
            let src = entry.path();
            if !src.is_file() {
                continue;
            }
            let Some(fname) = src.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if let Some((sess_part, rest)) = fname.split_once("__")
                && sanitize_session_folder(sess_part) == old_slug
            {
                let dst = trash_dir.join(format!("{new_slug}__{rest}"));
                if !dst.exists() {
                    let _ = std::fs::rename(&src, &dst);
                }
            }
        }
    }

    Ok(Some((old_dir, new_dir, old_slug, new_slug)))
}

/// Parses `/deck matrix ...` arguments into a [`MatrixRunSpec`]:
/// - `/deck matrix seeds 3` -> 3 random seeds
/// - `/deck matrix workflows moss,qwen-turbo` -> compare listed workflows
/// - `/deck matrix ar 1:1,3:2,16:9` -> compare listed aspect ratios
pub fn parse_deck_matrix_args(raw: &str) -> Option<MatrixRunSpec> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut parts = trimmed.splitn(2, char::is_whitespace);
    let axis_tok = parts.next()?.trim().to_ascii_lowercase();
    let rest = parts.next().unwrap_or("").trim();

    match axis_tok.as_str() {
        "seed" | "seeds" => {
            let n = rest.parse::<usize>().ok().unwrap_or(3).clamp(2, 4);
            Some(MatrixRunSpec {
                axis: MatrixAxis::Seeds,
                values: Vec::new(),
                seed_count: n,
            })
        }
        "workflow" | "workflows" | "wf" => {
            let vals: Vec<String> = rest
                .split([',', ' '])
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .take(4)
                .collect();
            if vals.is_empty() {
                return None;
            }
            Some(MatrixRunSpec {
                axis: MatrixAxis::Workflows,
                values: vals,
                seed_count: 1,
            })
        }
        "ar" | "aspect" | "ratios" | "ratio" => {
            let vals: Vec<String> = rest
                .split([',', ' '])
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|tok| {
                    COMFY_DEFAULT_ASPECT_RATIOS
                        .iter()
                        .find(|r| r.starts_with(tok) || r.to_ascii_lowercase().contains(&tok.to_ascii_lowercase()))
                        .map(|r| (*r).to_string())
                        .unwrap_or_else(|| tok.to_string())
                })
                .take(4)
                .collect();
            if vals.is_empty() {
                return None;
            }
            Some(MatrixRunSpec {
                axis: MatrixAxis::AspectRatios,
                values: vals,
                seed_count: 1,
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn make_synthetic_png_with_comfy_text(width: u32, height: u32, prompt_json: &str) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"\x89PNG\r\n\x1a\n");

        // IHDR (13 bytes)
        let mut ihdr = Vec::with_capacity(13);
        ihdr.extend_from_slice(&width.to_be_bytes());
        ihdr.extend_from_slice(&height.to_be_bytes());
        ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
        push_chunk(&mut out, b"IHDR", &ihdr);

        // tEXt prompt chunk
        let mut txt = Vec::new();
        txt.extend_from_slice(b"prompt\0");
        txt.extend_from_slice(prompt_json.as_bytes());
        push_chunk(&mut out, b"tEXt", &txt);

        // Dummy IDAT (skipped by our scanner) + IEND
        push_chunk(&mut out, b"IDAT", &[0u8; 16]);
        push_chunk(&mut out, b"IEND", &[]);
        out
    }

    fn push_chunk(out: &mut Vec<u8>, ctype: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(ctype);
        out.extend_from_slice(data);
        out.extend_from_slice(&0u32.to_be_bytes()); // dummy CRC (reader skips CRC)
    }

    #[test]
    fn parses_png_comfy_metadata_diffs_and_trash_restore_empty() {
        let dir = TempDir::new().unwrap();
        let out_dir = dir.path().join("renders");
        let sess_dir = out_dir.join("Test");
        std::fs::create_dir_all(&sess_dir).unwrap();

        let p1 = sess_dir.join("moss_20261220_001000_01.png");
        let p2 = sess_dir.join("qwen-turbo_20261220_001005_01.png");

        let g1 = r#"{"3":{"class_type":"KSampler","inputs":{"seed":4182,"steps":24,"cfg":3.5,"sampler_name":"euler","scheduler":"simple"}},"6":{"class_type":"CLIPTextEncode","_meta":{"title":"Positive Prompt"},"inputs":{"text":"A brass lighthouse in coastal fog"}}}"#;
        let g2 = r#"{"3":{"class_type":"KSampler","inputs":{"seed":9910,"steps":8,"cfg":1.0,"sampler_name":"euler","scheduler":"simple"}},"6":{"class_type":"CLIPTextEncode","_meta":{"title":"Positive Prompt"},"inputs":{"text":"A brass lighthouse in coastal fog"}}}"#;

        std::fs::write(&p1, make_synthetic_png_with_comfy_text(1344, 896, g1)).unwrap();
        std::fs::write(&p2, make_synthetic_png_with_comfy_text(1344, 896, g2)).unwrap();

        let m1 = extract_png_comfy_meta(&p1);
        assert_eq!(m1.width, 1344);
        assert_eq!(m1.height, 896);
        assert_eq!(m1.workflow, "moss");
        assert_eq!(m1.seed, Some(4182));
        assert_eq!(m1.steps, Some(24));
        assert_eq!(m1.cfg, Some(3.5));
        assert_eq!(m1.sampler.as_deref(), Some("euler"));
        assert_eq!(m1.prompt_text, "A brass lighthouse in coastal fog");

        let mut cache = HashMap::new();
        let mut stars = HashSet::new();
        stars.insert("Test/moss_20261220_001000_01.png".to_string());
        let items = scan_deck_items(
            &out_dir.to_string_lossy(),
            "Test",
            DeckScope::Session,
            &stars,
            None,
            320,
            &mut cache,
        );
        assert_eq!(items.len(), 2);

        let a = items.iter().find(|i| i.meta.workflow == "moss").unwrap();
        let b = items.iter().find(|i| i.meta.workflow == "qwen-turbo").unwrap();
        assert!(a.starred);
        assert!(!b.starred);

        let diffs = diff_deck_items(a, b);
        let fields: Vec<&str> = diffs.iter().map(|d| d.field).collect();
        assert!(fields.contains(&"workflow"));
        assert!(fields.contains(&"seed"));
        assert!(fields.contains(&"steps"));
        assert!(fields.contains(&"cfg"));
        assert!(!fields.contains(&"size"), "identical size should not appear in diff");
        assert!(!fields.contains(&"prompt"), "identical prompt should not appear in diff");

        // Trash -> count -> Restore -> Trash -> Empty
        let trashed = trash_deck_image(&out_dir.to_string_lossy(), &p2).unwrap();
        assert!(!p2.exists());
        assert!(trashed.exists());
        assert_eq!(count_deck_trash(&out_dir.to_string_lossy()), 1);

        let restored = restore_trashed_deck_image(&out_dir.to_string_lossy(), &trashed).unwrap();
        assert!(restored.exists());
        assert_eq!(count_deck_trash(&out_dir.to_string_lossy()), 0);

        let trashed2 = trash_deck_image(&out_dir.to_string_lossy(), &restored).unwrap();
        assert!(trashed2.exists());
        let emptied = empty_deck_trash(&out_dir.to_string_lossy()).unwrap();
        assert_eq!(emptied, 1);
        assert_eq!(count_deck_trash(&out_dir.to_string_lossy()), 0);
    }

    #[test]
    fn parses_deck_matrix_cli_specs() {
        let s = parse_deck_matrix_args("seeds 4").unwrap();
        assert_eq!(s.axis, MatrixAxis::Seeds);
        assert_eq!(s.seed_count, 4);

        let w = parse_deck_matrix_args("workflows moss,qwen-turbo").unwrap();
        assert_eq!(w.axis, MatrixAxis::Workflows);
        assert_eq!(w.values, vec!["moss", "qwen-turbo"]);

        let wn = parse_deck_matrix_args("workflows 1,2,3,4").unwrap();
        assert_eq!(wn.axis, MatrixAxis::Workflows);
        assert_eq!(wn.values, vec!["1", "2", "3", "4"]);

        let ar = parse_deck_matrix_args("ar 1:1,16:9").unwrap();
        assert_eq!(ar.axis, MatrixAxis::AspectRatios);
        assert_eq!(ar.values, vec!["1:1 (Square)", "16:9 (Widescreen)"]);
    }

    #[test]
    fn scan_deck_items_is_lazy_beyond_eager_limit_and_never_decodes_thumbnails() {
        let dir = TempDir::new().unwrap();
        let out_dir = dir.path().join("renders");
        let thumbs_dir = dir.path().join("thumbs");
        let sess_dir = out_dir.join("AllTest");
        std::fs::create_dir_all(&sess_dir).unwrap();
        std::fs::create_dir_all(&thumbs_dir).unwrap();

        let g = r#"{"3":{"class_type":"KSampler","inputs":{"seed":7,"steps":10}}}"#;
        let mut big_png = make_synthetic_png_with_comfy_text(1024, 1024, g);
        // Pad > 150 KB so small-file bypass does not trigger
        big_png.resize(160_000, 0);
        for i in 0..30 {
            let p = sess_dir.join(format!("img_{i:02}.png"));
            std::fs::write(&p, &big_png).unwrap();
        }

        let mut cache = HashMap::new();
        let stars = HashSet::new();
        let items = scan_deck_items(
            &out_dir.to_string_lossy(),
            "AllTest",
            DeckScope::All,
            &stars,
            Some(&thumbs_dir),
            320,
            &mut cache,
        );
        assert_eq!(items.len(), 30);
        assert!(items[..DECK_EAGER_META_LIMIT].iter().all(|i| i.meta_loaded));
        assert!(items[DECK_EAGER_META_LIMIT..].iter().all(|i| !i.meta_loaded));
        // Must NEVER have generated thumbnails synchronously during scan!
        assert!(items.iter().all(|i| i.thumb_path.is_none()));
        assert_eq!(std::fs::read_dir(&thumbs_dir).unwrap().count(), 0);
    }

    #[test]
    fn deck_gallery_favorites_trash_and_rename_are_strictly_per_session() {
        let dir = TempDir::new().unwrap();
        let out_dir = dir.path().join("renders");
        let dir_a = out_dir.join("Alpha_Session");
        let dir_b = out_dir.join("Beta_Session");
        std::fs::create_dir_all(&dir_a).unwrap();
        std::fs::create_dir_all(&dir_b).unwrap();

        let png = make_synthetic_png_with_comfy_text(512, 512, "{}");
        let a1 = dir_a.join("a1.png");
        let a2 = dir_a.join("a2.png");
        let b1 = dir_b.join("b1.png");
        let b2 = dir_b.join("b2.png");
        std::fs::write(&a1, &png).unwrap();
        std::fs::write(&a2, &png).unwrap();
        std::fs::write(&b1, &png).unwrap();
        std::fs::write(&b2, &png).unwrap();

        let mut stars = HashSet::new();
        stars.insert("Alpha_Session/a1.png".to_string());
        stars.insert("Beta_Session/b1.png".to_string());

        let out_s = out_dir.to_string_lossy().to_string();
        let mut cache = HashMap::new();

        // Session & Favorites MUST only return active session's images
        let alpha_sess = scan_deck_items(&out_s, "Alpha Session", DeckScope::Session, &stars, None, 320, &mut cache);
        assert_eq!(alpha_sess.len(), 2);
        assert!(alpha_sess.iter().all(|i| i.session_folder == "Alpha_Session"));

        let alpha_favs = scan_deck_items(&out_s, "Alpha Session", DeckScope::Starred, &stars, None, 320, &mut cache);
        assert_eq!(alpha_favs.len(), 1);
        assert_eq!(alpha_favs[0].rel_key, "Alpha_Session/a1.png");

        let beta_favs = scan_deck_items(&out_s, "Beta Session", DeckScope::Starred, &stars, None, 320, &mut cache);
        assert_eq!(beta_favs.len(), 1);
        assert_eq!(beta_favs[0].rel_key, "Beta_Session/b1.png");

        // All explicitly spans both sessions
        let all_items = scan_deck_items(&out_s, "Alpha Session", DeckScope::All, &stars, None, 320, &mut cache);
        assert_eq!(all_items.len(), 4);

        // Trash one image in Alpha and one in Beta -> each session sees ONLY its own trash!
        trash_deck_image(&out_s, &a2).unwrap();
        trash_deck_image(&out_s, &b2).unwrap();
        assert_eq!(count_deck_trash_for_session(&out_s, "Alpha Session"), 1);
        assert_eq!(count_deck_trash_for_session(&out_s, "Beta Session"), 1);

        let alpha_trash = scan_deck_items(&out_s, "Alpha Session", DeckScope::Trash, &stars, None, 320, &mut cache);
        assert_eq!(alpha_trash.len(), 1);
        assert_eq!(alpha_trash[0].rel_key, "Alpha_Session/a2.png");

        // Emptying Beta's Trash MUST leave Alpha's Trash intact!
        let emptied_b = empty_deck_trash_for_session(&out_s, "Beta Session").unwrap();
        assert_eq!(emptied_b, 1);
        assert_eq!(count_deck_trash_for_session(&out_s, "Beta Session"), 0);
        assert_eq!(count_deck_trash_for_session(&out_s, "Alpha Session"), 1);

        // Renaming Alpha Session -> Gamma Studio moves active renders AND trashed renders cleanly
        let moved = rename_session_image_folder(&out_s, "Alpha Session", "Gamma Studio")
            .unwrap()
            .expect("rename must migrate folder");
        assert_eq!(moved.2, "Alpha_Session");
        assert_eq!(moved.3, "Gamma_Studio");
        assert!(out_dir.join("Gamma_Studio/a1.png").is_file());
        assert!(!dir_a.exists());
        assert_eq!(count_deck_trash_for_session(&out_s, "Gamma Studio"), 1);
        assert_eq!(count_deck_trash_for_session(&out_s, "Alpha Session"), 0);

        let gamma_sess = scan_deck_items(&out_s, "Gamma Studio", DeckScope::Session, &stars, None, 320, &mut cache);
        assert_eq!(gamma_sess.len(), 1);
        assert_eq!(gamma_sess[0].filename, "a1.png");

        // Permanently delete a single trashed item: refuses active files outside .trash/,
        // deletes only the targeted trashed file, and leaves sibling trashed items intact.
        let active_a1 = out_dir.join("Gamma_Studio/a1.png");
        assert!(
            delete_trashed_deck_image(&out_s, &active_a1).is_err(),
            "must refuse permanent delete on files outside Deck Trash"
        );
        assert!(active_a1.is_file());

        let gamma_trash_before =
            scan_deck_items(&out_s, "Gamma Studio", DeckScope::Trash, &stars, None, 320, &mut cache);
        assert_eq!(gamma_trash_before.len(), 1);
        let extra = out_dir.join("Gamma_Studio/a3.png");
        std::fs::write(&extra, b"a3").unwrap();
        let trashed_a3 = trash_deck_image(&out_s, &extra).unwrap();
        assert_eq!(count_deck_trash_for_session(&out_s, "Gamma Studio"), 2);

        let deleted_name = delete_trashed_deck_image(&out_s, &trashed_a3).unwrap();
        assert_eq!(deleted_name, "a3.png");
        assert!(!trashed_a3.exists());
        assert_eq!(count_deck_trash_for_session(&out_s, "Gamma Studio"), 1);
        assert!(gamma_trash_before[0].path.is_file());
    }

    #[test]
    fn import_images_into_session_gallery_copies_multiple_filters_non_images_and_avoids_overwrite() {
        let tmp = std::env::temp_dir().join(format!(
            "jinrai-gallery-import-{}",
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let src_dir = tmp.join("external");
        let sub_dir = src_dir.join("folder_drop");
        let out_dir = tmp.join("renders");
        std::fs::create_dir_all(&sub_dir).unwrap();
        std::fs::create_dir_all(&out_dir).unwrap();

        let p1 = src_dir.join("hero.png");
        let p2 = src_dir.join("notes.txt");
        let p3 = sub_dir.join("ref.webp");
        let p4 = sub_dir.join("hero.png"); // intentional name collision
        std::fs::write(&p1, b"img1").unwrap();
        std::fs::write(&p2, b"not an image").unwrap();
        std::fs::write(&p3, b"img3").unwrap();
        std::fs::write(&p4, b"img4").unwrap();

        let out_s = out_dir.to_string_lossy().to_string();
        let imported = import_images_into_session_gallery(
            &out_s,
            "Import Studio",
            &[p1.clone(), p2, sub_dir],
        )
        .unwrap();
        assert_eq!(imported.len(), 3, "expected 3 images imported (skipping .txt)");
        assert!(out_dir.join("Import_Studio/hero.png").is_file());
        assert!(out_dir.join("Import_Studio/hero_2.png").is_file());
        assert!(out_dir.join("Import_Studio/ref.webp").is_file());

        // Re-dropping an already-imported file inside the session folder must NOT duplicate it
        let existing = out_dir.join("Import_Studio/hero.png");
        let reimport = import_images_into_session_gallery(
            &out_s,
            "Import Studio",
            std::slice::from_ref(&existing),
        )
        .unwrap();
        assert_eq!(reimport.len(), 1);
        assert!(!out_dir.join("Import_Studio/hero_3.png").exists());

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
