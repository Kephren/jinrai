use anyhow::{Context, Result, anyhow};
use chrono::Local;
use futures_util::{SinkExt, StreamExt};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::net::TcpStream;
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream,
    tungstenite::{
        Message,
        client::IntoClientRequest,
        http::header::{HeaderName, HeaderValue},
    },
};
use uuid::Uuid;

use crate::config::JinraiConfig;
use crate::prompt_engine::sanitize_session_folder;
use crate::storage::TurnRecord;
use crate::thumbs::{default_thumbs_cache_dir, ensure_thumbnail};

pub const DEFAULT_COMFY_URL: &str = "http://127.0.0.1:8188";

type ComfyUploadCacheMap = std::collections::HashMap<(String, [u8; 32]), (String, Instant)>;

fn comfy_upload_dedup_cache() -> &'static std::sync::Mutex<ComfyUploadCacheMap> {
    static CACHE: OnceLock<std::sync::Mutex<ComfyUploadCacheMap>> = OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/// Clears the ComfyUI image upload content-hash deduplication cache (e.g., on server switch or error).
pub fn clear_comfy_upload_cache() {
    if let Ok(mut c) = comfy_upload_dedup_cache().lock() {
        c.clear();
    }
}
pub const DEFAULT_COMFY_MAX_MP: f64 = 3.0;
pub const DEFAULT_COMFY_THUMB_PX: u32 = 320;
pub const MIN_COMFY_THUMB_PX: u32 = 120;
pub const MAX_COMFY_THUMB_PX: u32 = 1200;

pub const COMFY_DEFAULT_ASPECT_RATIOS: &[&str] = &[
    "1:1 (Square)",
    "2:3 (Portrait Photo)",
    "3:2 (Photo)",
    "3:4 (Portrait Standard)",
    "4:3 (Standard)",
    "9:16 (Portrait Widescreen)",
    "16:9 (Widescreen)",
    "21:9 (Ultrawide)",
];

pub const COMFY_DEFAULT_SAMPLERS: &[&str] = &[
    "euler",
    "euler_ancestral",
    "dpmpp_2m",
    "dpmpp_2m_sde",
    "dpmpp_2m_sde_gpu",
    "dpmpp_sde",
    "heun",
    "uni_pc",
    "lcm",
    "res_multistep",
];

pub const COMFY_DEFAULT_SCHEDULERS: &[&str] = &[
    "simple",
    "normal",
    "karras",
    "exponential",
    "sgm_uniform",
    "beta",
    "ddim_uniform",
];

/// MP-aligned Image Edit resolution presets for `TextEncodeQwenImage21.resolution`
/// (`0` = keep native input image size rounded to multiple of 32; otherwise `px × px ≈ MP`).
pub const COMFY_EDIT_RES_PRESETS: &[(u32, &str)] = &[
    (0, "Native"),
    (704, "0.5 MP"),
    (1024, "1.0 MP"),
    (1216, "1.5 MP"),
    (1408, "2.0 MP"),
    (1728, "3.0 MP"),
    (2048, "4.0 MP"),
];

/// Formats a `TextEncodeQwenImage21` `resolution` value (`0..=4096`, step 32) as an MP-aligned
/// label (`Native`, `0.5 MP`, `1.0 MP`, `1.5 MP`, `2.0 MP`, `3.0 MP`, `4.0 MP`, etc.).
pub fn format_edit_res_label(px: u32) -> String {
    if let Some(&(_, lbl)) = COMFY_EDIT_RES_PRESETS.iter().find(|&&(p, _)| p == px) {
        return lbl.to_string();
    }
    let mp = (f64::from(px) * f64::from(px)) / 1_000_000.0;
    format!("{mp:.1} MP ({px})")
}

/// Parses an Edit resolution token from UI dropdown labels (`Native`, `2.0 MP`, `1408px`) or
/// `/edit-image` slash args (`native`, `2mp`, `1.5mp`, `1024px`) into a multiple-of-32 `u32`
/// (`0` = Native).
pub fn parse_edit_res_token(raw: &str) -> Option<u32> {
    let low = raw.trim().to_ascii_lowercase();
    if low.is_empty() {
        return None;
    }
    if matches!(low.as_str(), "native" | "orig" | "original" | "0" | "0px") {
        return Some(0);
    }
    // Check `X mp` / `Xmp` (e.g. "2mp", "2.0 mp", "1.5 MP")
    let compact = low.replace(' ', "");
    if let Some(num_str) = compact.strip_suffix("mp")
        && let Ok(mp) = num_str.parse::<f64>()
        && mp.is_finite()
        && (0.25..=16.0).contains(&mp)
    {
        for &(px, lbl) in COMFY_EDIT_RES_PRESETS {
            if px > 0
                && let Some(lnum) = lbl.to_ascii_lowercase().replace(' ', "").strip_suffix("mp")
                && let Ok(lmp) = lnum.parse::<f64>()
                && (lmp - mp).abs() < 0.05
            {
                return Some(px);
            }
        }
        let side = ((mp * 1_000_000.0).sqrt() / 32.0).round() * 32.0;
        return Some((side as u32).clamp(256, 4096));
    }
    // Explicit pixel token like `1024px` or `1280px` (or `1.6 MP (1280)`)
    if let Some(px_str) = compact.strip_suffix("px")
        && let Ok(px) = px_str.parse::<u32>()
        && (256..=4096).contains(&px)
    {
        return Some((px / 32) * 32);
    }
    if let Some(paren_start) = compact.rfind('(')
        && let Some(paren_end) = compact.rfind(')')
        && paren_end > paren_start + 1
        && let Ok(px) = compact[paren_start + 1..paren_end].parse::<u32>()
        && (256..=4096).contains(&px)
    {
        return Some((px / 32) * 32);
    }
    None
}

/// Functional role of a ComfyUI API workflow JSON, auto-detected from its node graph.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowRole {
    /// Text-to-image generation workflow (no `LoadImage`, has prompt encoder).
    #[default]
    Create,
    /// Image editing / img2img workflow (`LoadImage` + text prompt encoder, e.g. Qwen-Image-Edit).
    Edit,
    /// Subject-posing workflow (`LoadImage` + `{SUBJECT}` prompt interpolation onto a canvas, e.g. Qwen-Pose).
    Pose,
    /// Masked inpainting / outpainting workflow (`LoadImage` + `LoadImageMask`/inpaint node + prompt encoder).
    Inpaint,
    /// Transparent RGBA PNG background removal / cutout workflow (`LoadImage` + `RemoveBackground`/RMBG/BiRefNet, no prompt).
    Cutout,
    /// Image upscaling workflow (`LoadImage` + upscaler / SeedVR2, no text prompt encoder).
    Upscale,
}

impl WorkflowRole {
    pub fn label(self) -> &'static str {
        match self {
            Self::Create => "Image Create",
            Self::Edit => "Image Edit",
            Self::Pose => "Image Pose",
            Self::Inpaint => "Image Inpaint",
            Self::Cutout => "Image Cutout",
            Self::Upscale => "Image Upscale",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Create => "Create",
            Self::Edit => "Edit",
            Self::Pose => "Pose",
            Self::Inpaint => "Inpaint",
            Self::Cutout => "Cutout",
            Self::Upscale => "Upscale",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct WorkflowDefaults {
    pub megapixels: Option<f64>,
    pub aspect_ratio: Option<String>,
    pub multiple: Option<u32>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub steps: Option<u32>,
    pub cfg: Option<f64>,
    pub sampler_name: Option<String>,
    pub scheduler: Option<String>,
    #[serde(default)]
    pub negative_prompt: Option<String>,
    #[serde(default)]
    pub edit_resolution: Option<u32>,
    #[serde(default)]
    pub denoise: Option<f64>,
    #[serde(default)]
    pub scale_factor: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct WorkflowInfo {
    #[serde(default)]
    pub role: WorkflowRole,
    pub sampler_id: Option<String>,
    pub positive_id: Option<String>,
    pub positive_field: String,
    pub negative_id: Option<String>,
    pub negative_field: String,
    pub seed_id: Option<String>,
    pub seed_field: String,
    pub resolution_id: Option<String>,
    pub latent_id: Option<String>,
    #[serde(default)]
    pub load_image_id: Option<String>,
    /// All non-linked `LoadImage` node IDs in deterministic sorted order (supports multi-image Pose/Edit).
    #[serde(default)]
    pub load_image_ids: Vec<String>,
    /// Optional `LoadImageMask` node ID for Inpaint / Outpaint workflows (`inputs.image`).
    #[serde(default)]
    pub mask_image_id: Option<String>,
    /// Optional `TextEncodeQwenImage21` node ID (supports dynamic `images.image_2`..`images.image_16` injection).
    #[serde(default)]
    pub qwen_edit_encoder_id: Option<String>,
    /// Required subject interpolation placeholder detected in Pose workflows (e.g. `"{SUBJECT}"`).
    #[serde(default)]
    pub subject_placeholder: Option<String>,
    #[serde(default)]
    pub edit_res_id: Option<String>,
    #[serde(default)]
    pub edit_res_field: String,
    #[serde(default)]
    pub denoise_id: Option<String>,
    #[serde(default)]
    pub denoise_field: String,
    #[serde(default)]
    pub scale_id: Option<String>,
    #[serde(default)]
    pub scale_field: String,
    #[serde(default)]
    pub save_image_ids: Vec<String>,
    pub cache_cleaner_ids: Vec<String>,
    pub defaults: WorkflowDefaults,
}

impl WorkflowInfo {
    /// Returns `true` for promptless masked removal/healing workflows such as LaMa (`lama-remove.json`),
    /// which take `LoadImage` + `LoadImageMask` + `INPAINT_InpaintWithModel` with no text encoder.
    pub fn is_promptless_inpaint(&self) -> bool {
        self.role == WorkflowRole::Inpaint && self.positive_id.is_none()
    }

    pub fn summary_line(&self) -> String {
        let mut parts = Vec::new();
        if self.role == WorkflowRole::Upscale {
            if let Some(sf) = self.defaults.scale_factor {
                if (sf - sf.round()).abs() < 1e-6 {
                    parts.push(format!("{}× scale", sf.round() as u32));
                } else {
                    parts.push(format!("{sf:.2}× scale"));
                }
            }
        } else if matches!(self.role, WorkflowRole::Edit | WorkflowRole::Inpaint) {
            if self.is_promptless_inpaint() {
                parts.push("0-prompt erase".to_string());
            }
            if let Some(res) = self.defaults.edit_resolution {
                parts.push(format!("{res}px"));
            }
            if let Some(d) = self.defaults.denoise
                && (d - 1.0).abs() > 1e-4
            {
                parts.push(format!("denoise {d:.2}"));
            }
        } else if self.role == WorkflowRole::Cutout {
            parts.push("RGBA PNG".to_string());
        } else {
            if let Some(mp) = self.defaults.megapixels {
                parts.push(format!("{mp} MP"));
            }
            if let Some(ref ar) = self.defaults.aspect_ratio {
                parts.push(ar.clone());
            }
        }
        if let Some(steps) = self.defaults.steps {
            parts.push(format!("{steps} steps"));
        }
        if let Some(cfg) = self.defaults.cfg {
            parts.push(format!("cfg {cfg}"));
        }
        if let Some(ref sampler) = self.defaults.sampler_name {
            let sched = self
                .defaults
                .scheduler
                .as_deref()
                .map(|s| format!("/{s}"))
                .unwrap_or_default();
            parts.push(format!("{sampler}{sched}"));
        }
        let state_badge = match self.role {
            WorkflowRole::Create => {
                if self.positive_id.is_some() {
                    "prompt: ok"
                } else {
                    "prompt: missing!"
                }
            }
            WorkflowRole::Edit => {
                if self.load_image_id.is_some() && self.positive_id.is_some() {
                    "edit: ok"
                } else {
                    "edit: incomplete"
                }
            }
            WorkflowRole::Pose => {
                if self.load_image_id.is_some() && self.positive_id.is_some() {
                    "pose: ok"
                } else {
                    "pose: incomplete"
                }
            }
            WorkflowRole::Inpaint => {
                if self.load_image_id.is_some() && self.is_promptless_inpaint() {
                    if self.mask_image_id.is_some() {
                        "erase: ok"
                    } else {
                        "erase (alpha): ok"
                    }
                } else if self.load_image_id.is_some() && self.positive_id.is_some() {
                    if self.mask_image_id.is_some() {
                        "inpaint: ok"
                    } else {
                        "inpaint (alpha): ok"
                    }
                } else {
                    "inpaint: incomplete"
                }
            }
            WorkflowRole::Cutout => {
                if self.load_image_id.is_some() {
                    "cutout: ok"
                } else {
                    "cutout: missing LoadImage"
                }
            }
            WorkflowRole::Upscale => {
                if self.load_image_id.is_some() {
                    "upscale: ok"
                } else {
                    "upscale: missing LoadImage"
                }
            }
        };
        let body = if parts.is_empty() {
            "standard".to_string()
        } else {
            parts.join(" • ")
        };
        format!("{body}  [{state_badge}]")
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ComfyWorkflowSummary {
    pub stem: String,
    pub file_name: String,
    pub path: PathBuf,
    pub info: WorkflowInfo,
}

#[derive(Debug, Clone, Default)]
pub struct ComfyPatchOptions {
    pub prompt: String,
    pub negative_prompt: Option<String>,
    pub seed: Option<u64>,
    pub megapixels: Option<f64>,
    pub aspect_ratio: Option<String>,
    pub max_mp: f64,
    pub steps: Option<u32>,
    pub cfg: Option<f64>,
    pub sampler_name: Option<String>,
    pub scheduler: Option<String>,
    pub clean_cache: Option<bool>,
    pub valid_aspect_ratios: Vec<String>,
    /// Uploaded ComfyUI server filename for primary `LoadImage` node (Edit / Pose / Inpaint / Cutout / Upscale).
    pub input_image_name: Option<String>,
    /// Optional list of uploaded ComfyUI server filenames for multi-image Pose / Edit workflows.
    pub input_image_names: Vec<String>,
    /// Uploaded ComfyUI server filename for `LoadImageMask` node (Inpaint / Outpaint workflows).
    pub mask_image_name: Option<String>,
    /// Optional resolution override (e.g. `1024` for `TextEncodeQwenImage21` Edit workflows).
    pub edit_resolution: Option<u32>,
    /// Optional denoise override (`0.05..=1.0`) for traditional img2img workflows.
    pub denoise: Option<f64>,
    /// Optional scale multiplier override (e.g. `2.0`, `4.0`) for Upscale workflows.
    pub scale_factor: Option<f64>,
    /// When true (surgical Masked Inpaint, NOT Outpaint or Erase), tightens Outpaint-tuned
    /// SDXL Fooocus graphs: clamps `INPAINT_ExpandMask` (`grow<=4, blur<=8`), bypasses 256px
    /// LaMa pre-fill on `INPAINT_VAEEncodeInpaintConditioning` by wiring original `LoadImage`,
    /// and defaults `denoise` to `0.88` unless explicitly overridden.
    pub inpaint_tight_mask: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PatchedWorkflowMeta {
    pub seed: u64,
    pub megapixels: Option<f64>,
    pub aspect_ratio: Option<String>,
    pub steps: Option<u32>,
    pub cfg: Option<f64>,
    pub sampler_name: Option<String>,
    pub scheduler: Option<String>,
    pub clean_cache: Option<bool>,
}

pub const MAX_AUTO_RENDER_IMAGES: usize = 8;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RenderOverrides {
    pub megapixels: Option<f64>,
    pub aspect_ratio: Option<String>,
    pub batch_count: Option<u8>,
    pub seed: Option<u64>,
    pub workflow: Option<String>,
    pub steps: Option<u32>,
    pub cfg: Option<f64>,
    pub sampler_name: Option<String>,
    pub scheduler: Option<String>,
    pub negative_prompt: Option<String>,
    pub leftover_text: String,
}

impl RenderOverrides {
    /// Overlays `self` (higher priority, e.g. explicit user flags) on top of `base`
    /// (e.g. LLM structured prompt-card directives).
    pub fn merge_over(&self, base: &RenderOverrides) -> RenderOverrides {
        RenderOverrides {
            megapixels: self.megapixels.or(base.megapixels),
            aspect_ratio: self
                .aspect_ratio
                .clone()
                .or_else(|| base.aspect_ratio.clone()),
            batch_count: self.batch_count.or(base.batch_count),
            seed: self.seed.or(base.seed),
            workflow: self.workflow.clone().or_else(|| base.workflow.clone()),
            steps: self.steps.or(base.steps),
            cfg: self.cfg.or(base.cfg),
            sampler_name: self
                .sampler_name
                .clone()
                .or_else(|| base.sampler_name.clone()),
            scheduler: self.scheduler.clone().or_else(|| base.scheduler.clone()),
            negative_prompt: self
                .negative_prompt
                .clone()
                .or_else(|| base.negative_prompt.clone()),
            leftover_text: if !self.leftover_text.is_empty() {
                self.leftover_text.clone()
            } else {
                base.leftover_text.clone()
            },
        }
    }
}

/// A single parsed ```prompt card with clean visual caption text and optional
/// ComfyUI render directives (`workflow`, `aspect_ratio`, `megapixels`, `count`, etc.).
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedPromptCard {
    pub prompt: String,
    pub overrides: RenderOverrides,
}

/// Live runtime snapshot of the user's ComfyUI capabilities injected into `/draw`
/// and natural-language render prompts so the LLM can make informed workflow,
/// resolution, aspect-ratio, and multi-image decisions.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ComfyDrawContext {
    pub active_workflow: Option<String>,
    pub available_workflows: Vec<String>,
    pub default_aspect_ratio: Option<String>,
    pub default_megapixels: Option<f32>,
    pub max_mp: f32,
    pub default_batch_count: u8,
    pub default_steps: Option<u32>,
    pub default_cfg: Option<f32>,
    pub valid_aspect_ratios: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ComfyServerInfo {
    pub gpu_summary: String,
    pub aspect_ratios: Vec<String>,
    pub samplers: Vec<String>,
    pub schedulers: Vec<String>,
}

impl Default for ComfyServerInfo {
    fn default() -> Self {
        Self {
            gpu_summary: String::new(),
            aspect_ratios: COMFY_DEFAULT_ASPECT_RATIOS
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            samplers: COMFY_DEFAULT_SAMPLERS
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            schedulers: COMFY_DEFAULT_SCHEDULERS
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct RenderedImage {
    pub path: PathBuf,
    pub thumb_path: PathBuf,
    pub filename: String,
    pub width: u32,
    pub height: u32,
    pub elapsed_secs: f32,
    pub seed: u64,
    pub workflow: String,
    pub megapixels: Option<f64>,
    pub aspect_ratio: Option<String>,
}

/// Sample/template ComfyUI API-format workflows bundled with Jinr.ai for MOSS-Image, Qwen-Image 2.1,
/// SDXL Fooocus Inpaint, LaMa Object Removal, and BiRefNet Cutout.
pub const SAMPLE_COMFY_WORKFLOWS: &[(&str, &str)] = &[
    (
        "moss-quality.json",
        include_str!("../../../comfy-workflows/moss-quality.json"),
    ),
    (
        "moss-turbo.json",
        include_str!("../../../comfy-workflows/moss-turbo.json"),
    ),
    (
        "qwen-create-quality.json",
        include_str!("../../../comfy-workflows/qwen-create-quality.json"),
    ),
    (
        "qwen-create-turbo.json",
        include_str!("../../../comfy-workflows/qwen-create-turbo.json"),
    ),
    (
        "qwen-edit-quality.json",
        include_str!("../../../comfy-workflows/qwen-edit-quality.json"),
    ),
    (
        "qwen-edit-turbo.json",
        include_str!("../../../comfy-workflows/qwen-edit-turbo.json"),
    ),
    (
        "qwen-pose-quality.json",
        include_str!("../../../comfy-workflows/qwen-pose-quality.json"),
    ),
    (
        "qwen-pose-turbo.json",
        include_str!("../../../comfy-workflows/qwen-pose-turbo.json"),
    ),
    (
        "sdxl-fooocus-inpaint.json",
        include_str!("../../../comfy-workflows/sdxl-fooocus-inpaint.json"),
    ),
    (
        "sdxl-fooocus-remove.json",
        include_str!("../../../comfy-workflows/sdxl-fooocus-remove.json"),
    ),
    (
        "lama-remove.json",
        include_str!("../../../comfy-workflows/lama-remove.json"),
    ),
    (
        "birefnet-cutout.json",
        include_str!("../../../comfy-workflows/birefnet-cutout.json"),
    ),
];

/// Installs any missing bundled sample ComfyUI workflow templates into `dir`.
/// Never overwrites existing files so user-customized workflows are always preserved.
pub fn install_sample_comfy_workflows(dir: &Path) -> Result<usize> {
    std::fs::create_dir_all(dir)
        .with_context(|| format!("failed to create ComfyUI workflows dir {}", dir.display()))?;
    let mut installed = 0usize;
    for &(name, contents) in SAMPLE_COMFY_WORKFLOWS {
        let dest = dir.join(name);
        if !dest.exists() {
            std::fs::write(&dest, contents)
                .with_context(|| format!("failed to write sample workflow {}", dest.display()))?;
            installed += 1;
        }
    }
    Ok(installed)
}

pub fn default_comfy_workflows_dir() -> Result<PathBuf> {
    let dir = JinraiConfig::default_config_dir()?.join("comfy-workflows");
    let is_fresh = !dir.exists();
    std::fs::create_dir_all(&dir)
        .with_context(|| format!("failed to create ComfyUI workflows dir {}", dir.display()))?;
    if is_fresh {
        let _ = install_sample_comfy_workflows(&dir);
    }
    Ok(dir)
}

pub fn expand_tilde_path(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("~/")
        && let Some(home) = std::env::var_os("HOME")
    {
        return PathBuf::from(home).join(rest);
    }
    if trimmed == "~"
        && let Some(home) = std::env::var_os("HOME")
    {
        return PathBuf::from(home);
    }
    PathBuf::from(trimmed)
}

pub fn list_comfy_workflows(dir: &Path) -> Vec<ComfyWorkflowSummary> {
    if !dir.is_dir() {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|ent| ent.path()))
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("json"))
                    .unwrap_or(false)
        })
        .collect();
    paths.sort_by(|a, b| {
        a.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_lowercase()
            .cmp(
                &b.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_lowercase(),
            )
    });

    let mut out = Vec::new();
    for path in paths {
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(val) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let Some(obj) = val.as_object() else {
            continue;
        };
        if obj.is_empty() {
            continue;
        }
        // Skip ComfyUI UI-format exports ({nodes: [...], links: [...]})
        if obj.get("nodes").and_then(Value::as_array).is_some() && obj.contains_key("links") {
            continue;
        }
        // Require at least one node object with class_type
        let has_class_type = obj.values().any(|v| {
            v.as_object()
                .and_then(|m| m.get("class_type"))
                .and_then(Value::as_str)
                .is_some()
        });
        if !has_class_type {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        let mut info = inspect_comfy_workflow(&val);
        if stem.to_ascii_lowercase().contains("pose")
            && info.load_image_id.is_some()
            && info.positive_id.is_some()
        {
            info.role = WorkflowRole::Pose;
            if info.subject_placeholder.is_none() {
                info.subject_placeholder = Some("{SUBJECT}".to_string());
            }
        }
        out.push(ComfyWorkflowSummary {
            stem,
            file_name,
            path,
            info,
        });
    }
    out
}

/// Strict workflow lookup (exact filename, exact stem, or exact alphanumeric-normalized stem).
/// Used when scanning arbitrary natural-language prompts so common English words like `"a"`,
/// `"it"`, or `"quality"` never accidentally hijack the user's selected ComfyUI workflow.
pub fn resolve_comfy_workflow_exact(
    workflows: &[ComfyWorkflowSummary],
    name_or_file: &str,
) -> Option<ComfyWorkflowSummary> {
    if workflows.is_empty() {
        return None;
    }
    let req = name_or_file.trim();
    if req.is_empty() {
        return None;
    }
    let req_low = req.to_lowercase();
    let req_stem = req_low.strip_suffix(".json").unwrap_or(&req_low);

    if let Some(w) = workflows
        .iter()
        .find(|w| w.file_name.to_lowercase() == req_low || w.stem.to_lowercase() == req_stem)
    {
        return Some(w.clone());
    }
    // Seamless alias for renamed bundled Create workflows (`qwen-turbo` -> `qwen-create-turbo`,
    // `qwen-quality` -> `qwen-create-quality`) so legacy session/config pointers never break.
    let legacy_alias = match req_stem {
        "qwen-turbo" => Some("qwen-create-turbo"),
        "qwen-quality" => Some("qwen-create-quality"),
        _ => None,
    };
    if let Some(alias) = legacy_alias
        && let Some(w) = workflows
            .iter()
            .find(|w| w.stem.eq_ignore_ascii_case(alias))
    {
        return Some(w.clone());
    }

    let norm = |s: &str| -> String {
        s.chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_lowercase())
            .collect()
    };
    let norm_req = norm(req_stem);
    if !norm_req.is_empty()
        && let Some(w) = workflows.iter().find(|w| norm(&w.stem) == norm_req)
    {
        return Some(w.clone());
    }
    None
}

pub fn resolve_comfy_workflow(
    workflows: &[ComfyWorkflowSummary],
    name_or_file: &str,
) -> Option<ComfyWorkflowSummary> {
    if workflows.is_empty() {
        return None;
    }
    let req = name_or_file.trim();
    if req.is_empty() {
        // Prefer a fast turbo workflow by default if present, else first alphabetically
        if let Some(turbo) = workflows
            .iter()
            .find(|w| w.stem.to_lowercase().contains("turbo"))
        {
            return Some(turbo.clone());
        }
        return Some(workflows[0].clone());
    }
    if let Some(exact) = resolve_comfy_workflow_exact(workflows, req) {
        return Some(exact);
    }

    let norm = |s: &str| -> String {
        s.chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_lowercase())
            .collect()
    };
    let req_low = req.to_lowercase();
    let req_stem = req_low.strip_suffix(".json").unwrap_or(&req_low);
    let norm_req = norm(req_stem);
    if norm_req.len() >= 3
        && let Some(w) = workflows.iter().find(|w| norm(&w.stem).contains(&norm_req))
    {
        return Some(w.clone());
    }
    None
}

/// Filters discovered workflows down to a specific functional role (`Create`, `Edit`, `Upscale`).
pub fn workflows_for_role(
    workflows: &[ComfyWorkflowSummary],
    role: WorkflowRole,
) -> Vec<ComfyWorkflowSummary> {
    workflows
        .iter()
        .filter(|w| w.info.role == role)
        .cloned()
        .collect()
}

/// Returns true when `wf` is a dedicated object-removal / erase workflow
/// (e.g. `sdxl-fooocus-remove.json` or promptless `lama-remove.json`).
pub fn is_object_removal_workflow(wf: &ComfyWorkflowSummary) -> bool {
    wf.info.role == WorkflowRole::Inpaint
        && (wf.info.is_promptless_inpaint() || wf.stem.to_ascii_lowercase().contains("remove"))
}

/// Returns generative Inpaint / Outpaint workflows (`WorkflowRole::Inpaint` excluding dedicated
/// object-removal workflows such as `sdxl-fooocus-remove` and `lama-remove`). Falls back to all
/// `WorkflowRole::Inpaint` workflows only when no generative inpaint workflows exist.
pub fn workflows_for_generative_inpaint(
    workflows: &[ComfyWorkflowSummary],
) -> Vec<ComfyWorkflowSummary> {
    let all = workflows_for_role(workflows, WorkflowRole::Inpaint);
    let gen_only: Vec<ComfyWorkflowSummary> = all
        .iter()
        .filter(|w| !is_object_removal_workflow(w))
        .cloned()
        .collect();
    if gen_only.is_empty() { all } else { gen_only }
}

/// Returns workflows eligible for **Outpaint** (strictly generative non-Qwen Inpaint/Outpaint
/// workflows such as `sdxl-fooocus-inpaint`; never Qwen Inpaint/Edit or Erase workflows).
pub fn workflows_for_outpaint(workflows: &[ComfyWorkflowSummary]) -> Vec<ComfyWorkflowSummary> {
    workflows_for_generative_inpaint(workflows)
        .into_iter()
        .filter(|w| {
            w.info.qwen_edit_encoder_id.is_none()
                && !w.stem.to_ascii_lowercase().contains("qwen")
        })
        .collect()
}

/// Returns real mask-conditioned generative workflows for Kōbō **Inpaint**
/// (`WorkflowRole::Inpaint` excluding dedicated Erase workflows — never mixes full-frame
/// `WorkflowRole::Edit` workflows into the Inpaint selector).
pub fn workflows_for_masked_inpaint(
    workflows: &[ComfyWorkflowSummary],
) -> Vec<ComfyWorkflowSummary> {
    let mut out = workflows_for_generative_inpaint(workflows);
    out.sort_by(|a, b| {
        let rank = |w: &ComfyWorkflowSummary| -> u8 {
            if w.stem.eq_ignore_ascii_case("sdxl-fooocus-inpaint") {
                0
            } else {
                1
            }
        };
        rank(a).cmp(&rank(b)).then_with(|| a.stem.cmp(&b.stem))
    });
    out
}

/// Returns dedicated Erase / Object Removal workflows (`sdxl-fooocus-remove`, `lama-remove`, etc.),
/// ordered with generative removal first and fast spot-heal second. Falls back to all
/// `WorkflowRole::Inpaint` workflows only when no dedicated removal workflows exist.
pub fn workflows_for_erase(workflows: &[ComfyWorkflowSummary]) -> Vec<ComfyWorkflowSummary> {
    let all = workflows_for_role(workflows, WorkflowRole::Inpaint);
    let mut rem: Vec<ComfyWorkflowSummary> = all
        .iter()
        .filter(|w| is_object_removal_workflow(w))
        .cloned()
        .collect();
    if rem.is_empty() {
        return all;
    }
    rem.sort_by_key(|w| {
        if w.stem.eq_ignore_ascii_case("sdxl-fooocus-remove") {
            0
        } else if !w.info.is_promptless_inpaint() {
            1
        } else if w.stem.eq_ignore_ascii_case("lama-remove") {
            2
        } else {
            3
        }
    });
    rem
}

/// Resolves a workflow request restricted to `role` (e.g. only Edit, Inpaint, Cutout, or Upscale
/// workflows), preferring SDXL Fooocus Inpaint for generative Inpaint/Outpaint and skipping
/// dedicated object-removal workflows (`sdxl-fooocus-remove`, `lama-remove`) unless explicitly requested.
pub fn resolve_comfy_workflow_for_role(
    workflows: &[ComfyWorkflowSummary],
    role: WorkflowRole,
    requested: Option<&str>,
) -> Option<ComfyWorkflowSummary> {
    let subset = workflows_for_role(workflows, role);
    if subset.is_empty() {
        return None;
    }
    let req = requested.unwrap_or("").trim();
    if req.is_empty() && role == WorkflowRole::Inpaint {
        if let Some(fooocus) = subset
            .iter()
            .find(|w| w.stem.eq_ignore_ascii_case("sdxl-fooocus-inpaint"))
        {
            return Some(fooocus.clone());
        }
        if let Some(fooocus_any) = subset
            .iter()
            .find(|w| !is_object_removal_workflow(w) && w.stem.to_ascii_lowercase().contains("fooocus"))
        {
            return Some(fooocus_any.clone());
        }
        if let Some(prompted) = subset.iter().find(|w| !is_object_removal_workflow(w)) {
            return Some(prompted.clone());
        }
    }
    resolve_comfy_workflow(&subset, req)
}

/// Resolves the best workflow for Kōbō's **Erase Object** mode: prefers generative
/// `sdxl-fooocus-remove` (clean on both full-frame & cropped masks across photos and illustrations),
/// falling back to any other generative `*-remove` workflow, then `lama-remove` / promptless
/// spot-heal, and finally the default Inpaint workflow.
pub fn resolve_comfy_erase_workflow(
    workflows: &[ComfyWorkflowSummary],
    requested: Option<&str>,
) -> Option<ComfyWorkflowSummary> {
    let subset = workflows_for_role(workflows, WorkflowRole::Inpaint);
    if subset.is_empty() {
        return None;
    }
    let req = requested.unwrap_or("").trim();
    if !req.is_empty()
        && let Some(found) = resolve_comfy_workflow(&subset, req)
    {
        return Some(found);
    }
    if let Some(sdxl_rem) = subset
        .iter()
        .find(|w| w.stem.eq_ignore_ascii_case("sdxl-fooocus-remove"))
    {
        return Some(sdxl_rem.clone());
    }
    if let Some(gen_rem) = subset.iter().find(|w| {
        !w.info.is_promptless_inpaint() && w.stem.to_ascii_lowercase().contains("remove")
    }) {
        return Some(gen_rem.clone());
    }
    if let Some(lama) = subset
        .iter()
        .find(|w| w.stem.eq_ignore_ascii_case("lama-remove"))
    {
        return Some(lama.clone());
    }
    if let Some(promptless) = subset.iter().find(|w| w.info.is_promptless_inpaint()) {
        return Some(promptless.clone());
    }
    resolve_comfy_workflow_for_role(workflows, WorkflowRole::Inpaint, None)
}

fn link_target_id(val: Option<&Value>) -> Option<String> {
    let arr = val?.as_array()?;
    let first = arr.first()?;
    if let Some(s) = first.as_str() {
        Some(s.to_string())
    } else if let Some(n) = first.as_i64() {
        Some(n.to_string())
    } else {
        first.as_u64().map(|n| n.to_string())
    }
}

fn is_link(val: &Value) -> bool {
    val.is_array()
}

/// Recursively traces an upstream linked prompt string (e.g. `TextEncodeQwenImage21Multi.prompt`
/// → `StringReplace.string` → `StringConcatenate.string_b` → `PrimitiveStringMultiline.value`)
/// to locate the editable literal prompt node and detect any `{SUBJECT}` placeholder.
fn trace_upstream_prompt_node(
    nodes: &Map<String, Value>,
    node_id: &str,
    visited: &mut std::collections::HashSet<String>,
    depth: usize,
) -> (Option<(String, String)>, Option<String>) {
    if depth > 12 || !visited.insert(node_id.to_string()) {
        return (None, None);
    }
    let Some(node) = nodes.get(node_id) else {
        return (None, None);
    };
    let ct = node.get("class_type").and_then(Value::as_str).unwrap_or("");
    let Some(inp) = node.get("inputs").and_then(Value::as_object) else {
        return (None, None);
    };

    let mut placeholder: Option<String> = None;
    if ct == "StringReplace" {
        if let Some(find_s) = inp.get("find").and_then(Value::as_str) {
            let trimmed = find_s.trim();
            if trimmed.starts_with('{') && trimmed.ends_with('}') && trimmed.len() >= 3 {
                placeholder = Some(trimmed.to_string());
            }
        }
        if let Some(up_id) = link_target_id(inp.get("string")) {
            let (found, up_ph) = trace_upstream_prompt_node(nodes, &up_id, visited, depth + 1);
            return (found, placeholder.or(up_ph));
        }
        if inp.get("string").is_some_and(|v| !is_link(v)) {
            return (Some((node_id.to_string(), "string".to_string())), placeholder);
        }
        return (None, placeholder);
    }

    if ct == "StringConcatenate" || ct.to_ascii_lowercase().contains("concat") {
        let mut fallback: Option<((String, String), Option<String>)> = None;
        for fld in ["string_b", "string_a", "text_b", "text_a", "b", "a"] {
            if let Some(up_id) = link_target_id(inp.get(fld)) {
                let (found, up_ph) = trace_upstream_prompt_node(nodes, &up_id, visited, depth + 1);
                if let Some((ref fid, ref ffld)) = found {
                    let has_subj = nodes
                        .get(fid)
                        .and_then(|n| n.get("inputs"))
                        .and_then(|i| i.get(ffld))
                        .and_then(Value::as_str)
                        .is_some_and(|s| s.to_ascii_uppercase().contains("{SUBJECT}"));
                    if has_subj || up_ph.is_some() {
                        return (found, placeholder.or(up_ph));
                    }
                    if fallback.is_none() {
                        fallback = Some(((fid.clone(), ffld.clone()), up_ph));
                    }
                }
            }
        }
        if let Some((found, up_ph)) = fallback {
            return (Some(found), placeholder.or(up_ph));
        }
        return (None, placeholder);
    }

    for cand in ["value", "prompt", "text", "string", "text_g"] {
        if let Some(v) = inp.get(cand) {
            if let Some(s) = v.as_str() {
                if placeholder.is_none() && s.to_ascii_uppercase().contains("{SUBJECT}") {
                    placeholder = Some("{SUBJECT}".to_string());
                }
                return (Some((node_id.to_string(), cand.to_string())), placeholder);
            } else if let Some(up_id) = link_target_id(Some(v)) {
                let (found, up_ph) = trace_upstream_prompt_node(nodes, &up_id, visited, depth + 1);
                if found.is_some() {
                    return (found, placeholder.or(up_ph));
                }
            }
        }
    }
    (None, placeholder)
}

/// Recursively follows conditioning pass-through nodes (e.g. `InpaintModelConditioning`,
/// `FluxGuidance`, `ControlNetApply`, `ConditioningCombine`) from `KSampler.positive` or
/// `KSampler.negative` until reaching the actual text encoder node (`CLIPTextEncode`, etc.).
fn trace_conditioning_encoder_node(
    nodes: &Map<String, Value>,
    node_id: &str,
    role: &str,
    visited: &mut std::collections::HashSet<String>,
    depth: usize,
) -> Option<String> {
    if depth > 12 || !visited.insert(node_id.to_string()) {
        return None;
    }
    let node = nodes.get(node_id)?;
    let inp = node.get("inputs").and_then(Value::as_object)?;
    let direct_fields: &[&str] = if role == "positive" {
        &["prompt", "text", "string", "text_g"]
    } else {
        &["negative_prompt", "text", "prompt", "string", "text_g"]
    };
    if direct_fields.iter().any(|f| inp.contains_key(*f)) {
        return Some(node_id.to_string());
    }
    let passthrough_fields: &[&str] = if role == "positive" {
        &["positive", "conditioning", "conditioning_1", "conditioning_to"]
    } else {
        &["negative", "conditioning", "conditioning_1", "conditioning_to"]
    };
    for &pf in passthrough_fields {
        if let Some(up_id) = link_target_id(inp.get(pf))
            && let Some(found) =
                trace_conditioning_encoder_node(nodes, &up_id, role, visited, depth + 1)
        {
            return Some(found);
        }
    }
    None
}

/// Returns `true` if `prompt` contains either an explicit `{SUBJECT}` placeholder
/// (case-insensitive) or the standalone ALL-CAPS word `SUBJECT`.
pub fn prompt_has_pose_subject(prompt: &str) -> bool {
    if prompt.to_ascii_uppercase().contains("{SUBJECT}") {
        return true;
    }
    contains_standalone_allcaps_subject(prompt)
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn contains_standalone_allcaps_subject(s: &str) -> bool {
    let bytes = s.as_bytes();
    let needle = b"SUBJECT";
    let mut i = 0usize;
    while i + needle.len() <= bytes.len() {
        if &bytes[i..i + needle.len()] == needle {
            let left_ok = i == 0 || !is_word_byte(bytes[i - 1]);
            let right_ok =
                i + needle.len() == bytes.len() || !is_word_byte(bytes[i + needle.len()]);
            if left_ok && right_ok {
                return true;
            }
        }
        i += 1;
    }
    false
}

/// Ensures a Pose workflow prompt contains the required subject interpolation placeholder
/// (default `"{SUBJECT}"`):
/// 1. Normalizes explicit `{subject}` (any case) to exact `placeholder` (`"{SUBJECT}"`).
/// 2. Replaces any standalone ALL-CAPS word `SUBJECT` with `placeholder` (`"{SUBJECT}"`).
/// 3. Otherwise auto-prepends `"{placeholder}, "` so subject likeness never silently breaks.
/// Returns `(final_prompt, was_auto_prepended)`.
pub fn ensure_pose_subject_placeholder(prompt: &str, placeholder: &str) -> (String, bool) {
    let trimmed = prompt.trim();
    let ph = if placeholder.trim().is_empty() {
        "{SUBJECT}"
    } else {
        placeholder.trim()
    };
    if trimmed.is_empty() {
        return (ph.to_string(), true);
    }
    // Pass 1: Normalize any explicit `{subject}` (case-insensitive) to exact `ph`, AND replace
    // any standalone ALL-CAPS `SUBJECT` not already inside braces with `ph`.
    let ph_low = ph.to_ascii_lowercase();
    let has_braced = trimmed.to_ascii_lowercase().contains(&ph_low);
    let has_allcaps = contains_standalone_allcaps_subject(trimmed);
    if !has_braced && !has_allcaps {
        return (format!("{ph}, {trimmed}"), true);
    }

    let bytes = trimmed.as_bytes();
    let needle = b"SUBJECT";
    let mut out = String::with_capacity(trimmed.len() + 8);
    let mut i = 0usize;
    while i < trimmed.len() {
        if i + ph_low.len() <= trimmed.len()
            && trimmed.is_char_boundary(i)
            && trimmed.is_char_boundary(i + ph_low.len())
            && trimmed[i..i + ph_low.len()].eq_ignore_ascii_case(ph)
        {
            out.push_str(ph);
            i += ph_low.len();
            continue;
        }
        if i + needle.len() <= bytes.len() && &bytes[i..i + needle.len()] == needle {
            let left_ok = i == 0 || !is_word_byte(bytes[i - 1]);
            let right_ok =
                i + needle.len() == bytes.len() || !is_word_byte(bytes[i + needle.len()]);
            if left_ok && right_ok {
                out.push_str(ph);
                i += needle.len();
                continue;
            }
        }
        if let Some(ch) = trimmed[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    (out, false)
}

pub fn inspect_comfy_workflow(workflow: &Value) -> WorkflowInfo {
    let mut info = WorkflowInfo {
        positive_field: "text".to_string(),
        negative_field: "text".to_string(),
        seed_field: "seed".to_string(),
        ..Default::default()
    };
    let Some(nodes) = workflow.as_object() else {
        return info;
    };

    // 1. Locate KSampler (or SamplerCustom)
    let mut sampler_id: Option<String> = None;
    for (nid, node) in nodes {
        let Some(ct) = node.get("class_type").and_then(Value::as_str) else {
            continue;
        };
        if matches!(
            ct,
            "KSampler" | "KSamplerAdvanced" | "SamplerCustom" | "SamplerCustomAdvanced"
        ) {
            sampler_id = Some(nid.clone());
            break;
        }
    }
    info.sampler_id = sampler_id.clone();

    if let Some(ref sid) = sampler_id
        && let Some(s_inputs) = nodes
            .get(sid)
            .and_then(|n| n.get("inputs"))
            .and_then(Value::as_object)
    {
        if let Some(steps) = s_inputs.get("steps").and_then(Value::as_u64) {
            info.defaults.steps = Some(steps as u32);
        }
        if let Some(cfg) = s_inputs.get("cfg").and_then(Value::as_f64) {
            info.defaults.cfg = Some(cfg);
        }
        if let Some(sn) = s_inputs.get("sampler_name").and_then(Value::as_str) {
            info.defaults.sampler_name = Some(sn.to_string());
        }
        if let Some(sc) = s_inputs.get("scheduler").and_then(Value::as_str) {
            info.defaults.scheduler = Some(sc.to_string());
        }
        if let Some(den) = s_inputs.get("denoise").and_then(Value::as_f64) {
            info.denoise_id = Some(sid.clone());
            info.denoise_field = "denoise".to_string();
            info.defaults.denoise = Some(den);
        }

        // Positive & negative prompt nodes via KSampler links (following conditioning wrappers
        // such as `InpaintModelConditioning` -> `FluxGuidance` -> `CLIPTextEncode`).
        // Note: combined edit encoders like `TextEncodeQwenImage21` put BOTH `prompt` and
        // `negative_prompt` on the SAME node, so negative lookup checks `negative_prompt` first!
        for role in ["positive", "negative"] {
            if let Some(raw_tid) = link_target_id(s_inputs.get(role))
                && let Some(tid) = trace_conditioning_encoder_node(
                    nodes,
                    &raw_tid,
                    role,
                    &mut std::collections::HashSet::new(),
                    0,
                )
                && let Some(tinp) = nodes
                    .get(&tid)
                    .and_then(|n| n.get("inputs"))
                    .and_then(Value::as_object)
            {
                let candidates: &[&str] = if role == "positive" {
                    &["prompt", "text", "string", "text_g"]
                } else {
                    &["negative_prompt", "text", "prompt", "string", "text_g"]
                };
                for &cand in candidates {
                    if let Some(v) = tinp.get(cand) {
                        if !is_link(v) {
                            if role == "positive" {
                                info.positive_id = Some(tid.clone());
                                info.positive_field = cand.to_string();
                                if let Some(s) = v.as_str()
                                    && s.to_ascii_uppercase().contains("{SUBJECT}")
                                {
                                    info.subject_placeholder = Some("{SUBJECT}".to_string());
                                }
                                if let Some(res_val) = tinp.get("resolution").and_then(Value::as_u64) {
                                    info.edit_res_id = Some(tid.clone());
                                    info.edit_res_field = "resolution".to_string();
                                    info.defaults.edit_resolution = Some(res_val as u32);
                                }
                            } else {
                                // Never alias negative onto the exact same node+field as positive!
                                if info.positive_id.as_deref() == Some(tid.as_str())
                                    && info.positive_field == cand
                                {
                                    continue;
                                }
                                info.negative_id = Some(tid.clone());
                                info.negative_field = cand.to_string();
                                info.defaults.negative_prompt = v
                                    .as_str()
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .map(str::to_string);
                            }
                            break;
                        } else if role == "positive"
                            && let Some(up_id) = link_target_id(Some(v))
                        {
                            let mut visited = std::collections::HashSet::new();
                            let (found, ph) =
                                trace_upstream_prompt_node(nodes, &up_id, &mut visited, 0);
                            if let Some((pid, pfld)) = found {
                                info.positive_id = Some(pid);
                                info.positive_field = pfld;
                                if ph.is_some() {
                                    info.subject_placeholder = ph;
                                }
                                if let Some(res_val) = tinp.get("resolution").and_then(Value::as_u64) {
                                    info.edit_res_id = Some(tid.clone());
                                    info.edit_res_field = "resolution".to_string();
                                    info.defaults.edit_resolution = Some(res_val as u32);
                                }
                                break;
                            }
                        }
                    }
                }
            }
        }

        // Seed: follow link or use scalar directly on KSampler
        for sfld in ["seed", "noise_seed"] {
            if let Some(sval) = s_inputs.get(sfld) {
                if let Some(tid) = link_target_id(Some(sval)) {
                    if let Some(tinp) = nodes
                        .get(&tid)
                        .and_then(|n| n.get("inputs"))
                        .and_then(Value::as_object)
                    {
                        for cf in ["seed", "noise_seed", "value"] {
                            if let Some(v) = tinp.get(cf)
                                && !is_link(v)
                            {
                                info.seed_id = Some(tid.clone());
                                info.seed_field = cf.to_string();
                                break;
                            }
                        }
                    }
                } else if !is_link(sval) {
                    info.seed_id = Some(sid.clone());
                    info.seed_field = sfld.to_string();
                }
                if info.seed_id.is_some() {
                    break;
                }
            }
        }

        // Latent & ResolutionSelector via KSampler.latent_image
        if let Some(lat_id) = link_target_id(s_inputs.get("latent_image"))
            && let Some(linp) = nodes
                .get(&lat_id)
                .and_then(|n| n.get("inputs"))
                .and_then(Value::as_object)
        {
            info.latent_id = Some(lat_id.clone());
            if let Some(w_link) = link_target_id(linp.get("width")) {
                if let Some(rinp) = nodes
                    .get(&w_link)
                    .and_then(|n| n.get("inputs"))
                    .and_then(Value::as_object)
                    && (rinp.contains_key("megapixels") || rinp.contains_key("aspect_ratio"))
                {
                    info.resolution_id = Some(w_link);
                    if let Some(mp) = rinp.get("megapixels").and_then(Value::as_f64) {
                        info.defaults.megapixels = Some(mp);
                    }
                    if let Some(ar) = rinp.get("aspect_ratio").and_then(Value::as_str) {
                        info.defaults.aspect_ratio = Some(ar.to_string());
                    }
                    if let Some(m) = rinp.get("multiple").and_then(Value::as_u64) {
                        info.defaults.multiple = Some(m as u32);
                    }
                }
            } else if let (Some(w), Some(h)) = (
                linp.get("width").and_then(Value::as_f64),
                linp.get("height").and_then(Value::as_f64),
            ) {
                let wi = w.round() as u32;
                let hi = h.round() as u32;
                info.defaults.width = Some(wi);
                info.defaults.height = Some(hi);
                info.defaults.megapixels =
                    Some(((wi as f64 * hi as f64) / 1_000_000.0 * 100.0).round() / 100.0);
            }
        }
    }

    // Fallback scans if any core node wasn't linked through KSampler
    if info.resolution_id.is_none() {
        for (nid, node) in nodes {
            let Some(inp) = node.get("inputs").and_then(Value::as_object) else {
                continue;
            };
            if inp.contains_key("megapixels") && inp.contains_key("aspect_ratio") {
                info.resolution_id = Some(nid.clone());
                if info.defaults.megapixels.is_none() {
                    info.defaults.megapixels = inp.get("megapixels").and_then(Value::as_f64);
                }
                if info.defaults.aspect_ratio.is_none() {
                    info.defaults.aspect_ratio = inp
                        .get("aspect_ratio")
                        .and_then(Value::as_str)
                        .map(str::to_string);
                }
                if info.defaults.multiple.is_none() {
                    info.defaults.multiple =
                        inp.get("multiple").and_then(Value::as_u64).map(|v| v as u32);
                }
                break;
            }
        }
    }

    if info.seed_id.is_none() {
        for (nid, node) in nodes {
            let ct = node
                .get("class_type")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_lowercase();
            let Some(inp) = node.get("inputs").and_then(Value::as_object) else {
                continue;
            };
            if ct.contains("seed") || ct.contains("noise") {
                for cf in ["seed", "noise_seed"] {
                    if let Some(v) = inp.get(cf)
                        && !is_link(v)
                    {
                        info.seed_id = Some(nid.clone());
                        info.seed_field = cf.to_string();
                        break;
                    }
                }
            }
            if info.seed_id.is_some() {
                break;
            }
        }
    }

    if info.positive_id.is_none() {
        for (nid, node) in nodes {
            let ct = node.get("class_type").and_then(Value::as_str).unwrap_or("");
            let title = node
                .get("_meta")
                .and_then(|m| m.get("title"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_lowercase();
            let Some(inp) = node.get("inputs").and_then(Value::as_object) else {
                continue;
            };
            if ct == "CLIPTextEncode" && !title.contains("negative") && inp.contains_key("text") {
                info.positive_id = Some(nid.clone());
                info.positive_field = "text".to_string();
                break;
            }
        }
    }

    // Detect LoadImage, LoadImageMask, SaveImage, Pose/Inpaint/Cutout/Upscale cues, and CacheCleaner nodes
    let mut scale_candidates: Vec<(u8, String, String, f64)> = Vec::new();
    let mut has_upscale_class = false;
    let mut has_pose_class = false;
    let mut has_inpaint_class = false;
    let mut has_cutout_class = false;
    let mut mask_image_ids: Vec<String> = Vec::new();
    for (nid, node) in nodes {
        let ct = node.get("class_type").and_then(Value::as_str).unwrap_or("");
        let ct_low = ct.to_ascii_lowercase();
        let Some(inp) = node.get("inputs").and_then(Value::as_object) else {
            continue;
        };
        let is_load_mask = (ct == "LoadImageMask" || (ct_low.contains("loadimage") && ct_low.contains("mask")))
            && inp.get("image").is_some_and(|v| !is_link(v));
        let is_load_img = !is_load_mask
            && (ct == "LoadImage" || ct_low.contains("loadimage"))
            && inp.get("image").is_some_and(|v| !is_link(v));
        let is_multi_select_img = (ct == "MultiSelectSubjectImages"
            || ct_low.contains("multiselectsubjectimages")
            || ct_low.contains("multiselectimage"))
            && inp.get("selected_images").is_some_and(|v| !is_link(v));
        if is_load_mask {
            mask_image_ids.push(nid.clone());
            has_inpaint_class = true;
        } else if is_load_img || is_multi_select_img {
            info.load_image_ids.push(nid.clone());
        }
        if ct == "TextEncodeQwenImage21" && info.qwen_edit_encoder_id.is_none() {
            info.qwen_edit_encoder_id = Some(nid.clone());
        }
        if ct == "SaveImage" || ct_low.contains("saveimage") {
            info.save_image_ids.push(nid.clone());
        }
        if ct_low.contains("upscale") || ct_low.contains("seedvr2") {
            has_upscale_class = true;
        }
        if matches!(
            ct,
            "InpaintModelConditioning"
                | "SetLatentNoiseMask"
                | "VAEEncodeForInpaint"
                | "InpaintCropImproved"
                | "InpaintStitchImproved"
                | "InpaintCrop"
                | "InpaintStitch"
        ) || ct_low.contains("inpaint")
        {
            has_inpaint_class = true;
        }
        if matches!(
            ct,
            "RemoveBackground"
                | "LoadBackgroundRemovalModel"
                | "ImageRemoveBackground"
                | "RMBG"
                | "AILab_RMBG"
                | "BiRefNet"
        ) || ct_low.contains("removebackground")
            || ct_low.contains("backgroundremoval")
            || ct_low.contains("rmbg")
            || ct_low.contains("birefnet")
            || ct_low.contains("rembg")
            || ct_low.contains("inspyrenet")
        {
            has_cutout_class = true;
        }
        if matches!(
            ct,
            "SmartPromptCrop"
                | "TextEncodeQwenImage21Multi"
                | "MultiSelectSubjectImages"
                | "MultiViewSubjectAnchor"
                | "SubjectRefAutoCropper"
        ) {
            has_pose_class = true;
        }
        if ct == "StringReplace"
            && info.subject_placeholder.is_none()
            && let Some(find_s) = inp.get("find").and_then(Value::as_str)
            && find_s.trim().eq_ignore_ascii_case("{SUBJECT}")
        {
            info.subject_placeholder = Some(find_s.trim().to_string());
        }
        // Detect scale factor on ResizeImageMaskNode (`resize_type.multiplier`) or `ImageScaleBy` (`scale_by`)
        if let Some(mult) = inp.get("resize_type.multiplier").and_then(Value::as_f64) {
            scale_candidates.push((0, nid.clone(), "resize_type.multiplier".to_string(), mult));
        } else if ct == "ImageScaleBy"
            && let Some(sb) = inp.get("scale_by").and_then(Value::as_f64)
        {
            // Prefer upstream ImageScaleBy wired directly from LoadImage (or with scale_by > 1.0)
            // over an optional downstream post-downscale node (`scale_by: 1`).
            let from_load = link_target_id(inp.get("image"))
                .and_then(|src| nodes.get(&src))
                .and_then(|n| n.get("class_type"))
                .and_then(Value::as_str)
                .is_some_and(|s| s == "LoadImage" || s.to_ascii_lowercase().contains("loadimage"));
            let prio = if from_load {
                0
            } else if sb > 1.01 {
                1
            } else {
                2
            };
            scale_candidates.push((prio, nid.clone(), "scale_by".to_string(), sb));
        }
        if ct == "CacheCleaner"
            || inp
                .get("clean_cache")
                .and_then(Value::as_bool)
                .is_some()
        {
            info.cache_cleaner_ids.push(nid.clone());
        }
    }
    info.load_image_ids.sort();
    info.load_image_id = info.load_image_ids.first().cloned();
    mask_image_ids.sort();
    info.mask_image_id = mask_image_ids.first().cloned();
    info.save_image_ids.sort();
    info.cache_cleaner_ids.sort();
    scale_candidates.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    if let Some((_, sid, sfld, sval)) = scale_candidates.first() {
        info.scale_id = Some(sid.clone());
        info.scale_field = sfld.clone();
        info.defaults.scale_factor = Some(*sval);
    }

    // Classify workflow role:
    // - LoadImage + positive text encoder + (LoadImageMask / Inpaint node) => Inpaint
    // - LoadImage + positive text encoder + ({SUBJECT} placeholder / Pose nodes / fresh canvas without Edit resolution) => Pose
    // - LoadImage + positive text encoder => Edit (e.g. qwen-edit-quality, qwen-edit-turbo, img2img)
    // - LoadImage + (LoadImageMask / Inpaint node) + no text encoder => Inpaint (promptless removal, e.g. lama-remove.json)
    // - LoadImage + Cutout/RemoveBackground node + no text encoder => Cutout
    // - LoadImage + no text encoder (or explicit SeedVR2/Upscale pipeline without prompt) => Upscale
    // - No LoadImage => Create (text-to-image)
    info.role = if info.load_image_id.is_some() {
        if info.positive_id.is_some() {
            if info.mask_image_id.is_some() || has_inpaint_class {
                WorkflowRole::Inpaint
            } else if info.subject_placeholder.is_some()
                || has_pose_class
                || (info.resolution_id.is_some() && info.edit_res_id.is_none())
            {
                if info.subject_placeholder.is_none() {
                    info.subject_placeholder = Some("{SUBJECT}".to_string());
                }
                WorkflowRole::Pose
            } else {
                WorkflowRole::Edit
            }
        } else if info.mask_image_id.is_some() || has_inpaint_class {
            WorkflowRole::Inpaint
        } else if has_cutout_class {
            WorkflowRole::Cutout
        } else {
            WorkflowRole::Upscale
        }
    } else if has_cutout_class && info.positive_id.is_none() {
        WorkflowRole::Cutout
    } else if has_upscale_class && info.positive_id.is_none() {
        WorkflowRole::Upscale
    } else {
        WorkflowRole::Create
    };

    info
}

fn ratio_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(\d+(?:\.\d+)?)\s*[:x/]\s*(\d+(?:\.\d+)?)").unwrap())
}

pub fn resolve_aspect_ratio_choice(
    requested: &str,
    valid_choices: &[String],
    fallback: Option<&str>,
) -> String {
    let default_choices: Vec<String> = if valid_choices.is_empty() {
        COMFY_DEFAULT_ASPECT_RATIOS
            .iter()
            .map(|s| (*s).to_string())
            .collect()
    } else {
        valid_choices.to_vec()
    };
    let default_choice = fallback
        .and_then(|fb| default_choices.iter().find(|c| c.as_str() == fb))
        .cloned()
        .unwrap_or_else(|| default_choices[0].clone());

    let req = requested.trim();
    if req.is_empty() {
        return default_choice;
    }
    let low = req.to_lowercase();
    let norm = match low.as_str() {
        "square" => "1:1",
        "widescreen" | "landscape" | "wide" => "16:9",
        "vertical" | "tall" => "9:16",
        "portrait" => "3:4",
        "standard" => "4:3",
        "classic" | "photo" => "3:2",
        "ultrawide" | "cinema" => "21:9",
        _ => low.as_str(),
    };

    if let Some(exact) = default_choices.iter().find(|c| c.to_lowercase() == low) {
        return exact.clone();
    }

    if let Some(caps) = ratio_regex().captures(norm) {
        let rw: f64 = caps[1].parse().unwrap_or(0.0);
        let rh: f64 = caps[2].parse().unwrap_or(0.0);
        let ratio_tok = format!("{}:{}", &caps[1], &caps[2]);
        for choice in &default_choices {
            let cl = choice.to_lowercase();
            if cl.starts_with(&ratio_tok) || cl.contains(&format!(" {ratio_tok}")) {
                return choice.clone();
            }
        }
        // Snap arbitrary ratios (e.g. 4:5 or 16:10) to closest valid option
        if rw > 0.0 && rh > 0.0 {
            let target_r = rw / rh;
            let mut best_choice: Option<String> = None;
            let mut best_dist = f64::INFINITY;
            for choice in &default_choices {
                if let Some(cc) = ratio_regex().captures(choice) {
                    let cw: f64 = cc[1].parse().unwrap_or(0.0);
                    let ch: f64 = cc[2].parse().unwrap_or(0.0);
                    if cw > 0.0 && ch > 0.0 {
                        let dist = (target_r / (cw / ch)).ln().abs();
                        if dist < best_dist {
                            best_dist = dist;
                            best_choice = Some(choice.clone());
                        }
                    }
                }
            }
            if let Some(best) = best_choice {
                return best;
            }
        }
    }

    if let Some(found) = default_choices
        .iter()
        .find(|c| c.to_lowercase().contains(norm))
    {
        return found.clone();
    }
    default_choice
}

pub fn compute_dims_from_mp_and_ar(mp: f64, aspect_ratio: &str, multiple: u32) -> (u32, u32) {
    let (rw, rh) = ratio_regex()
        .captures(aspect_ratio)
        .map(|c| {
            (
                c[1].parse::<f64>().unwrap_or(1.0),
                c[2].parse::<f64>().unwrap_or(1.0),
            )
        })
        .filter(|(w, h)| *w > 0.0 && *h > 0.0)
        .unwrap_or((1.0, 1.0));
    let total_px = (mp * 1_000_000.0).max((256 * 256) as f64);
    let raw_w = (total_px * (rw / rh)).sqrt();
    let raw_h = raw_w * (rh / rw);
    let step = multiple.max(8) as f64;
    let w = ((raw_w / step).round() * step).max(256.0) as u32;
    let h = ((raw_h / step).round() * step).max(256.0) as u32;
    (w, h)
}

fn random_50bit_seed() -> u64 {
    let bytes = *Uuid::new_v4().as_bytes();
    let raw = u64::from_le_bytes([
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
    ]);
    (raw & ((1u64 << 50) - 1)).max(1)
}

pub fn patch_workflow_json(
    workflow: &Value,
    opts: &ComfyPatchOptions,
) -> Result<(Value, PatchedWorkflowMeta)> {
    let mut patched = workflow.clone();
    let info = inspect_comfy_workflow(&patched);
    let nodes = patched
        .as_object_mut()
        .ok_or_else(|| anyhow!("ComfyUI workflow JSON must be an object"))?;

    if !matches!(info.role, WorkflowRole::Upscale | WorkflowRole::Cutout)
        && !info.is_promptless_inpaint()
    {
        let pos_id = info.positive_id.as_deref().ok_or_else(|| {
            anyhow!("Could not locate a Positive Prompt node in this ComfyUI workflow.")
        })?;
        let pos_inputs = nodes
            .get_mut(pos_id)
            .and_then(|n| n.get_mut("inputs"))
            .and_then(Value::as_object_mut)
            .ok_or_else(|| anyhow!("Positive prompt node '{pos_id}' is missing inputs"))?;
        let keep_builtin_default = info.role == WorkflowRole::Inpaint
            && opts.prompt.trim().is_empty()
            && pos_inputs
                .get(&info.positive_field)
                .and_then(Value::as_str)
                .is_some_and(|s| !s.trim().is_empty());
        if !keep_builtin_default {
            let final_prompt = if info.role == WorkflowRole::Pose {
                let ph = info.subject_placeholder.as_deref().unwrap_or("{SUBJECT}");
                ensure_pose_subject_placeholder(&opts.prompt, ph).0
            } else {
                opts.prompt.clone()
            };
            pos_inputs.insert(info.positive_field.clone(), Value::String(final_prompt));
        }
    }

    let qwen_edit_imgs: Vec<String> = if !opts.input_image_names.is_empty() {
        opts.input_image_names.clone()
    } else if let Some(ref single) = opts.input_image_name {
        vec![single.clone()]
    } else {
        Vec::new()
    };

    if !qwen_edit_imgs.is_empty()
        && let Some(ref enc_id) = info.qwen_edit_encoder_id
        && nodes
            .get(enc_id)
            .and_then(|n| n.get("inputs"))
            .and_then(Value::as_object)
            .is_some()
    {
        // Slot-exact patching & unused-ref pruning for `TextEncodeQwenImage21`:
        // Works seamlessly whether the template has 1 `LoadImage` or 4 pre-wired `LoadImage` nodes!
        // - For `1..=used`: patches existing linked `LoadImage` (or synthesizes one if template had fewer).
        // - For `used+1..=16`: removes unused `images.image_N` keys & orphaned optional `LoadImage` nodes
        //   so 1-image or 2-image edits never crash on missing `ref2.png`/`ref3.png` placeholders or
        //   waste vision tokens duplicating images.
        let existing_slot_targets: Vec<(usize, String)> = {
            let enc_inp = nodes[enc_id]["inputs"].as_object().unwrap();
            (1usize..=16)
                .filter_map(|slot_idx| {
                    let key = format!("images.image_{slot_idx}");
                    link_target_id(enc_inp.get(&key)).map(|tid| (slot_idx, tid))
                })
                .collect()
        };
        let mut next_synth_id: u64 = 9001;
        let mut new_links: Vec<(String, String)> = Vec::new();
        let mut prune_keys: Vec<String> = Vec::new();
        let mut prune_nodes: Vec<String> = Vec::new();

        for (slot_idx, img_name) in qwen_edit_imgs.iter().enumerate().take(16) {
            let one_based = slot_idx + 1;
            let slot_key = format!("images.image_{one_based}");
            if let Some((_, existing_id)) =
                existing_slot_targets.iter().find(|(idx, _)| *idx == one_based)
                && let Some(load_inputs) = nodes
                    .get_mut(existing_id)
                    .and_then(|n| n.get_mut("inputs"))
                    .and_then(Value::as_object_mut)
            {
                load_inputs.insert("image".to_string(), Value::String(img_name.clone()));
            } else {
                while nodes.contains_key(&next_synth_id.to_string()) {
                    next_synth_id += 1;
                }
                let synth_id = next_synth_id.to_string();
                next_synth_id += 1;
                nodes.insert(
                    synth_id.clone(),
                    serde_json::json!({
                        "inputs": { "image": img_name },
                        "class_type": "LoadImage",
                        "_meta": { "title": format!("Reference Image {one_based}") }
                    }),
                );
                new_links.push((slot_key, synth_id));
            }
        }
        for (slot_idx, existing_id) in &existing_slot_targets {
            if *slot_idx > qwen_edit_imgs.len() {
                prune_keys.push(format!("images.image_{slot_idx}"));
                let is_load_img = nodes
                    .get(existing_id)
                    .and_then(|n| n.get("class_type"))
                    .and_then(Value::as_str)
                    .is_some_and(|ct| ct == "LoadImage");
                if is_load_img {
                    prune_nodes.push(existing_id.clone());
                }
            }
        }
        if let Some(enc_inputs) = nodes
            .get_mut(enc_id)
            .and_then(|n| n.get_mut("inputs"))
            .and_then(Value::as_object_mut)
        {
            for (slot_key, synth_id) in new_links {
                enc_inputs.insert(slot_key, serde_json::json!([synth_id, 0]));
            }
            for key in prune_keys {
                enc_inputs.remove(&key);
            }
        }
        for orphan_id in prune_nodes {
            // Only remove if no other surviving node still references `orphan_id`
            let still_used = nodes.iter().any(|(nid, node)| {
                nid != &orphan_id
                    && node
                        .get("inputs")
                        .and_then(Value::as_object)
                        .is_some_and(|inp| {
                            inp.values()
                                .any(|v| link_target_id(Some(v)).as_deref() == Some(orphan_id.as_str()))
                        })
            });
            if !still_used {
                nodes.remove(&orphan_id);
            }
        }
    } else if !opts.input_image_names.is_empty() {
        if info.load_image_ids.is_empty() {
            return Err(anyhow!(
                "Could not locate a LoadImage or MultiSelectSubjectImages node in this ComfyUI workflow."
            ));
        }
        for (idx, load_id) in info.load_image_ids.iter().enumerate() {
            if let Some(load_inputs) = nodes
                .get_mut(load_id)
                .and_then(|n| n.get_mut("inputs"))
                .and_then(Value::as_object_mut)
            {
                if load_inputs.contains_key("selected_images") {
                    let serialized = serde_json::to_string(&opts.input_image_names)
                        .unwrap_or_else(|_| "[]".to_string());
                    load_inputs.insert("selected_images".to_string(), Value::String(serialized));
                } else {
                    let img_name = opts
                        .input_image_names
                        .get(idx)
                        .or_else(|| opts.input_image_names.last());
                    if let Some(name) = img_name {
                        load_inputs.insert("image".to_string(), Value::String(name.clone()));
                    }
                }
            }
        }
    } else if let Some(ref input_img) = opts.input_image_name {
        let load_id = info.load_image_id.as_deref().ok_or_else(|| {
            anyhow!("Could not locate a LoadImage or MultiSelectSubjectImages node in this ComfyUI workflow.")
        })?;
        let load_inputs = nodes
            .get_mut(load_id)
            .and_then(|n| n.get_mut("inputs"))
            .and_then(Value::as_object_mut)
            .ok_or_else(|| anyhow!("Input image node '{load_id}' is missing inputs"))?;
        if load_inputs.contains_key("selected_images") {
            let serialized = serde_json::to_string(&[input_img])
                .unwrap_or_else(|_| "[]".to_string());
            load_inputs.insert("selected_images".to_string(), Value::String(serialized));
        } else {
            load_inputs.insert("image".to_string(), Value::String(input_img.clone()));
        }
    }

    if let Some(ref mask_img) = opts.mask_image_name
        && let Some(ref mask_id) = info.mask_image_id
        && let Some(mask_inputs) = nodes
            .get_mut(mask_id)
            .and_then(|n| n.get_mut("inputs"))
            .and_then(Value::as_object_mut)
    {
        mask_inputs.insert("image".to_string(), Value::String(mask_img.clone()));
    }

    if let (Some(edit_res), Some(res_id)) = (opts.edit_resolution, info.edit_res_id.as_deref())
        && let Some(res_inputs) = nodes
            .get_mut(res_id)
            .and_then(|n| n.get_mut("inputs"))
            .and_then(Value::as_object_mut)
    {
        res_inputs.insert(info.edit_res_field.clone(), Value::from(edit_res));
    }

    if let (Some(den), Some(den_id)) = (opts.denoise, info.denoise_id.as_deref())
        && let Some(den_inputs) = nodes
            .get_mut(den_id)
            .and_then(|n| n.get_mut("inputs"))
            .and_then(Value::as_object_mut)
    {
        let clamped = den.clamp(0.05, 1.0);
        den_inputs.insert(info.denoise_field.clone(), Value::from(clamped));
    }

    // Surgical Masked Inpaint tuning (ONLY when `inpaint_tight_mask == true`; Outpaint & Erase
    // leave their calibrated wide-blur / LaMa / telea graph parameters completely untouched):
    // 1. Tighten `INPAINT_ExpandMask` from Outpaint's wide `grow=18, blur=28` to surgical `grow<=4, blur<=8`.
    // 2. Bypass 256px `INPAINT_InpaintWithModel` (big-lama.pt) on `INPAINT_VAEEncodeInpaintConditioning`
    //    by rewiring `pixels` straight to `LoadImage` so SDXL sees crisp original pixels at lower Strength
    //    and zero 256px LaMa smudge at high Strength.
    // 3. Default Inpaint `denoise` to `0.88` (when user hasn't set an explicit Strength override).
    if opts.inpaint_tight_mask
        && info.role == WorkflowRole::Inpaint
        && info.qwen_edit_encoder_id.is_none()
        && !info.is_promptless_inpaint()
    {
        let lama_ids: std::collections::HashSet<String> = nodes
            .iter()
            .filter_map(|(nid, node)| {
                let ct = node.get("class_type").and_then(Value::as_str)?;
                (ct == "INPAINT_InpaintWithModel").then(|| nid.clone())
            })
            .collect();
        let load_img_id = info.load_image_id.clone();
        for node in nodes.values_mut() {
            let ct = node
                .get("class_type")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let Some(inp) = node.get_mut("inputs").and_then(Value::as_object_mut) else {
                continue;
            };
            if ct == "INPAINT_ExpandMask" {
                if let Some(g) = inp.get("grow").and_then(Value::as_i64)
                    && g > 4
                {
                    inp.insert("grow".to_string(), Value::from(4));
                }
                if let Some(b) = inp.get("blur").and_then(Value::as_i64)
                    && b > 8
                {
                    inp.insert("blur".to_string(), Value::from(8));
                }
            } else if ct == "INPAINT_VAEEncodeInpaintConditioning"
                && let Some(ref lid) = load_img_id
                && let Some(src_id) = link_target_id(inp.get("pixels"))
                && lama_ids.contains(&src_id)
            {
                inp.insert("pixels".to_string(), serde_json::json!([lid, 0]));
            }
        }
        if opts.denoise.is_none()
            && let Some(den_id) = info.denoise_id.as_deref()
            && let Some(den_inputs) = nodes
                .get_mut(den_id)
                .and_then(|n| n.get_mut("inputs"))
                .and_then(Value::as_object_mut)
        {
            den_inputs.insert(info.denoise_field.clone(), Value::from(0.88));
        }
    }

    // Masked Qwen 2.1 Inpaint (`qwen-inpaint-turbo`, `qwen-edit-turbo`, `qwen-edit-quality`):
    // - Native `qwen-inpaint-turbo` (`info.mask_image_id.is_some()` + `latent_image` wired to
    //   `TextEncodeQwenImage21` empty latent `["11", 2]`) MUST sample at full `denoise = 1.0`
    //   with Qwen's native `shift = 3.5` (lowering shift/denoise or forcing DifferentialDiffusion
    //   starves Qwen 2.1 Turbo's 6-step flow trajectory and leaves masks unchanged!). Jinr.ai
    //   then aligns & composites strictly inside the painted mask via perimeter anchor registration
    //   and RGB exposure harmonization.
    // - Legacy `qwen-edit-*` (`info.mask_image_id.is_none()`): injects `LoadImageMask` ->
    //   `GrowMask(2)` -> `ImageBlur(6, 2.5)` -> `VAEEncode` -> `SetLatentNoiseMask` at native
    //   `shift = 3.5` and `denoise = 1.0` (NO `DifferentialDiffusion` dampening) so GGUF edits
    //   stay framing-locked without starving the edit signal.
    if opts.inpaint_tight_mask
        && let Some(ref enc_id) = info.qwen_edit_encoder_id
    {
        let ksampler_id = nodes.iter().find_map(|(nid, n)| {
            let ct = n.get("class_type").and_then(Value::as_str)?;
            matches!(
                ct,
                "KSampler" | "KSamplerAdvanced" | "SamplerCustom" | "SamplerCustomAdvanced"
            )
            .then(|| nid.clone())
        });
        let latent_from_encoder = ksampler_id
            .as_deref()
            .and_then(|kid| nodes.get(kid))
            .and_then(|n| n.get("inputs"))
            .and_then(|inp| link_target_id(inp.get("latent_image")))
            .is_some_and(|src| src == *enc_id);

        if info.mask_image_id.is_some() && latent_from_encoder {
            // Native empty-latent Qwen inpaint MUST keep denoise == 1.0 (any lower value on an
            // empty latent under-denoises the image).
            if let Some(den_id) = info.denoise_id.as_deref()
                && let Some(den_inputs) = nodes
                    .get_mut(den_id)
                    .and_then(|n| n.get_mut("inputs"))
                    .and_then(Value::as_object_mut)
            {
                den_inputs.insert(info.denoise_field.clone(), Value::from(1.0));
            }
        } else if info.mask_image_id.is_none()
            && let Some(ref mask_img) = opts.mask_image_name
        {
            let primary_load_id = nodes
                .get(enc_id)
                .and_then(|n| n.get("inputs"))
                .and_then(|inp| link_target_id(inp.get("images.image_1")))
                .or_else(|| info.load_image_id.clone());
            let vae_link = nodes
                .get(enc_id)
                .and_then(|n| n.get("inputs"))
                .and_then(|inp| inp.get("vae"))
                .cloned()
                .or_else(|| {
                    nodes.iter().find_map(|(nid, n)| {
                        (n.get("class_type").and_then(Value::as_str) == Some("VAELoader"))
                            .then(|| serde_json::json!([nid, 0]))
                    })
                });

            if let (Some(load_id), Some(vae_ref), Some(ks_id)) =
                (primary_load_id, vae_link, ksampler_id)
            {
                let mut next_id: u64 = 9101;
                let mut alloc = |map: &serde_json::Map<String, Value>| -> String {
                    while map.contains_key(&next_id.to_string()) {
                        next_id += 1;
                    }
                    let s = next_id.to_string();
                    next_id += 1;
                    s
                };
                let mask_load_id = alloc(nodes);
                let mask_grow_id = alloc(nodes);
                let mask_blur_id = alloc(nodes);
                let vae_enc_id = alloc(nodes);
                let noise_mask_id = alloc(nodes);

                nodes.insert(
                    mask_load_id.clone(),
                    serde_json::json!({
                        "inputs": {
                            "image": mask_img,
                            "channel": "red"
                        },
                        "class_type": "LoadImageMask",
                        "_meta": { "title": "Inpaint Mask (Pixel-Locked Qwen)" }
                    }),
                );
                nodes.insert(
                    mask_grow_id.clone(),
                    serde_json::json!({
                        "inputs": {
                            "mask": [mask_load_id, 0],
                            "expand": 2,
                            "tapered_corners": true
                        },
                        "class_type": "GrowMask",
                        "_meta": { "title": "Tight Mask Expand" }
                    }),
                );
                nodes.insert(
                    mask_blur_id.clone(),
                    serde_json::json!({
                        "inputs": {
                            "image": [mask_grow_id, 0],
                            "blur_radius": 6,
                            "sigma": 2.5
                        },
                        "class_type": "ImageBlur",
                        "_meta": { "title": "Feather Latent Mask" }
                    }),
                );
                nodes.insert(
                    vae_enc_id.clone(),
                    serde_json::json!({
                        "inputs": {
                            "pixels": [load_id, 0],
                            "vae": vae_ref
                        },
                        "class_type": "VAEEncode",
                        "_meta": { "title": "Encode Original Crop Latent" }
                    }),
                );
                nodes.insert(
                    noise_mask_id.clone(),
                    serde_json::json!({
                        "inputs": {
                            "samples": [vae_enc_id, 0],
                            "mask": [mask_blur_id, 0]
                        },
                        "class_type": "SetLatentNoiseMask",
                        "_meta": { "title": "Lock Unmasked Latent" }
                    }),
                );

                if let Some(ks_inputs) = nodes
                    .get_mut(&ks_id)
                    .and_then(|n| n.get_mut("inputs"))
                    .and_then(Value::as_object_mut)
                {
                    ks_inputs.insert(
                        "latent_image".to_string(),
                        serde_json::json!([noise_mask_id, 0]),
                    );
                }
            }
        }
    }

    if let (Some(scale), Some(sc_id)) = (opts.scale_factor, info.scale_id.as_deref())
        && let Some(sc_inputs) = nodes
            .get_mut(sc_id)
            .and_then(|n| n.get_mut("inputs"))
            .and_then(Value::as_object_mut)
    {
        let clamped = scale.clamp(1.0, 8.0);
        let val = if (clamped.fract()).abs() < 1e-6 {
            Value::from(clamped.round() as i64)
        } else {
            Value::from(clamped)
        };
        sc_inputs.insert(info.scale_field.clone(), val);
    }

    if let (Some(neg_text), Some(neg_id)) = (&opts.negative_prompt, info.negative_id.as_deref())
        && let Some(neg_inputs) = nodes
            .get_mut(neg_id)
            .and_then(|n| n.get_mut("inputs"))
            .and_then(Value::as_object_mut)
    {
        neg_inputs.insert(info.negative_field.clone(), Value::String(neg_text.clone()));
    }

    let used_seed = opts.seed.unwrap_or_else(random_50bit_seed);
    if let Some(ref seed_id) = info.seed_id
        && let Some(seed_inputs) = nodes
            .get_mut(seed_id)
            .and_then(|n| n.get_mut("inputs"))
            .and_then(Value::as_object_mut)
    {
        seed_inputs.insert(info.seed_field.clone(), Value::from(used_seed));
    }

    let cap = if opts.max_mp > 0.0 {
        opts.max_mp.max(0.5)
    } else {
        DEFAULT_COMFY_MAX_MP
    };
    let mut used_mp = info.defaults.megapixels;
    let mut used_ar = info.defaults.aspect_ratio.clone();
    if let Some(req_mp) = opts.megapixels {
        used_mp = Some((req_mp.clamp(0.25, cap) * 100.0).round() / 100.0);
    }
    if let Some(ref req_ar) = opts.aspect_ratio
        && !req_ar.trim().is_empty()
    {
        used_ar = Some(resolve_aspect_ratio_choice(
            req_ar,
            &opts.valid_aspect_ratios,
            info.defaults.aspect_ratio.as_deref(),
        ));
    }

    if let Some(ref res_id) = info.resolution_id {
        if let Some(rinp) = nodes
            .get_mut(res_id)
            .and_then(|n| n.get_mut("inputs"))
            .and_then(Value::as_object_mut)
        {
            if let Some(mp) = used_mp
                && rinp.contains_key("megapixels")
            {
                let v = if (mp.fract()).abs() < 1e-9 {
                    Value::from(mp.round() as i64)
                } else {
                    Value::from(mp)
                };
                rinp.insert("megapixels".to_string(), v);
            }
            if let Some(ref ar) = used_ar
                && rinp.contains_key("aspect_ratio")
            {
                rinp.insert("aspect_ratio".to_string(), Value::String(ar.clone()));
            }
        }
    } else if let Some(ref lat_id) = info.latent_id
        && (opts.megapixels.is_some() || opts.aspect_ratio.is_some())
        && let Some(linp) = nodes
            .get_mut(lat_id)
            .and_then(|n| n.get_mut("inputs"))
            .and_then(Value::as_object_mut)
    {
        let width_is_scalar = linp.get("width").map(|v| !is_link(v)).unwrap_or(false);
        let height_is_scalar = linp.get("height").map(|v| !is_link(v)).unwrap_or(false);
        if width_is_scalar && height_is_scalar {
            let mp_val = used_mp.unwrap_or(1.0);
            let ar_val = used_ar.as_deref().unwrap_or("1:1");
            let mult = info.defaults.multiple.unwrap_or(32);
            let (w, h) = compute_dims_from_mp_and_ar(mp_val, ar_val, mult);
            linp.insert("width".to_string(), Value::from(w));
            linp.insert("height".to_string(), Value::from(h));
        }
    }

    let mut used_steps = info.defaults.steps;
    let mut used_cfg = info.defaults.cfg;
    let mut used_sampler = info.defaults.sampler_name.clone();
    let mut used_sched = info.defaults.scheduler.clone();

    if let Some(ref sid) = info.sampler_id
        && let Some(sinp) = nodes
            .get_mut(sid)
            .and_then(|n| n.get_mut("inputs"))
            .and_then(Value::as_object_mut)
    {
        if let Some(st) = opts.steps
            && sinp.contains_key("steps")
        {
            sinp.insert("steps".to_string(), Value::from(st));
            used_steps = Some(st);
        }
        if let Some(c) = opts.cfg
            && sinp.contains_key("cfg")
        {
            sinp.insert("cfg".to_string(), Value::from(c));
            used_cfg = Some(c);
        }
        if let Some(ref sn) = opts.sampler_name
            && !sn.trim().is_empty()
            && sinp.contains_key("sampler_name")
        {
            sinp.insert("sampler_name".to_string(), Value::String(sn.clone()));
            used_sampler = Some(sn.clone());
        }
        if let Some(ref sc) = opts.scheduler
            && !sc.trim().is_empty()
            && sinp.contains_key("scheduler")
        {
            sinp.insert("scheduler".to_string(), Value::String(sc.clone()));
            used_sched = Some(sc.clone());
        }
    }

    if let Some(clean) = opts.clean_cache {
        for cc_id in &info.cache_cleaner_ids {
            if let Some(cc_inp) = nodes
                .get_mut(cc_id)
                .and_then(|n| n.get_mut("inputs"))
                .and_then(Value::as_object_mut)
                && cc_inp.contains_key("clean_cache")
            {
                cc_inp.insert("clean_cache".to_string(), Value::Bool(clean));
            }
        }
    }

    let meta = PatchedWorkflowMeta {
        seed: used_seed,
        megapixels: used_mp,
        aspect_ratio: used_ar,
        steps: used_steps,
        cfg: used_cfg,
        sampler_name: used_sampler,
        scheduler: used_sched,
        clean_cache: opts.clean_cache,
    };
    Ok((patched, meta))
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedComfyMultilineCommand {
    pub overrides: RenderOverrides,
    pub edit_resolution: Option<u32>,
    pub source_image_hint: Option<String>,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComfyMultilineError {
    MissingBody {
        cmd: String,
        body_name: &'static str,
    },
    UnknownHeaderToken {
        cmd: String,
        token: String,
        body_name: &'static str,
    },
}

impl ComfyMultilineError {
    pub fn display_message(&self) -> String {
        match self {
            Self::MissingBody { cmd, body_name } => format!(
                "Press Enter to put your {body_name} on a new line below `{cmd}` (optional settings stay on Line 1)"
            ),
            Self::UnknownHeaderToken {
                cmd,
                token,
                body_name,
            } => format!(
                "Unknown option '{token}' on Line 1 of `{cmd}` — press Enter to put your {body_name} on the next line"
            ),
        }
    }
}

/// Strictly parses a multiline Studio slash command (`/create-image`, `/edit-image`, `/pose-image`, `/draw-image`, `/draft-prompt`):
/// - **Line 1:** `/cmd [optional typed settings only]` (omitting settings uses configured defaults)
/// - **Line 2+:** literal `<prompt>` / `<instruction>` / `<description>` (never scanned for flags)
///
/// Rejects unknown tokens on Line 1 and missing Line 2+ bodies with clear user-facing errors.
pub fn parse_comfy_multiline_command(
    raw_prompt: &str,
    cmd: &str,
    workflows: &[ComfyWorkflowSummary],
) -> std::result::Result<ParsedComfyMultilineCommand, ComfyMultilineError> {
    let cmd_low = cmd.trim().to_ascii_lowercase();
    let body_name = match cmd_low.as_str() {
        "/edit-image" | "/draft-image-edit" | "/render-image-edit" => "edit instruction",
        "/pose-image" => "pose prompt",
        "/render-image-prompt" | "/draft-image-prompt" => "image description",
        _ => "image prompt",
    };

    // Normalize all OS & clipboard line endings (Windows `\r\n`, classic Mac `\r`,
    // Unicode Line/Paragraph Separators `\u{2028}`/`\u{2029}`) to `\n` so Line 1 / Line 2+
    // splitting and the returned prompt body behave identically on Linux, macOS, and Windows.
    let normalized = raw_prompt
        .replace("\r\n", "\n")
        .replace(['\r', '\u{2028}', '\u{2029}'], "\n");
    let trimmed_start = normalized.trim_start();
    // Split strictly at the first newline so Line 1 is header-only and Line 2+ is body-only.
    let (first_line, body_raw) = match trimmed_start.split_once('\n') {
        Some((l1, rest)) => (l1, rest),
        None => (trimmed_start, ""),
    };
    let header_args_raw = first_line
        .split_once(char::is_whitespace)
        .map(|(_, r)| r.trim())
        .unwrap_or("");
    // Allow lossless round-trip AND explicit targeting of `/edit-image (file.png)` &
    // `/pose-image (file.png)` turns by capturing an optional parenthesized source-image tag on Line 1.
    let is_edit_family = matches!(
        cmd_low.as_str(),
        "/edit-image" | "/draft-image-edit" | "/render-image-edit"
    );
    let (source_image_hint, header_args) = if (is_edit_family || cmd_low == "/pose-image")
        && header_args_raw.starts_with('(')
        && let Some(close_idx) = header_args_raw.find(')')
    {
        let hint = header_args_raw[1..close_idx].trim();
        let rest = header_args_raw[close_idx + 1..].trim();
        (
            (!hint.is_empty()).then(|| hint.to_string()),
            rest,
        )
    } else {
        (None, header_args_raw)
    };

    let mut overrides = RenderOverrides::default();
    let mut edit_resolution: Option<u32> = None;

    if is_edit_family {
        let edit_wfs = workflows_for_role(workflows, WorkflowRole::Edit);
        for tok in header_args.split_whitespace() {
            let clean_tok = tok.trim_matches(',');
            if overrides.workflow.is_none()
                && let Some(w) = edit_wfs
                    .iter()
                    .find(|w| w.stem.eq_ignore_ascii_case(clean_tok))
            {
                overrides.workflow = Some(w.stem.clone());
                continue;
            }
            if edit_resolution.is_none()
                && let Some(px) = parse_edit_res_token(clean_tok)
            {
                edit_resolution = Some(px);
                continue;
            }
            let low = clean_tok.to_ascii_lowercase();
            if cmd_low != "/draft-image-edit"
                && overrides.batch_count.is_none()
                && let Some(rest) = low.strip_prefix('x')
                && let Ok(n) = rest.parse::<u8>()
                && (1..=4).contains(&n)
            {
                overrides.batch_count = Some(n);
                continue;
            }
            return Err(ComfyMultilineError::UnknownHeaderToken {
                cmd: cmd_low,
                token: clean_tok.to_string(),
                body_name,
            });
        }
    } else if cmd_low == "/pose-image" {
        let pose_wfs = workflows_for_role(workflows, WorkflowRole::Pose);
        if !header_args.is_empty() {
            let parsed = parse_render_overrides(header_args, &pose_wfs);
            if !parsed.leftover_text.trim().is_empty() {
                let first_bad = parsed
                    .leftover_text
                    .split_whitespace()
                    .next()
                    .unwrap_or(header_args)
                    .to_string();
                return Err(ComfyMultilineError::UnknownHeaderToken {
                    cmd: cmd_low,
                    token: first_bad,
                    body_name,
                });
            }
            overrides = parsed;
        }
    } else {
        let create_wfs = {
            let sub = workflows_for_role(workflows, WorkflowRole::Create);
            if sub.is_empty() {
                workflows.to_vec()
            } else {
                sub
            }
        };
        if !header_args.is_empty() {
            let parsed = parse_render_overrides(header_args, &create_wfs);
            if !parsed.leftover_text.trim().is_empty() {
                let first_bad = parsed
                    .leftover_text
                    .split_whitespace()
                    .next()
                    .unwrap_or(header_args)
                    .to_string();
                return Err(ComfyMultilineError::UnknownHeaderToken {
                    cmd: cmd_low,
                    token: first_bad,
                    body_name,
                });
            }
            overrides = parsed;
            if cmd_low == "/draft-image-prompt" && overrides.batch_count.is_some() {
                return Err(ComfyMultilineError::UnknownHeaderToken {
                    cmd: cmd_low,
                    token: format!("x{}", overrides.batch_count.unwrap()),
                    body_name,
                });
            }
        }
    }

    let body = body_raw.trim().to_string();
    if body.is_empty() {
        return Err(ComfyMultilineError::MissingBody {
            cmd: cmd_low,
            body_name,
        });
    }

    Ok(ParsedComfyMultilineCommand {
        overrides,
        edit_resolution,
        source_image_hint,
        body,
    })
}

pub fn parse_render_overrides(
    arg_text: &str,
    workflows: &[ComfyWorkflowSummary],
) -> RenderOverrides {
    static MP_RE: OnceLock<Regex> = OnceLock::new();
    static BATCH_RE: OnceLock<Regex> = OnceLock::new();
    static SEED_RE: OnceLock<Regex> = OnceLock::new();
    static STEPS_RE: OnceLock<Regex> = OnceLock::new();
    static CFG_RE: OnceLock<Regex> = OnceLock::new();
    static AR_RE: OnceLock<Regex> = OnceLock::new();

    let mp_re = MP_RE.get_or_init(|| Regex::new(r"^(\d+(?:\.\d+)?)mp$").unwrap());
    let batch_re =
        BATCH_RE.get_or_init(|| Regex::new(r"^(?:x([1-4])|([1-4])x|batch[=:]?([1-4]))$").unwrap());
    let seed_re = SEED_RE.get_or_init(|| Regex::new(r"^seed[=:](\d+)$").unwrap());
    let steps_re = STEPS_RE.get_or_init(|| Regex::new(r"^steps[=:](\d+)$").unwrap());
    let cfg_re = CFG_RE.get_or_init(|| Regex::new(r"^cfg[=:](\d+(?:\.\d+)?)$").unwrap());
    let ar_re = AR_RE.get_or_init(|| Regex::new(r"^\d+[:/]\d+$").unwrap());

    const AR_WORDS: &[&str] = &[
        "square",
        "widescreen",
        "landscape",
        "wide",
        "vertical",
        "tall",
        "portrait",
        "standard",
        "classic",
        "photo",
        "ultrawide",
        "cinema",
    ];

    let mut out = RenderOverrides::default();
    let mut leftover = Vec::new();
    for tok in arg_text.split_whitespace() {
        let low = tok.trim_matches(',').to_lowercase();
        if let Some(c) = mp_re.captures(&low)
            && let Ok(v) = c[1].parse::<f64>()
        {
            out.megapixels = Some(v);
            continue;
        }
        if let Some(c) = batch_re.captures(&low) {
            let digits = c
                .get(1)
                .or_else(|| c.get(2))
                .or_else(|| c.get(3))
                .map(|m| m.as_str())
                .unwrap_or("1");
            if let Ok(v) = digits.parse::<u8>() {
                out.batch_count = Some(v);
                continue;
            }
        }
        if let Some(c) = seed_re.captures(&low)
            && let Ok(v) = c[1].parse::<u64>()
        {
            out.seed = Some(v);
            continue;
        }
        if let Some(c) = steps_re.captures(&low)
            && let Ok(v) = c[1].parse::<u32>()
        {
            out.steps = Some(v.clamp(1, 100));
            continue;
        }
        if let Some(c) = cfg_re.captures(&low)
            && let Ok(v) = c[1].parse::<f64>()
            && v.is_finite()
        {
            out.cfg = Some(v.clamp(0.5, 25.0));
            continue;
        }
        if ar_re.is_match(&low) || AR_WORDS.contains(&low.as_str()) {
            out.aspect_ratio = Some(low);
            continue;
        }
        if let Some(explicit_wf) = low
            .strip_prefix("workflow=")
            .or_else(|| low.strip_prefix("workflow:"))
            .or_else(|| low.strip_prefix("wf="))
            .or_else(|| low.strip_prefix("wf:"))
            && let Some(wf) = resolve_comfy_workflow(workflows, explicit_wf)
        {
            out.workflow = Some(wf.stem);
            continue;
        }
        let clean_wf_tok = low.trim_matches(|c: char| matches!(c, ',' | '.' | '!' | '?' | ';' | ':' | '(' | ')' | '"' | '\'' | '`'));
        if let Some(wf) = resolve_comfy_workflow_exact(workflows, clean_wf_tok) {
            out.workflow = Some(wf.stem);
            continue;
        }
        leftover.push(tok);
    }
    out.leftover_text = leftover.join(" ");
    out
}

fn is_known_prompt_card_directive_key(key: &str) -> bool {
    matches!(
        key,
        "workflow"
            | "wf"
            | "aspect_ratio"
            | "aspect"
            | "ratio"
            | "ar"
            | "megapixels"
            | "megapixel"
            | "mp"
            | "count"
            | "batch"
            | "batch_count"
            | "images"
            | "variations"
            | "seed"
            | "steps"
            | "cfg"
            | "guidance"
            | "sampler"
            | "sampler_name"
            | "scheduler"
            | "negative"
            | "negative_prompt"
    )
}

fn parse_directive_kv_line(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (raw_k, raw_v) = trimmed.split_once(':')?;
    let k = raw_k
        .trim()
        .trim_matches(|c: char| matches!(c, '*' | '_' | '`' | '-' | '•'))
        .trim()
        .to_lowercase()
        .replace(['-', ' '], "_");
    if k.is_empty() || !k.bytes().all(|b| b.is_ascii_lowercase() || b == b'_') {
        return None;
    }
    let v = raw_v
        .trim()
        .trim_matches(|c: char| matches!(c, '"' | '\'' | '`'))
        .trim()
        .to_string();
    Some((k, v))
}

fn apply_prompt_card_directive(
    overrides: &mut RenderOverrides,
    key: &str,
    val: &str,
    workflows: &[ComfyWorkflowSummary],
) {
    let clean = val.trim();
    if clean.is_empty() {
        return;
    }
    let low = clean.to_lowercase();
    if matches!(low.as_str(), "default" | "auto" | "none" | "null" | "random") {
        return;
    }
    match key {
        "workflow" | "wf" => {
            if workflows.is_empty() {
                overrides.workflow = Some(clean.to_string());
            } else if let Some(wf) = resolve_comfy_workflow(workflows, clean) {
                overrides.workflow = Some(wf.stem);
            }
        }
        "aspect_ratio" | "aspect" | "ratio" | "ar" => {
            // Accept `16:9`, `16:9 (Widescreen)`, `3/2`, or named words (`portrait`, `square`, ...).
            let short = clean
                .split('(')
                .next()
                .unwrap_or(clean)
                .trim()
                .to_lowercase();
            let valid_ar_word = matches!(
                short.as_str(),
                "square"
                    | "widescreen"
                    | "landscape"
                    | "wide"
                    | "vertical"
                    | "tall"
                    | "portrait"
                    | "standard"
                    | "classic"
                    | "photo"
                    | "ultrawide"
                    | "cinema"
            );
            let is_ratio = short
                .split_once(':')
                .or_else(|| short.split_once('/'))
                .is_some_and(|(a, b)| {
                    a.trim().parse::<u32>().is_ok() && b.trim().parse::<u32>().is_ok()
                });
            if is_ratio || valid_ar_word {
                overrides.aspect_ratio = Some(short.replace('/', ":"));
            }
        }
        "megapixels" | "megapixel" | "mp" => {
            let num_part: String = low
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            if let Ok(v) = num_part.parse::<f64>()
                && v.is_finite()
                && v >= 0.1
            {
                overrides.megapixels = Some(v.clamp(0.1, 32.0));
            }
        }
        "count" | "batch" | "batch_count" | "images" | "variations" => {
            let stripped = low.trim_start_matches('x');
            let digits: String = stripped.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(v) = digits.parse::<u8>()
                && v >= 1
            {
                overrides.batch_count = Some(v.clamp(1, MAX_AUTO_RENDER_IMAGES as u8));
            }
        }
        "seed" => {
            if let Ok(v) = low.parse::<u64>() {
                overrides.seed = Some(v);
            }
        }
        "steps" => {
            let digits: String = low.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(v) = digits.parse::<u32>()
                && v >= 1
            {
                overrides.steps = Some(v.clamp(1, 100));
            }
        }
        "cfg" | "guidance" => {
            let num_part: String = low
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            if let Ok(v) = num_part.parse::<f64>()
                && v.is_finite()
            {
                overrides.cfg = Some(v.clamp(0.5, 25.0));
            }
        }
        "sampler" | "sampler_name" => {
            overrides.sampler_name = Some(clean.to_string());
        }
        "scheduler" => {
            overrides.scheduler = Some(clean.to_string());
        }
        "negative" | "negative_prompt" => {
            overrides.negative_prompt = Some(clean.to_string());
        }
        _ => {}
    }
}

fn parse_prompt_card_block(
    raw_lines: &[&str],
    workflows: &[ComfyWorkflowSummary],
) -> Vec<ParsedPromptCard> {
    let mut start = 0usize;
    while start < raw_lines.len() && raw_lines[start].trim().is_empty() {
        start += 1;
    }
    let lines = &raw_lines[start..];
    if lines.is_empty() {
        return Vec::new();
    }

    let mut overrides = RenderOverrides::default();
    let body_start: usize;

    // Form 1: YAML frontmatter `---\nkey: val\n---\ncaption`
    if lines[0].trim() == "---" {
        if let Some(close_rel) = lines[1..]
            .iter()
            .take(16)
            .position(|l| l.trim() == "---")
        {
            let close_idx = 1 + close_rel;
            let header = &lines[1..close_idx];
            let parsed_pairs: Vec<(String, String)> = header
                .iter()
                .filter(|l| !l.trim().is_empty())
                .filter_map(|l| parse_directive_kv_line(l))
                .collect();
            let non_empty_count = header.iter().filter(|l| !l.trim().is_empty()).count();
            if non_empty_count > 0 && parsed_pairs.len() == non_empty_count {
                for (k, v) in parsed_pairs {
                    apply_prompt_card_directive(&mut overrides, &k, &v, workflows);
                }
                body_start = close_idx + 1;
            } else {
                body_start = 0;
            }
        } else {
            body_start = 0;
        }
    } else if let Some(sep_idx) = lines
        .iter()
        .take(16)
        .position(|l| l.trim() == "---")
    {
        // Form 2: Canonical `key: val\n---\ncaption`
        let header = &lines[..sep_idx];
        let non_empty: Vec<&str> = header
            .iter()
            .copied()
            .filter(|l| !l.trim().is_empty())
            .collect();
        let parsed_pairs: Vec<(String, String)> = non_empty
            .iter()
            .filter_map(|l| parse_directive_kv_line(l))
            .collect();
        let has_known_key = parsed_pairs
            .iter()
            .any(|(k, _)| is_known_prompt_card_directive_key(k));
        if !non_empty.is_empty() && parsed_pairs.len() == non_empty.len() && has_known_key {
            for (k, v) in parsed_pairs {
                apply_prompt_card_directive(&mut overrides, &k, &v, workflows);
            }
            body_start = sep_idx + 1;
        } else {
            body_start = 0;
        }
    } else {
        // Form 3: Leading strict directive lines without `---` separator
        let mut idx = 0usize;
        while idx < lines.len() {
            let trimmed = lines[idx].trim();
            if trimmed.is_empty() {
                if idx > 0 {
                    idx += 1;
                    break;
                }
                idx += 1;
                continue;
            }
            if let Some((k, v)) = parse_directive_kv_line(trimmed)
                && is_known_prompt_card_directive_key(&k)
            {
                apply_prompt_card_directive(&mut overrides, &k, &v, workflows);
                idx += 1;
                continue;
            }
            break;
        }
        body_start = idx;
    }

    let body_raw = lines[body_start..].join("\n");
    let multi_sections = split_multi_section_prompt_body(&body_raw);
    if multi_sections.len() >= 2 {
        return multi_sections
            .into_iter()
            .map(|prompt| ParsedPromptCard {
                prompt,
                overrides: overrides.clone(),
            })
            .collect();
    }
    let prompt = crate::output_normalizer::clean_extracted_prompt_card(&body_raw);
    if prompt.is_empty() {
        return Vec::new();
    }
    vec![ParsedPromptCard { prompt, overrides }]
}

/// Defensively splits a single ` ```prompt ` block that a model mistakenly filled with multiple
/// Markdown heading sections (e.g. `# Five Senses\n\n## Sight\n...\n\n## Hearing\n...`) into
/// individual clean captions so raw `#`/`##` headings never leak into ComfyUI and each scene
/// renders separately. Returns empty unless `>= 2` subheading sections have non-empty bodies.
fn split_multi_section_prompt_body(body_raw: &str) -> Vec<String> {
    let mut sections: Vec<Vec<&str>> = Vec::new();
    let mut saw_subheading = false;
    let mut current: Vec<&str> = Vec::new();

    for line in body_raw.lines() {
        let trimmed = line.trim();
        let is_subheading = trimmed.starts_with("## ")
            || trimmed.starts_with("### ")
            || trimmed.starts_with("#### ");
        let is_h1 = trimmed.starts_with("# ") && !trimmed.starts_with("##");
        if is_subheading {
            if saw_subheading {
                sections.push(std::mem::take(&mut current));
            } else {
                current.clear();
                saw_subheading = true;
            }
            continue;
        }
        if is_h1 && !saw_subheading {
            continue;
        }
        if saw_subheading {
            current.push(line);
        }
    }
    if saw_subheading {
        sections.push(current);
    }

    let cleaned: Vec<String> = sections
        .into_iter()
        .map(|sec| crate::output_normalizer::clean_extracted_prompt_card(&sec.join("\n")))
        .filter(|s| !s.is_empty())
        .collect();
    if cleaned.len() >= 2 {
        cleaned
    } else {
        Vec::new()
    }
}

/// Extracts explicit fenced image-prompt cards (```` ```prompt ````, ```` ```image ````,
/// ```` ```comfy ````, etc.) along with any optional structured ComfyUI render directives
/// (`workflow`, `aspect_ratio`, `megapixels`, `count`, `seed`, `steps`, `cfg`, `sampler`,
/// `scheduler`, `negative`) placed in a header before `---`.
///
/// Header directives are always stripped from `ParsedPromptCard::prompt` so metadata never
/// bleeds into ComfyUI captions. Never guesses from ordinary prose labels or generic code blocks.
pub fn extract_structured_prompt_cards(
    markdown: &str,
    workflows: &[ComfyWorkflowSummary],
) -> Vec<ParsedPromptCard> {
    static FENCE_RE: OnceLock<Regex> = OnceLock::new();
    let fence_re = FENCE_RE.get_or_init(|| {
        Regex::new(
            r"(?i)^(`{3,}|~{3,})[ \t]*(prompt|jinrai[-_]prompt|prompt[-_]card|image[-_]prompt|comfy[-_]prompt|image|comfy|comfyui)[ \t]*$",
        )
        .unwrap()
    });

    let lines: Vec<&str> = markdown.lines().collect();
    let n = lines.len();
    let mut cards = Vec::new();
    let mut i = 0usize;

    let is_fence_close = |line: &str, ch: char, len: usize| -> bool {
        let t = line.trim();
        t.starts_with(ch)
            && t.chars().take_while(|&c| c == ch).count() >= len
            && t.trim_start_matches(ch).trim().is_empty()
    };

    while i < n {
        let trimmed = lines[i].trim();
        if let Some(caps) = fence_re.captures(trimmed) {
            let fence_tok = &caps[1];
            let ch = fence_tok.chars().next().unwrap_or('`');
            let len = fence_tok.len();
            i += 1;
            let mut body = Vec::new();
            while i < n && !is_fence_close(lines[i], ch, len) {
                body.push(lines[i]);
                i += 1;
            }
            if i < n {
                i += 1;
            }
            cards.extend(parse_prompt_card_block(&body, workflows));
            continue;
        }
        i += 1;
    }

    cards
}

/// Extracts clean caption strings from explicit fenced image-prompt cards
/// (stripping any optional structured render directive headers).
pub fn extract_prompt_cards(markdown: &str) -> Vec<String> {
    extract_structured_prompt_cards(markdown, &[])
        .into_iter()
        .map(|c| c.prompt)
        .collect()
}

pub fn extract_latest_prompt_card(turns: &[TurnRecord]) -> Option<String> {
    for turn in turns.iter().rev() {
        if turn.role != "assistant" {
            continue;
        }
        let cards = extract_prompt_cards(&turn.content);
        if let Some(last) = cards.into_iter().last() {
            return Some(last);
        }
    }
    None
}

/// Builds a live, meta-aware `/draw` system prompt containing the user's currently active
/// ComfyUI workflow, available workflow slugs, resolution/aspect defaults, and multi-render
/// directive contract.
pub fn build_draw_system_prompt_with_context(ctx: &ComfyDrawContext) -> String {
    let active_wf = ctx
        .active_workflow
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("default");
    let avail_wfs = if ctx.available_workflows.is_empty() {
        active_wf.to_string()
    } else {
        ctx.available_workflows.join(", ")
    };
    let ar_default = ctx
        .default_aspect_ratio
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("workflow default");
    let mp_default = ctx
        .default_megapixels
        .map(|v| format!("{v:.1}mp"))
        .unwrap_or_else(|| "workflow default".to_string());
    let max_mp = if ctx.max_mp > 0.0 {
        ctx.max_mp
    } else {
        DEFAULT_COMFY_MAX_MP as f32
    };
    let batch_default = ctx.default_batch_count.clamp(1, MAX_AUTO_RENDER_IMAGES as u8);
    let mut extras = String::new();
    if let Some(steps) = ctx.default_steps {
        extras.push_str(&format!(", steps={steps}"));
    }
    if let Some(cfg) = ctx.default_cfg {
        extras.push_str(&format!(", cfg={cfg:.1}"));
    }

    let short_ars: Vec<String> = ctx
        .valid_aspect_ratios
        .iter()
        .take(10)
        .map(|ar| ar.split('(').next().unwrap_or(ar).trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let ar_list = if short_ars.is_empty() {
        "1:1, 3:2, 2:3, 16:9, 9:16, 4:3, 3:4, 21:9".to_string()
    } else {
        short_ars.join(", ")
    };

    format!(
        "You are crafting ready-to-render ComfyUI image prompt card(s) inside Jinrai.\n\
         Live ComfyUI state:\n\
         - Active workflow: {active_wf} | Available workflows: {avail_wfs}\n\
         - Defaults: aspect_ratio={ar_default}, megapixels={mp_default} (max {max_mp:.1}mp), count={batch_default}{extras}\n\
         - Supported aspect ratios: {ar_list}\n\n\
         Rules:\n\
         1. Translate the request into pure visual scene(s) (photograph, painting, or artwork)—NEVER an infographic, diagram, chart, poster, or labeled illustration, and NEVER include embedded text, lettering, captions, facts, or watermarks unless the user explicitly asks for visible text.\n\
         2. Jinrai AUTOMATICALLY queues and renders EVERY fenced ```prompt block you return (up to {MAX_AUTO_RENDER_IMAGES} total images across all blocks):\n\
            - If the user asks for N distinct/separate images or scenes (e.g. \"2 images of the sky\", \"5 different images for the five senses\"), output ALL N as separate ```prompt blocks—one clean scene per block. NEVER combine multiple scenes or Markdown `#`/`##` headings inside a single ```prompt block, and NEVER stop after only the first block!\n\
            - If the user asks for N variations of the same scene (e.g. \"3 variations of a fox\"), output 1 ```prompt block with `count: N`.\n\
         3. Optional render overrides: ONLY when the user specifies a workflow, aspect ratio, megapixels, count, seed, steps, cfg, or negative prompt different from defaults, put `key: value` lines at the top of the ```prompt block followed by `---`, then the single-paragraph natural-language caption. Valid keys: `workflow`, `aspect_ratio`, `megapixels`, `count`, `seed`, `steps`, `cfg`, `negative`. Omit the header when defaults are fine.\n\
         4. Inside each caption body: concise, vivid, single-paragraph natural prose—no bullet lists, no Markdown `#`/`##` headings, no field labels, no negative-prompt boilerplate.\n\
         5. Output ONLY plain natural-language prose inside fenced ```prompt blocks—NEVER output JSON, function calls, or tool-call wrappers (such as `dalle.text2im`, `action`, or `action_input`).\n\
         6. NEVER claim \"I rendered it\", \"Done!\", or \"Image generated\" without outputting fenced ```prompt block(s)—YOU cannot invoke ComfyUI yourself; Jinrai ONLY renders when your reply contains fenced ```prompt block(s).\n\n\
         Single-image example with overrides:\n\
         ```prompt\n\
         workflow: {active_wf}\n\
         aspect_ratio: 16:9\n\
         megapixels: 1.5\n\
         count: 1\n\
         ---\n\
         A weathered red lighthouse perched on basalt sea cliffs at blue hour, warm lantern beam cutting through sea mist, crisp cinematic editorial photography.\n\
         ```\n\n\
         Multi-image example (2 distinct scenes = 2 separate blocks):\n\
         ```prompt\n\
         A misty cedar forest trail at dawn with golden sunbeams filtering through wet ferns, candid 35mm nature photograph.\n\
         ```\n\n\
         ```prompt\n\
         A lantern-lit coastal harbor at twilight with wooden fishing boats moored beside reflections on calm indigo water, 50mm documentary photograph.\n\
         ```"
    )
}

pub fn build_draw_system_prompt() -> &'static str {
    "You are crafting ready-to-render image generation prompt card(s) for the user's ComfyUI server. \
     Translate the user's request into pure visual scene(s) (photograph, painting, or artwork)—NEVER an infographic, diagram, chart, poster, or labeled illustration, and NEVER include embedded text, lettering, captions, facts, or watermarks unless the user explicitly asks for visible text. \
     Write each scene as a concise, vivid, single-paragraph natural-language caption inside its own fenced ```prompt code block—no bullet lists, no Markdown `#`/`##` headings, no field labels, no camera-jargon spam, no JSON/tool-call wrappers (`dalle.text2im`, `action_input`), and no negative-prompt boilerplate unless explicitly asked. \
     When the user asks for N distinct images, output ALL N as separate fenced ```prompt blocks (never combine multiple scenes into one block and never stop after the first block). \
     Jinrai will automatically queue and render all ```prompt blocks right after your reply (up to 8 total images).\n\n\
     Example format:\n\
     ```prompt\n\
     A weathered red lighthouse perched on basalt sea cliffs at blue hour, warm lantern beam cutting through sea mist, crisp cinematic editorial photography.\n\
     ```"
}

/// Strips Markdown headings, emphasis, bullets, and inline code markers into clean plain prose
/// suitable for feeding into an LLM `/draw` instruction without Markdown syntax artifacts.
pub fn strip_markdown_to_plain_text(md: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    for line in md.lines() {
        let mut s = line.trim();
        if s.is_empty() || s.starts_with("```") || s.starts_with("~~~") || s == "---" || s == "***"
        {
            continue;
        }
        s = s.trim_start_matches('#').trim_start();
        s = s.trim_start_matches('>').trim_start();
        for bullet in ["- ", "* ", "• "] {
            if let Some(rest) = s.strip_prefix(bullet) {
                s = rest.trim_start();
                break;
            }
        }
        let cleaned = s
            .replace("**", "")
            .replace("__", "")
            .replace('`', "")
            .trim()
            .to_string();
        if !cleaned.is_empty() {
            parts.push(cleaned);
        }
    }
    parts.join(" ")
}

/// Safely extracts a clean, renderable visual prompt from an LLM `/draw` reply.
///
/// 1. Prefers an explicit fenced ```prompt card (via `extract_prompt_cards`).
/// 2. Unwraps hallucinated JSON tool-call envelopes (`dalle.text2im`, `action_input`, `{"prompt": ...}`).
/// 3. Refuses raw un-unwrappable JSON blobs and Markdown essays / Q&A / bullet lists so raw
///    formatted text or JSON can NEVER leak into ComfyUI and render garbled lettering on photographs.
pub fn sanitize_draw_render_prompt(llm_reply: &str) -> Option<String> {
    if let Some(card) = extract_prompt_cards(llm_reply).into_iter().last() {
        let trimmed = card.trim();
        if !trimmed.is_empty() && !crate::output_normalizer::looks_like_raw_json_blob(trimmed) {
            return Some(trimmed.to_string());
        }
    }

    if let Some((prompt, _)) = crate::output_normalizer::extract_json_image_prompt(llm_reply) {
        return Some(prompt);
    }

    let trimmed = llm_reply.trim();
    if trimmed.is_empty() || crate::output_normalizer::looks_like_raw_json_blob(trimmed) {
        return None;
    }

    // Refuse raw Markdown structure (headings, multi-bullet lists, or Q&A essays)
    let mut bullet_lines = 0usize;
    let mut question_lines = 0usize;
    for line in trimmed.lines() {
        let t = line.trim();
        if t.starts_with("# ")
            || t.starts_with("## ")
            || t.starts_with("### ")
            || t.starts_with("#### ")
        {
            return None;
        }
        if t.starts_with("- ")
            || t.starts_with("* ")
            || t.starts_with("• ")
            || (t.len() >= 3
                && t.as_bytes()[0].is_ascii_digit()
                && (t.as_bytes()[1] == b'.' || t.as_bytes()[1] == b')')
                && t.as_bytes()[2] == b' ')
        {
            bullet_lines += 1;
        }
        if t.contains("?**") || t.ends_with('?') {
            question_lines += 1;
        }
    }
    if bullet_lines >= 2 || question_lines >= 2 {
        return None;
    }

    let plain = strip_markdown_to_plain_text(trimmed);
    if plain.is_empty() || plain.len() > 1200 {
        return None;
    }
    // Reject conversational meta-claims where an LLM hallucinates that it already rendered an
    // image instead of outputting a visual prompt card (e.g. "I rendered it!", "Done! Your image
    // has been generated.", "Sure, rendering that now...").
    static FAKE_RENDER_CLAIM_RE: OnceLock<Regex> = OnceLock::new();
    let fake_re = FAKE_RENDER_CLAIM_RE.get_or_init(|| {
        Regex::new(
            r"(?i)^(?:(?:sure|okay|ok|done|alright|got\s+it|certainly|absolutely)[!.,:\s-]*)?(?:i(?:'ve|\s+have|\s+just)?\s+(?:rendered|generated|created|drawn|sent|queued|submitted)|here(?:'s|\s+is)\s+(?:your|the)\s+(?:rendered\s+|generated\s+)?(?:image|picture|render)|(?:your\s+)?(?:image|render|picture)\s+(?:is\s+(?:being\s+)?(?:rendered|generated|ready)|has\s+been\s+(?:rendered|generated))|rendering\s+(?:it|that|this|your\s+image|now)|i\s+cannot\s+(?:render|generate|create)\s+images?)\b",
        )
        .unwrap()
    });
    if fake_re.is_match(&plain) {
        return None;
    }
    Some(plain)
}

/// When an LLM `/draw-image` or natural `render <prompt>` turn hallucinates a conversational reply
/// ("I rendered it!") without outputting a fenced ```prompt block, extracts the user's own
/// visual description from `user_prompt` (stripping leading `render`/`draw`/`create-image` verb and
/// inline render overrides) so Jinr.ai can still render it cleanly in ComfyUI instead of failing.
pub fn extract_direct_render_fallback_prompt(
    user_prompt: &str,
    workflows: &[ComfyWorkflowSummary],
) -> Option<String> {
    static LEAD_VERB_RE: OnceLock<Regex> = OnceLock::new();
    let lead_re = LEAD_VERB_RE.get_or_init(|| {
        Regex::new(
            r"(?i)^(?:please\s+)?(?:/render-image-prompt\s+|/render-image-edit\s+|/create-image\s+|(?:re-?render|render|draw|paint|sketch|generate\s+(?:an?\s+|me\s+(?:an?\s+)?)?(?:image|picture|photo|illustration)(?:\s+of)?)\s+)(?:this\s+prompt[:\s-]+|prompt[:\s-]+)?",
        )
        .unwrap()
    });
    let stripped = lead_re.replace(user_prompt.trim(), "");
    let cleaned = parse_render_overrides(&stripped, workflows)
        .leftover_text
        .trim()
        .trim_matches(|c: char| matches!(c, '"' | '\'' | ':' | '-'))
        .trim()
        .to_string();
    let word_count = cleaned.split_whitespace().count();
    if cleaned.len() >= 12 && word_count >= 3 {
        Some(cleaned)
    } else {
        None
    }
}

/// Extracts all safe, ready-to-render prompt cards (with parsed ComfyUI directives)
/// from an LLM `/draw` reply. Prefers explicit fenced ```prompt blocks; unwraps hallucinated
/// JSON tool-call envelopes (preserving any `negative_prompt`); falls back to a single safe
/// plain-prose prompt only when the reply passes `sanitize_draw_render_prompt`.
pub fn sanitize_draw_render_cards(
    llm_reply: &str,
    workflows: &[ComfyWorkflowSummary],
) -> Vec<ParsedPromptCard> {
    let structured: Vec<ParsedPromptCard> = extract_structured_prompt_cards(llm_reply, workflows)
        .into_iter()
        .filter(|c| !crate::output_normalizer::looks_like_raw_json_blob(&c.prompt))
        .collect();
    if !structured.is_empty() {
        return structured;
    }
    if let Some((prompt, neg)) = crate::output_normalizer::extract_json_image_prompt(llm_reply) {
        let mut overrides = RenderOverrides::default();
        if neg.is_some() {
            overrides.negative_prompt = neg;
        }
        return vec![ParsedPromptCard { prompt, overrides }];
    }
    sanitize_draw_render_prompt(llm_reply)
        .map(|prompt| {
            vec![ParsedPromptCard {
                prompt,
                overrides: RenderOverrides::default(),
            }]
        })
        .unwrap_or_default()
}

/// Normalizes a `DrawPrompt` assistant reply before saving to SQLite:
/// if the model omitted a ```` ```prompt ```` fence and instead hallucinated a JSON tool-call
/// envelope (`{"action": "dalle.text2im", "action_input": "{ \"prompt\": \"...\" }"}`),
/// rewrites it into a canonical fenced ```` ```prompt ```` block so Results, Active Image Prompt,
/// Copy, Yank, and ComfyUI all stay clean and consistent.
pub fn normalize_draw_prompt_reply(reply: &str) -> String {
    if !extract_prompt_cards(reply).is_empty() {
        return reply.to_string();
    }
    if let Some((prompt, neg)) = crate::output_normalizer::extract_json_image_prompt(reply) {
        return if let Some(n) = neg {
            format!("```prompt\nnegative: {n}\n---\n{prompt}\n```")
        } else {
            format!("```prompt\n{prompt}\n```")
        };
    }
    reply.to_string()
}

/// Canonical persistence & load sanitizer for the session's Active Image Prompt:
/// unwraps any JSON tool-call envelope and refuses raw un-unwrappable JSON blobs.
pub fn sanitize_active_comfy_prompt(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some((prompt, _)) = crate::output_normalizer::extract_json_image_prompt(trimmed) {
        return Some(prompt);
    }
    if crate::output_normalizer::looks_like_raw_json_blob(trimmed) {
        return None;
    }
    Some(trimmed.to_string())
}

/// Returns `true` when `prompt` is a pure re-render command referencing the already-active
/// image prompt (e.g., `"render it"`, `"draw it"`, `"reroll"`, `"render it 2mp 16:9"`,
/// `"reroll 3 variations"`, `"render it with qwen-turbo"`) with ZERO new scene/subject edits.
///
/// Allows Jinrai to dispatch straight to ComfyUI with the Active Image Prompt + parsed overrides
/// without burning LLM tokens or risking prompt drift / hallucinated tool calls.
pub fn is_pure_rerender_active_prompt(
    prompt: &str,
    workflows: &[ComfyWorkflowSummary],
) -> bool {
    static HAS_VERB_RE: OnceLock<Regex> = OnceLock::new();
    static OVERRIDE_STRIP_RE: OnceLock<Regex> = OnceLock::new();

    let trimmed = prompt.trim();
    if trimmed.is_empty() || trimmed.contains('\n') || trimmed.ends_with('?') {
        return false;
    }
    let verb_re = HAS_VERB_RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b(?:render|re-?render|reroll|re-?roll|draw|generate|comfy|comfyui|same\s+seed)\b",
        )
        .unwrap()
    });
    if !verb_re.is_match(trimmed) {
        return false;
    }

    let mut work = trimmed.to_ascii_lowercase();
    // Strip explicit workflow stems/names referenced in the command
    for wf in workflows {
        let stem_low = wf.stem.to_ascii_lowercase();
        if !stem_low.is_empty() {
            work = work.replace(&stem_low, " ");
        }
        let file_low = wf.file_name.to_ascii_lowercase();
        if !file_low.is_empty() && file_low != stem_low {
            work = work.replace(&file_low, " ");
        }
        // Also strip spaced form of hyphenated/underscored workflow stems (e.g. "qwen turbo" for "qwen-turbo")
        let spaced = stem_low.replace(['-', '_'], " ");
        if !spaced.is_empty() && spaced != stem_low {
            work = work.replace(&spaced, " ");
        }
    }

    let ov_re = OVERRIDE_STRIP_RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b(?:\d+(?:\.\d+)?\s*mp|\d+\s*[:x×]\s*\d+|(?:count|batch)\s*[:=]?\s*\d+|\d+\s+(?:variations?|images?|pictures?|renders?|copies|versions?)|same\s+seed|seed\s*[:=]?\s*\d+|steps\s*[:=]?\s*\d+|cfg\s*[:=]?\s*\d+(?:\.\d+)?)\b",
        )
        .unwrap()
    });
    let stripped = ov_re.replace_all(&work, " ");

    const ALLOWED_FILLERS: &[&str] = &[
        "please", "now", "again", "go", "ahead", "and", "just", "simply", "ok", "okay", "yes",
        "yeah", "yep", "sure", "send", "to", "comfy", "comfyui", "render", "rerender",
        "re-render", "reroll", "re-roll", "draw", "generate", "make", "create", "run", "try",
        "it", "this", "that", "one", "with", "using", "use", "in", "at", "for", "as", "a", "an",
        "the", "me", "workflow", "model",
    ];

    for raw_tok in stripped.split(|c: char| !c.is_alphanumeric() && c != '-') {
        let tok = raw_tok.trim_matches('-');
        if tok.is_empty() {
            continue;
        }
        if !ALLOWED_FILLERS.contains(&tok) {
            return false;
        }
    }
    true
}

pub fn build_prompt_draft_system_prompt() -> &'static str {
    "Draft-only mode (ComfyUI rendering is locked OFF for this turn). \
     Craft or refine the user's image generation prompt(s) and present each ready-to-render single-paragraph caption inside its own fenced ```prompt code block (no bullet lists, no Markdown `#`/`##` headings, and no field labels inside any block). \
     When the user asks for N distinct images or prompts, output ALL N as separate fenced ```prompt blocks.\n\n\
     Example format:\n\
     ```prompt\n\
     A sunlit brass astrolabe resting on a worn oak desk beside hand-drawn star charts, warm window light, shallow depth of field.\n\
     ```"
}

/// Builds a Vision-grounded system prompt for rewriting casual visual edits into crisp,
/// spatially anchored ComfyUI prompts (`Edit`, `Inpaint`, `Outpaint`, or `Pose`).
///
/// Used by `/draft-image-edit`, `/render-image-edit`, and Kōbō Inspector's inline `Wand` button.
pub fn build_vision_edit_rewrite_system_prompt(
    mode_hint: &str,
    ref_count: usize,
    auto_render: bool,
) -> String {
    let mode_low = mode_hint.trim().to_ascii_lowercase();
    let multi_ref_note = if ref_count > 1 {
        let tag_list = (1..=ref_count)
            .map(|i| format!("`<image{i}>`"))
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            " You are inspecting {ref_count} reference images ({tag_list}). \
             Reference them explicitly using {tag_list} where helpful."
        )
    } else {
        String::new()
    };
    let mode_rules = match mode_low.as_str() {
        "inpaint" => {
            "Target workflow: **Masked Inpaint** (SDXL Fooocus Inpaint). \
             Inspect the attached source image carefully for lighting direction, color temperature, lens depth of field, and surface texture. \
             Write a concise, vivid, photographic description of ONLY what should appear inside the masked region so it blends seamlessly with the surrounding scene."
        }
        "outpaint" => {
            "Target workflow: **Canvas Outpaint / Expansion** (SDXL Fooocus Inpaint). \
             Inspect the edges, horizon, lighting, architecture, foliage, and color palette of the attached image. \
             Write a cohesive natural-continuation scene description extending those exact textures, shadows, and environmental details outward without inventing conflicting subjects or borders."
        }
        "pose" => {
            "Target workflow: **Subject Pose** (Qwen-Image Pose). \
             Inspect the attached reference subject(s) and write a vivid scene prompt using exact `{SUBJECT}` where the subject belongs, specifying pose, expression, wardrobe/styling, environment, lighting, and camera framing."
        }
        _ => {
            "Target workflow: **Visual Image Edit** (Qwen-Image-Edit). \
             Carefully inspect the attached source image(s) FIRST: note the subject's identity, face, hair, pose, current clothing, environment, lighting, and camera framing. \
             Translate the user's casual request (including open-ended direction like \"add more personality to the scene\") into concrete, tasteful, physically plausible visual edits that fit the actual photo. \
             Explicitly state what to **change or add** with specific materials, colors, placement, and lighting, AND explicitly state what to **keep unchanged** (identity, face, pose, lighting, camera angle, framing)."
        }
    };
    let mode_header = if auto_render {
        "Vision Edit-Prompt Rewriter (auto-dispatching directly to ComfyUI after your reply)."
    } else {
        "Vision Edit-Prompt Rewriter (draft mode — user will review or tweak before running)."
    };
    format!(
        "{mode_header}\n\n\
         {mode_rules}{multi_ref_note}\n\n\
         Output rules:\n\
         - Output ONE single-paragraph, ready-to-run instruction inside a fenced ```prompt code block.\n\
         - No bullet lists, no Markdown headings, no field labels, no meta-commentary outside or inside the block.\n\
         - Keep it tight, specific, and natural (2–4 vivid sentences).\n\n\
         Example format:\n\
         ```prompt\n\
         Change her pants to olive green utility cargo pants with subtle stitching while keeping her face, hair, pose, top, and natural coastal sunlight identical. Add warm lifestyle details to the scene: a weathered canvas tote bag resting on the grass beside her and soft golden late-afternoon breeze catching loose strands of hair, preserving the original camera angle and natural photographic grain.\n\
         ```"
    )
}

/// Extracts clean, ready-to-run prompt text from a Vision LLM rewrite reply (stripping `<think>`,
/// conversational wrappers, and ```` ```prompt ```` fences) for in-place insertion into Kōbō's
/// prompt textarea.
pub fn extract_rewritten_prompt_text(raw: &str, workflows: &[ComfyWorkflowSummary]) -> String {
    let cards = extract_structured_prompt_cards(raw, workflows);
    if let Some(last) = cards.last()
        && !last.prompt.trim().is_empty()
    {
        return last.prompt.trim().to_string();
    }
    let stripped = strip_markdown_to_plain_text(raw);
    stripped.trim().to_string()
}

/// Returns `true` when the session's Active Image Prompt should be injected into LLM context
/// for `prompt` (refinements, tweaks, variations, or parameter follow-ups to the current scene),
/// and `false` when the user is asking for a brand-new standalone subject, starting over, or
/// requesting multiple distinct/separate images—preventing the LLM from getting stuck on an
/// earlier prompt and ignoring new instructions.
pub fn should_inject_active_comfy_prompt(prompt: &str) -> bool {
    static SLASH_PREFIX_RE: OnceLock<Regex> = OnceLock::new();
    static MULTI_DISTINCT_RE: OnceLock<Regex> = OnceLock::new();
    static START_FRESH_RE: OnceLock<Regex> = OnceLock::new();
    static FRESH_SUBJECT_CMD_RE: OnceLock<Regex> = OnceLock::new();
    static STRONG_BACKREF_RE: OnceLock<Regex> = OnceLock::new();
    static REFINEMENT_CUE_RE: OnceLock<Regex> = OnceLock::new();

    let slash_re = SLASH_PREFIX_RE.get_or_init(|| {
        Regex::new(r"(?i)^(?:/render-image-prompt|/draft-image-prompt|/render-image-edit|/draft-image-edit)\b\s*").unwrap()
    });
    let body = slash_re.replace(prompt.trim(), "");
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return true;
    }

    // 1. Multiple distinct/separate images, scenes, prompts, or renders must NEVER be anchored
    //    to a single previous Active Image Prompt (while "reroll 3 variations of this" still passes).
    let multi_re = MULTI_DISTINCT_RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b(?:(?:all\s+of\s+(?:these|those|them)\s+as\s+)?(?:separate|distinct|different)\s+(?:images?|pictures?|photos?|renders?|prompts?|scenes?|portraits?|illustrations?)|(?:\d+|two|three|four|five|six|seven|eight|nine|ten|multiple|several)\s+(?:(?:different|distinct|separate|random|unique|new|fresh|creative|various|assorted)\s+){0,2}(?:images?|pictures?|photos?|renders?|prompts?|scenes?|portraits?|illustrations?))\b",
        )
        .unwrap()
    });
    if multi_re.is_match(trimmed) {
        return false;
    }

    // 2. Explicit fresh-start / discard cues
    let fresh_re = START_FRESH_RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b(?:start\s+over|from\s+scratch|brand[- ]new|completely\s+different|something\s+(?:completely\s+)?(?:different|else|new)|new\s+(?:subject|scene|image|picture|photo|prompt)|(?:forget|ignore|drop|clear)\s+(?:the\s+)?(?:previous|last|old|active|current|that))\b",
        )
        .unwrap()
    });
    if fresh_re.is_match(trimmed) {
        return false;
    }

    // 3. Fresh standalone subject command ("draw an image of a puppy", "create a red motorcycle...")
    //    with no explicit reference to iterating on the active/previous prompt.
    let fresh_cmd_re = FRESH_SUBJECT_CMD_RE.get_or_init(|| {
        Regex::new(
            r"(?i)^(?:please\s+)?(?:draw|render|create|generate|make|paint|sketch)\s+(?:me\s+)?(?:an?\s+(?:image|picture|photo|photograph|portrait|illustration|painting|drawing|scene|artwork)\s+of\s+|an?\s+)",
        )
        .unwrap()
    });
    let backref_re = STRONG_BACKREF_RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b(?:it|this|that|same|previous|current|active|above|again|instead|keep|preserve|variation|variations|reroll|re-?roll|re-?render|refine|tweak|revise|modify|update|another\s+(?:take|version|angle))\b",
        )
        .unwrap()
    });
    if fresh_cmd_re.is_match(trimmed) && !backref_re.is_match(trimmed) {
        return false;
    }

    // 4. Positive refinement / continuation / render-override cues keep iterative editing active.
    if backref_re.is_match(trimmed) {
        return true;
    }
    let refine_re = REFINEMENT_CUE_RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b(?:adjust|improve|enhance|polish|fix|change|replace|swap|remove|delete|add|shorten|expand|simplify|darken|brighten|warm\s+up|cool\s+down|zoom\s+(?:in|out)|crop|upscale|copies|versions|make\s+(?:the|her|him|them)\b|give\s+(?:the|her|him|them)\b|without\s+the\b|more\s+\w+|less\s+\w+|darker|brighter|warmer|cooler|closer|wider|softer|sharper|moodier|wider\s+shot|close-?up|low[- ]angle|overhead|from\s+behind|side\s+view|\d+(?:\.\d+)?\s*mp|\d+\s*[:x×]\s*\d+|seed\s*[:=]?\s*\d+|steps\s*[:=]?\s*\d+|cfg\s*[:=]?\s*\d)\b",
        )
        .unwrap()
    });
    refine_re.is_match(trimmed)
}

/// Detects explicit, leading-imperative image generation requests when Diffusion is ON
/// (e.g. `"Draw me a tree in a lake"`, `"render a cyberpunk alley 2mp 16:9"`, `"upscale it"`).
///
/// Strict by design: only matches explicit leading commands or explicit ComfyUI / `<N>mp` /
/// `same seed` directives—never scans mid-sentence prose and rejects figurative/non-visual
/// idioms like `"draw a comparison"`, `"sketch out an architecture"`, or `"render Markdown"`.
pub fn detect_natural_render_intent(prompt: &str) -> bool {
    static LEADING_CMD_RE: OnceLock<Regex> = OnceLock::new();
    static EXPLICIT_DIRECTIVE_RE: OnceLock<Regex> = OnceLock::new();
    static NON_VISUAL_OBJECT_RE: OnceLock<Regex> = OnceLock::new();

    let trimmed = prompt.trim();
    if trimmed.is_empty() {
        return false;
    }
    let leading_re = LEADING_CMD_RE.get_or_init(|| {
        Regex::new(
            r"(?i)^(?:please\s+)?(?:draw|render|re-?render|reroll|re-?roll|upscale|sketch|paint|(?:generate|create|make)\s+(?:me\s+)?(?:(?:an?|\d+|two|three|four|five|six|seven|eight|nine|ten|multiple|several|a\s+few|some)\s+)?(?:(?:different|distinct|separate|random|unique|new|more|fresh|creative|various|assorted|watercolor|oil|cinematic|photorealistic|retro|vintage|cyberpunk|minimalist|abstract|3d|pixel|anime|fantasy|sci-fi|dark|neon)\s+){0,3}(?:image|images|picture|pictures|photo|photos|art|artwork|artworks|illustration|illustrations|shot|shots|portrait|portraits|poster|posters|landscape|landscapes|wallpaper|wallpapers|scene|scenes|painting|paintings|drawing|drawings|render|renders|variation|variations|logo|logos|avatar|avatars|it\s+bigger|that\s+bigger)|i\s+want(?:ed)?\s+(?:(?:\d+|two|three|four|five|six|seven|eight|nine|ten|multiple|several)\s+)?(?:(?:different|distinct|separate|random|unique)\s+){1,2}(?:images|pictures|photos|renders|illustrations|portraits|shots|posters|landscapes))\b",
        )
        .unwrap()
    });
    let explicit_re = EXPLICIT_DIRECTIVE_RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b(?:send\s+(?:it|this|that)?\s*to\s+comfy(?:ui)?|try\s+(?:it|this|that)\s+in\s+comfy(?:ui)?|same\s+seed|[1-4](?:\.[05])?\s*mp)\b",
        )
        .unwrap()
    });
    let non_visual_re = NON_VISUAL_OBJECT_RE.get_or_init(|| {
        Regex::new(
            r"(?i)^(?:please\s+)?(?:sketch\s+out\b|paint\s+(?:me\s+)?a\s+(?:mental\s+)?picture\s+(?:in\s+words\s+)?of\s+(?:how|what|why|daily|life)\b|(?:draw|sketch|paint|render)\b.{0,50}\b(?:comparison|parallel|conclusion|distinction|architecture|schema|outline|roadmap|database|markdown|html|json|yaml|toml|xml|csv|table|flowchart|mermaid|code|function|component|template)\b)",
        )
        .unwrap()
    });

    if explicit_re.is_match(trimmed) {
        return true;
    }
    if !leading_re.is_match(trimmed) {
        return false;
    }
    if non_visual_re.is_match(trimmed) {
        return false;
    }
    true
}

pub fn format_rendered_images_markdown(images: &[RenderedImage], prompt: &str) -> String {
    if images.is_empty() {
        return String::new();
    }
    let mut out = String::new();

    // Render all image(s) cleanly on the image line, followed by a blank line (`\n\n`)
    // so CommonMark ALWAYS places the metadata line below the image(s) on its own line.
    let img_links: Vec<String> = images
        .iter()
        .map(|img| {
            let file_uri = crate::thumbs::path_to_file_uri(&img.path);
            format!("[![{}]({})]({})", img.filename, file_uri, file_uri)
        })
        .collect();
    out.push_str(&img_links.join(" "));
    out.push_str("\n\n");

    let first = &images[0];
    let uniform_batch = images.len() > 1
        && images.iter().all(|im| {
            im.workflow == first.workflow
                && im.width == first.width
                && im.height == first.height
                && im.aspect_ratio == first.aspect_ratio
        });

    if images.len() == 1 {
        let mut meta = vec![first.workflow.clone()];
        if first.width > 0 && first.height > 0 {
            meta.push(format!("{}×{}", first.width, first.height));
        }
        if let Some(ref ar) = first.aspect_ratio {
            meta.push(ar.clone());
        }
        meta.push(format!("seed {}", first.seed));
        meta.push(format!("{:.1}s", first.elapsed_secs));
        out.push_str(&format!("*{}*\n", meta.join(" • ")));
    } else if uniform_batch {
        let mut meta = vec![first.workflow.clone()];
        if first.width > 0 && first.height > 0 {
            meta.push(format!("{}×{}", first.width, first.height));
        }
        if let Some(ref ar) = first.aspect_ratio {
            meta.push(ar.clone());
        }
        let seeds: Vec<String> = images.iter().map(|im| im.seed.to_string()).collect();
        meta.push(format!("seeds {}", seeds.join(", ")));
        let total_secs: f32 = images.iter().map(|im| im.elapsed_secs).sum();
        meta.push(format!("{total_secs:.1}s"));
        out.push_str(&format!("*{}*\n", meta.join(" • ")));
    } else {
        for (idx, img) in images.iter().enumerate() {
            if idx > 0 {
                out.push('\n');
            }
            let mut meta = vec![img.workflow.clone()];
            if img.width > 0 && img.height > 0 {
                meta.push(format!("{}×{}", img.width, img.height));
            }
            if let Some(ref ar) = img.aspect_ratio {
                meta.push(ar.clone());
            }
            meta.push(format!("seed {}", img.seed));
            meta.push(format!("{:.1}s", img.elapsed_secs));
            out.push_str(&format!("*{}*\n", meta.join(" • ")));
        }
    }

    let trimmed = prompt.trim();
    if !trimmed.is_empty() {
        out.push_str("\n```prompt\n");
        out.push_str(trimmed);
        out.push_str("\n```\n");
    }
    out
}

fn extract_comfy_combo_options(spec: Option<&Value>) -> Vec<String> {
    let Some(arr) = spec.and_then(Value::as_array) else {
        return Vec::new();
    };
    let Some(first) = arr.first() else {
        return Vec::new();
    };
    if let Some(opts) = first.as_array() {
        return opts
            .iter()
            .filter_map(|v| {
                v.as_str()
                    .map(str::to_string)
                    .or_else(|| Some(v.to_string()))
            })
            .collect();
    }
    if first.as_str() == Some("COMBO")
        && let Some(opts) = arr
            .get(1)
            .and_then(Value::as_object)
            .and_then(|m| m.get("options"))
            .and_then(Value::as_array)
    {
        return opts
            .iter()
            .filter_map(|v| {
                v.as_str()
                    .map(str::to_string)
                    .or_else(|| Some(v.to_string()))
            })
            .collect();
    }
    Vec::new()
}

pub fn format_comfy_error_payload(raw_body: &str) -> String {
    let Ok(val) = serde_json::from_str::<Value>(raw_body) else {
        return raw_body.trim().chars().take(180).collect();
    };
    let Some(obj) = val.as_object() else {
        return raw_body.trim().chars().take(180).collect();
    };
    let mut parts = Vec::new();
    if let Some(node_errs) = obj.get("node_errors").and_then(Value::as_object) {
        for (nid, nval) in node_errs {
            let Some(nobj) = nval.as_object() else {
                continue;
            };
            let ct = nobj
                .get("class_type")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| format!("node {nid}"));
            if let Some(errs) = nobj.get("errors").and_then(Value::as_array) {
                for e in errs {
                    let msg = e
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim();
                    let det = e
                        .get("details")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim();
                    if det.is_empty() {
                        parts.push(format!("{ct}: {msg}"));
                    } else {
                        parts.push(format!("{ct}: {msg} ({det})"));
                    }
                }
            }
        }
    }
    if !parts.is_empty() {
        return parts.join("; ").chars().take(240).collect();
    }
    if let Some(err) = obj.get("error").and_then(Value::as_object) {
        let msg = err
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let det = err
            .get("details")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let combined = if det.is_empty() {
            msg.to_string()
        } else {
            format!("{msg}: {det}")
        };
        return combined.chars().take(240).collect();
    }
    raw_body.trim().chars().take(200).collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct ComfyProgress {
    pub workflow: String,
    pub batch_index: u8,
    pub batch_total: u8,
    pub stage: String,
    pub step: Option<u32>,
    pub max_steps: Option<u32>,
    pub elapsed_secs: u64,
}

impl ComfyProgress {
    /// Overall render progress in `0.0..=1.0` when deterministic step/download
    /// progress is known, or `None` while waiting/loading before steps begin.
    pub fn fraction(&self) -> Option<f32> {
        let total = self.batch_total.max(1) as f32;
        let done_batches = self.batch_index.saturating_sub(1) as f32;
        if let (Some(step), Some(max)) = (self.step, self.max_steps)
            && max > 0
        {
            let cur = (step as f32 / max as f32).clamp(0.0, 1.0);
            return Some(((done_batches + cur) / total).clamp(0.0, 1.0));
        }
        if self.stage == "downloading" {
            return Some((self.batch_index.max(1) as f32 / total).clamp(0.0, 1.0));
        }
        if self.batch_index > 1 {
            return Some((done_batches / total).clamp(0.0, 1.0));
        }
        None
    }

    /// Compact single-line status text for Jinr.ai's status bar.
    pub fn format_status(&self) -> String {
        let tag = if self.batch_total > 1 {
            format!("{} {}/{}", self.workflow, self.batch_index, self.batch_total)
        } else {
            self.workflow.clone()
        };
        if let (Some(step), Some(max)) = (self.step, self.max_steps)
            && max > 0
        {
            let pct = ((step as f32 / max as f32) * 100.0).round().clamp(0.0, 100.0) as u32;
            format!(
                "ComfyUI ({tag}): {} — step {step}/{max} ({pct}%) • {}s",
                self.stage, self.elapsed_secs
            )
        } else if self.elapsed_secs > 0 {
            format!("ComfyUI ({tag}): {}… • {}s", self.stage, self.elapsed_secs)
        } else {
            format!("ComfyUI ({tag}): {}…", self.stage)
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum ComfyWsEvent {
    ExecutingNode(String),
    ExecutionDone,
    Progress {
        node: Option<String>,
        value: u32,
        max: u32,
    },
    Error(String),
    Interrupted,
}

fn workflow_node_label(patched_workflow: &Value, node_id: &str) -> String {
    if let Some(node) = patched_workflow.get(node_id).and_then(Value::as_object) {
        if let Some(title) = node
            .get("_meta")
            .and_then(|m| m.get("title"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return title.to_string();
        }
        if let Some(ct) = node
            .get("class_type")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return ct.to_string();
        }
    }
    format!("Node {node_id}")
}

fn parse_comfy_ws_event(raw_json: &str, prompt_id: &str) -> Option<ComfyWsEvent> {
    let val: Value = serde_json::from_str(raw_json).ok()?;
    let ev_type = val.get("type").and_then(Value::as_str)?;
    let data = val.get("data").and_then(Value::as_object)?;

    // Ignore events explicitly tagged for a different prompt_id.
    if let Some(ev_pid) = data.get("prompt_id").and_then(Value::as_str)
        && !ev_pid.is_empty()
        && ev_pid != prompt_id
    {
        return None;
    }

    match ev_type {
        "executing" => match data.get("node") {
            Some(Value::String(id)) if !id.trim().is_empty() => {
                Some(ComfyWsEvent::ExecutingNode(id.trim().to_string()))
            }
            Some(Value::Null) => Some(ComfyWsEvent::ExecutionDone),
            _ => None,
        },
        "progress" => {
            let value = data.get("value").and_then(Value::as_u64)? as u32;
            let max = data.get("max").and_then(Value::as_u64)? as u32;
            if max == 0 {
                return None;
            }
            let node = data
                .get("node")
                .and_then(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            Some(ComfyWsEvent::Progress { node, value, max })
        }
        "progress_state" => {
            let nodes = data.get("nodes").and_then(Value::as_object)?;
            // Prefer a running node with max > 0; otherwise any running node.
            let mut fallback_running: Option<String> = None;
            for (nid, info) in nodes {
                let Some(obj) = info.as_object() else {
                    continue;
                };
                if obj.get("state").and_then(Value::as_str) != Some("running") {
                    continue;
                }
                let max = obj.get("max").and_then(Value::as_u64).unwrap_or(0) as u32;
                let value = obj.get("value").and_then(Value::as_u64).unwrap_or(0) as u32;
                if max > 0 {
                    return Some(ComfyWsEvent::Progress {
                        node: Some(nid.clone()),
                        value,
                        max,
                    });
                }
                if fallback_running.is_none() {
                    fallback_running = Some(nid.clone());
                }
            }
            fallback_running.map(ComfyWsEvent::ExecutingNode)
        }
        "execution_error" => {
            let node_type = data
                .get("node_type")
                .and_then(Value::as_str)
                .unwrap_or("node");
            let msg = data
                .get("exception_message")
                .and_then(Value::as_str)
                .unwrap_or("execution failed")
                .trim();
            let short: String = msg.chars().take(180).collect();
            Some(ComfyWsEvent::Error(format!("{node_type}: {short}")))
        }
        "execution_interrupted" => Some(ComfyWsEvent::Interrupted),
        _ => None,
    }
}

/// Computes the ComfyUI WebSocket URL (`ws://` or `wss://`) from an HTTP(S) base URL.
pub fn comfy_ws_url(base_url: &str, client_id: &str) -> Option<String> {
    let parsed = reqwest::Url::parse(base_url).ok()?;
    let ws_scheme = match parsed.scheme() {
        "http" => "ws",
        "https" => "wss",
        _ => return None,
    };
    let host = parsed.host_str()?;
    let host_fmt = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host.to_string()
    };
    let port_part = match parsed.port() {
        Some(p) => format!(":{p}"),
        None => String::new(),
    };
    let mut base_path = parsed.path().trim_end_matches('/');
    // Comfy Cloud serves REST under `/api` and WebSockets at `/ws`
    if host.eq_ignore_ascii_case("cloud.comfy.org") && base_path.ends_with("/api") {
        base_path = base_path.strip_suffix("/api").unwrap_or("");
    }
    Some(format!(
        "{ws_scheme}://{host_fmt}{port_part}{base_path}/ws?clientId={client_id}"
    ))
}

/// Standards-compliant `ws://` and `wss://` (TLS via rustls) client for ComfyUI's live progress stream.
struct ComfyWsStream {
    inner: WebSocketStream<MaybeTlsStream<TcpStream>>,
}

impl ComfyWsStream {
    async fn connect(
        base_url: &str,
        client_id: &str,
        auth_header: Option<&(String, String)>,
        is_remote: bool,
    ) -> Option<Self> {
        let ws_url = comfy_ws_url(base_url, client_id)?;
        let mut req = ws_url.into_client_request().ok()?;
        if let Some((hdr_k, hdr_v)) = auth_header
            && let (Ok(name), Ok(val)) = (
                HeaderName::from_bytes(hdr_k.as_bytes()),
                HeaderValue::from_str(hdr_v),
            )
        {
            req.headers_mut().insert(name, val);
        }
        let timeout = Duration::from_secs(if is_remote { 25 } else { 2 });
        let (inner, _) = tokio::time::timeout(timeout, tokio_tungstenite::connect_async(req))
            .await
            .ok()?
            .ok()?;
        Some(Self { inner })
    }

    async fn next_text_message(&mut self) -> Option<String> {
        while let Some(frame) = self.inner.next().await {
            match frame {
                Ok(Message::Text(txt)) => return Some(txt.to_string()),
                Ok(Message::Binary(_)) => continue, // Skip binary latent preview frames cleanly
                Ok(Message::Ping(payload)) => {
                    let _ = self.inner.send(Message::Pong(payload)).await;
                }
                Ok(Message::Pong(_)) | Ok(Message::Frame(_)) => continue,
                Ok(Message::Close(_)) | Err(_) => return None,
            }
        }
        None
    }
}

#[derive(Debug, Clone)]
pub struct ComfyClient {
    base_url: String,
    http: reqwest::Client,
    auth_header: Option<(String, String)>,
    is_remote: bool,
    /// Optional per-server render & request timeout in seconds (`None` = Auto, `Some(0)` = Unlimited).
    timeout_override: Option<u64>,
}

impl ComfyClient {
    pub fn new(base_url: impl Into<String>) -> Result<Self> {
        Self::with_auth_and_timeout(base_url, None, true, None)
    }

    /// Constructs a `ComfyClient` enforcing the Phase 16 Global Online gate (blocking external
    /// ComfyUI URLs when `global_online == false`) and attaching optional Bearer/Basic/Header auth.
    pub fn with_auth(
        base_url: impl Into<String>,
        auth_header: Option<(String, String)>,
        global_online: bool,
    ) -> Result<Self> {
        Self::with_auth_and_timeout(base_url, auth_header, global_online, None)
    }

    pub fn with_auth_and_timeout(
        base_url: impl Into<String>,
        auth_header: Option<(String, String)>,
        global_online: bool,
        timeout_secs: Option<u64>,
    ) -> Result<Self> {
        let raw = base_url.into();
        let trimmed = raw.trim().trim_end_matches('/');
        let mut base = if trimmed.is_empty() {
            return Err(anyhow!("ComfyUI URL cannot be empty"));
        } else if !trimmed.contains("://") {
            format!("http://{trimmed}")
        } else {
            trimmed.to_string()
        };
        if !base.starts_with("http://") && !base.starts_with("https://") {
            return Err(anyhow!("ComfyUI URL must start with http:// or https://"));
        }
        // Comfy Cloud (https://cloud.comfy.org) serves all API routes under `/api`
        if base.eq_ignore_ascii_case("https://cloud.comfy.org")
            || base.eq_ignore_ascii_case("http://cloud.comfy.org")
        {
            base = "https://cloud.comfy.org/api".to_string();
        }
        crate::providers::enforce_global_online_gate(&base, global_online, "ComfyUI")?;
        let is_remote = !crate::providers::is_local_or_lan_url(&base);
        let timeout_override = timeout_secs.map(|v| if v == 0 { 0 } else { v.clamp(10, 86_400) });
        let connect_dur = match timeout_override {
            Some(0) => Duration::from_secs(60),
            Some(n) => Duration::from_secs((n / 3).clamp(5, 60).min(n)),
            None => Duration::from_secs(if is_remote { 15 } else { 6 }),
        };
        let mut builder = reqwest::Client::builder().connect_timeout(connect_dur);
        match timeout_override {
            Some(0) => {} // Unlimited
            Some(n) => {
                builder = builder.timeout(Duration::from_secs(n));
            }
            None => {
                builder = builder.timeout(Duration::from_secs(if is_remote { 180 } else { 30 }));
            }
        }
        if let Some((ref k, ref v)) = auth_header {
            let mut hdrs = reqwest::header::HeaderMap::new();
            if let (Ok(name), Ok(val)) = (
                reqwest::header::HeaderName::from_bytes(k.as_bytes()),
                reqwest::header::HeaderValue::from_str(v),
            ) {
                hdrs.insert(name, val);
                builder = builder.default_headers(hdrs);
            }
        }
        let http = builder
            .build()
            .context("failed to build ComfyUI HTTP client")?;
        Ok(Self {
            base_url: base,
            http,
            auth_header,
            is_remote,
            timeout_override,
        })
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub fn is_remote(&self) -> bool {
        self.is_remote
    }

    fn request_timeout(&self, local_secs: u64, remote_secs: u64) -> Duration {
        match self.timeout_override {
            Some(0) => Duration::from_secs(86_400),
            Some(n) => Duration::from_secs(n),
            None => Duration::from_secs(if self.is_remote {
                remote_secs
            } else {
                local_secs
            }),
        }
    }

    fn render_deadline(&self, started: Instant) -> Option<Instant> {
        match self.timeout_override {
            Some(0) => None,
            Some(n) => Some(started + Duration::from_secs(n)),
            None => Some(started + Duration::from_secs(
                crate::providers::ComfyProviderConfig::DEFAULT_RENDER_TIMEOUT_SECS,
            )),
        }
    }

    pub async fn fetch_server_info(&self) -> Result<ComfyServerInfo> {
        let mut stats_json: Option<Value> = None;
        let mut last_err = String::new();
        let mut probe_urls = vec![format!("{}/system_stats", self.base_url)];
        if !self.base_url.ends_with("/api") {
            probe_urls.push(format!("{}/api/system_stats", self.base_url));
        }

        for url in &probe_urls {
            match self
                .http
                .get(url)
                .header("Accept", "application/json")
                .timeout(self.request_timeout(6, 180))
                .send()
                .await
            {
                Ok(resp) => {
                    let st = resp.status();
                    if st.is_success() {
                        if let Ok(val) = resp.json::<Value>().await {
                            stats_json = Some(val);
                            break;
                        } else {
                            last_err = format!("Non-JSON response from {url}");
                        }
                    } else {
                        let body = resp.text().await.unwrap_or_default();
                        let snippet = body
                            .lines()
                            .map(str::trim)
                            .filter(|l| !l.is_empty())
                            .take(2)
                            .collect::<Vec<_>>()
                            .join(" ");
                        let snippet = if snippet.len() > 160 {
                            format!("{}…", &snippet[..160])
                        } else {
                            snippet
                        };
                        last_err = if snippet.is_empty() {
                            format!("HTTP {} at {url}", st)
                        } else {
                            format!("HTTP {} at {url}: {snippet}", st)
                        };
                        // Auth failures (401/403) won't succeed on another endpoint — surface immediately
                        if st.as_u16() == 401 || st.as_u16() == 403 {
                            return Err(anyhow!("{last_err}"));
                        }
                    }
                }
                Err(err) => {
                    last_err = format!("failed to reach {url}: {err}");
                }
            }
        }

        // Many hosted/proxied ComfyUI providers disable `/system_stats` but allow `/queue` (or `/api/queue`).
        if stats_json.is_none() {
            let mut queue_urls = vec![format!("{}/queue", self.base_url)];
            if !self.base_url.ends_with("/api") {
                queue_urls.push(format!("{}/api/queue", self.base_url));
            }
            let mut queue_ok = false;
            for qurl in &queue_urls {
                if let Ok(resp) = self
                    .http
                    .get(qurl)
                    .header("Accept", "application/json")
                    .timeout(self.request_timeout(6, 60))
                    .send()
                    .await
                {
                    let st = resp.status();
                    if st.is_success() {
                        queue_ok = true;
                        break;
                    }
                    if st.as_u16() == 401 || st.as_u16() == 403 {
                        let body = resp.text().await.unwrap_or_default();
                        return Err(anyhow!("HTTP {st} at {qurl}: {}", body.trim()));
                    }
                }
            }
            if !queue_ok {
                return Err(anyhow!("{last_err}"));
            }
        }

        let mut gpu_summary = if self.is_remote {
            "Connected (Remote ComfyUI)".to_string()
        } else {
            "Connected".to_string()
        };
        if let Some(d0) = stats_json
            .as_ref()
            .and_then(|stats| stats.get("devices"))
            .and_then(Value::as_array)
            .and_then(|arr| arr.first())
            .and_then(Value::as_object)
        {
            let raw_name = d0
                .get("name")
                .or_else(|| d0.get("type"))
                .and_then(Value::as_str)
                .unwrap_or("GPU");
            let dname = raw_name.split(':').next().unwrap_or(raw_name).trim();
            let vtot = d0.get("vram_total").and_then(Value::as_u64).unwrap_or(0);
            let vfree = d0.get("vram_free").and_then(Value::as_u64).unwrap_or(0);
            if vtot > 0 {
                let gib = 1024.0 * 1024.0 * 1024.0;
                gpu_summary = format!(
                    "{dname} ({:.1}/{:.1} GiB free)",
                    vfree as f64 / gib,
                    vtot as f64 / gib
                );
            } else {
                gpu_summary = dname.to_string();
            }
        }

        let mut out = ComfyServerInfo {
            gpu_summary,
            ..Default::default()
        };

        // Optional live ResolutionSelector aspect ratios
        if let Ok(resp) = self
            .http
            .get(format!("{}/object_info/ResolutionSelector", self.base_url))
            .timeout(self.request_timeout(5, 20))
            .send()
            .await
            && let Ok(oinfo) = resp.json::<Value>().await
        {
            let spec = oinfo
                .get("ResolutionSelector")
                .and_then(|v| v.get("input"))
                .and_then(|v| v.get("required"))
                .and_then(|v| v.get("aspect_ratio"));
            let opts = extract_comfy_combo_options(spec);
            if !opts.is_empty() {
                out.aspect_ratios = opts;
            }
        }

        // Optional live KSampler samplers & schedulers
        if let Ok(resp) = self
            .http
            .get(format!("{}/object_info/KSampler", self.base_url))
            .timeout(self.request_timeout(5, 20))
            .send()
            .await
            && let Ok(kinfo) = resp.json::<Value>().await
        {
            let req = kinfo
                .get("KSampler")
                .and_then(|v| v.get("input"))
                .and_then(|v| v.get("required"));
            let s_opts = extract_comfy_combo_options(req.and_then(|r| r.get("sampler_name")));
            if !s_opts.is_empty() {
                out.samplers = s_opts;
            }
            let sc_opts = extract_comfy_combo_options(req.and_then(|r| r.get("scheduler")));
            if !sc_opts.is_empty() {
                out.schedulers = sc_opts;
            }
        }

        Ok(out)
    }

    /// Uploads a local image file to ComfyUI's `POST /upload/image` input directory so `LoadImage`
    /// nodes in Edit / Img2Img / Upscale workflows can reference it. Returns the server filename
    /// (including subfolder if ComfyUI returned one).
    ///
    /// Deduplicates identical file contents per ComfyUI server URL (via SHA-256 + short TTL) so
    /// iterative Kōbō masks/edits on the same base image skip redundant uploads.
    pub async fn upload_image(&self, path: &Path) -> Result<String> {
        use sha2::{Digest, Sha256};

        let bytes = std::fs::read(path)
            .with_context(|| format!("failed to read input image {}", path.display()))?;
        let digest: [u8; 32] = Sha256::digest(&bytes).into();
        let ttl = if self.is_remote() {
            Duration::from_secs(120)
        } else {
            Duration::from_secs(600)
        };
        let cache_key = (self.base_url.clone(), digest);
        if let Ok(cache) = comfy_upload_dedup_cache().lock()
            && let Some((cached_name, ts)) = cache.get(&cache_key)
            && ts.elapsed() < ttl
        {
            return Ok(cached_name.clone());
        }

        let orig_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("input.png");
        let safe_name: String = orig_name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let hash8 = format!(
            "{:02x}{:02x}{:02x}{:02x}",
            digest[0], digest[1], digest[2], digest[3]
        );
        let safe_name = if safe_name.is_empty() {
            format!("jinrai_{hash8}_input.png")
        } else {
            format!("jinrai_{hash8}_{safe_name}")
        };
        let mime = match path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("jpg" | "jpeg") => "image/jpeg",
            Some("webp") => "image/webp",
            _ => "image/png",
        };

        // Pure-Rust RFC 7578 multipart/form-data payload (no extra reqwest feature required).
        let boundary = format!("----JinraiComfyUpload{}", Uuid::new_v4().simple());
        let mut body: Vec<u8> = Vec::with_capacity(bytes.len() + 512);
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"type\"\r\n\r\ninput\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"overwrite\"\r\n\r\ntrue\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"image\"; filename=\"{safe_name}\"\r\nContent-Type: {mime}\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(&bytes);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

        let resp = self
            .http
            .post(format!("{}/upload/image", self.base_url))
            .header(
                reqwest::header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(body)
            .timeout(self.request_timeout(30, 120))
            .send()
            .await
            .with_context(|| format!("failed to POST /upload/image to {}", self.base_url))?;

        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(anyhow!(
                "ComfyUI rejected image upload (HTTP {}): {}",
                status.as_u16(),
                format_comfy_error_payload(&text)
            ));
        }
        let val: Value = serde_json::from_str(&text)
            .context("failed to parse ComfyUI /upload/image response JSON")?;
        let name = val
            .get("name")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| anyhow!("ComfyUI /upload/image response missing `name` field"))?;
        let subfolder = val
            .get("subfolder")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        let uploaded = if subfolder.is_empty() {
            name.to_string()
        } else {
            format!("{subfolder}/{name}")
        };
        if let Ok(mut cache) = comfy_upload_dedup_cache().lock() {
            if cache.len() >= 128 {
                cache.clear();
            }
            cache.insert(cache_key, (uploaded.clone(), Instant::now()));
        }
        Ok(uploaded)
    }

    /// Asks ComfyUI to unload cached diffusion models & free VRAM via `POST /free`.
    /// Used by Kōbō Smart Keep-Warm when switching engines, leaving Kōbō, starting an Ollama turn,
    /// or after the idle timer fires.
    pub async fn free_vram(&self) -> Result<()> {
        let resp = self
            .http
            .post(format!("{}/free", self.base_url))
            .json(&serde_json::json!({
                "unload_models": true,
                "free_memory": true
            }))
            .timeout(self.request_timeout(8, 20))
            .send()
            .await
            .with_context(|| format!("failed to POST /free to {}", self.base_url))?;
        if !resp.status().is_success() {
            return Err(anyhow!("ComfyUI /free returned HTTP {}", resp.status().as_u16()));
        }
        Ok(())
    }

    pub async fn interrupt(&self) {
        let _ = self
            .http
            .post(format!("{}/interrupt", self.base_url))
            .json(&serde_json::json!({}))
            .timeout(self.request_timeout(3, 10))
            .send()
            .await;
    }

    pub async fn run_single_workflow<F>(
        &self,
        patched_workflow: &Value,
        workflow_label: &str,
        batch_index: u8,
        batch_total: u8,
        cancel: &AtomicBool,
        mut on_progress: F,
    ) -> Result<(Vec<u8>, String, f32)>
    where
        F: FnMut(ComfyProgress),
    {
        let client_id = format!("jinrai-{}-{}", std::process::id(), Uuid::new_v4().simple());

        if self.is_remote {
            on_progress(ComfyProgress {
                workflow: workflow_label.to_string(),
                batch_index,
                batch_total,
                stage: "waking remote server".to_string(),
                step: None,
                max_steps: None,
                elapsed_secs: 0,
            });
        }

        // Connect to ComfyUI's live WebSocket (ws:// or wss://) BEFORE POST /prompt so we never
        // miss early node/step events and need only 3 HTTP calls total per image.
        let mut ws = ComfyWsStream::connect(
            &self.base_url,
            &client_id,
            self.auth_header.as_ref(),
            self.is_remote,
        )
        .await;

        let payload = serde_json::json!({
            "prompt": patched_workflow,
            "client_id": client_id,
        });

        let resp = self
            .http
            .post(format!("{}/prompt", self.base_url))
            .json(&payload)
            .timeout(self.request_timeout(15, 180))
            .send()
            .await
            .with_context(|| format!("failed to POST /prompt to {}", self.base_url))?;

        let status = resp.status();
        let body_text = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            let reason = format_comfy_error_payload(&body_text);
            return Err(anyhow!(
                "ComfyUI rejected workflow (HTTP {}): {}",
                status.as_u16(),
                reason
            ));
        }

        let res: Value = serde_json::from_str(&body_text)
            .context("failed to parse ComfyUI /prompt response JSON")?;
        if res.get("error").is_some()
            || res
                .get("node_errors")
                .and_then(Value::as_object)
                .map(|m| !m.is_empty())
                .unwrap_or(false)
        {
            return Err(anyhow!(
                "ComfyUI workflow error: {}",
                format_comfy_error_payload(&body_text)
            ));
        }

        let prompt_id = res
            .get("prompt_id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| anyhow!("ComfyUI did not return a prompt_id"))?
            .to_string();

        let started = Instant::now();
        let deadline = self.render_deadline(started);
        let mut last_emit = Instant::now() - Duration::from_secs(2);
        let mut history_entry: Option<Value> = None;

        let mut current_stage = "queued".to_string();
        let mut current_step: Option<u32> = None;
        let mut current_max: Option<u32> = None;
        let mut seen_ws_activity = false;

        let make_progress = |stage: &str, step: Option<u32>, max_steps: Option<u32>| ComfyProgress {
            workflow: workflow_label.to_string(),
            batch_index,
            batch_total,
            stage: stage.to_string(),
            step,
            max_steps,
            elapsed_secs: started.elapsed().as_secs(),
        };

        on_progress(make_progress(&current_stage, None, None));

        // Efficient zero-chatter loop:
        // - Local UI clock ticks every 1s with ZERO network calls.
        // - When WS (ws:// or wss://) is connected: NEVER poll /history during streaming — only
        //   fetch /history once on ExecutionDone (with a 15s safety watchdog if WS goes silent).
        // - When WS is unavailable (strict HTTP-only proxy): poll /history every 2.5s (remote)
        //   or 1.0s (local), with ZERO redundant /queue calls.
        let http_poll_interval = if self.is_remote {
            Duration::from_millis(2500)
        } else {
            Duration::from_millis(1000)
        };
        let ws_watchdog_interval = Duration::from_secs(15);
        let mut last_ws_activity = Instant::now();
        let mut last_history_poll = Instant::now();
        let mut ui_tick = tokio::time::interval(Duration::from_secs(1));
        ui_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

        while deadline.is_none_or(|d| Instant::now() < d) {
            if cancel.load(Ordering::SeqCst) {
                self.interrupt().await;
                return Err(anyhow!("ComfyUI generation cancelled"));
            }

            let mut check_history_now = false;

            if let Some(ws_stream) = ws.as_mut() {
                tokio::select! {
                    maybe_msg = ws_stream.next_text_message() => {
                        match maybe_msg {
                            Some(raw) => {
                                last_ws_activity = Instant::now();
                                if let Some(ev) = parse_comfy_ws_event(&raw, &prompt_id) {
                                    seen_ws_activity = true;
                                    match ev {
                                        ComfyWsEvent::ExecutingNode(nid) => {
                                            current_stage = workflow_node_label(patched_workflow, &nid);
                                            current_step = None;
                                            current_max = None;
                                            last_emit = Instant::now();
                                            on_progress(make_progress(&current_stage, None, None));
                                        }
                                        ComfyWsEvent::Progress { node, value, max } => {
                                            if let Some(nid) = node {
                                                current_stage = workflow_node_label(patched_workflow, &nid);
                                            } else if current_stage == "queued" {
                                                current_stage = "sampling".to_string();
                                            }
                                            current_step = Some(value);
                                            current_max = Some(max);
                                            last_emit = Instant::now();
                                            on_progress(make_progress(&current_stage, current_step, current_max));
                                        }
                                        ComfyWsEvent::ExecutionDone => {
                                            check_history_now = true;
                                        }
                                        ComfyWsEvent::Error(msg) => {
                                            return Err(anyhow!("ComfyUI execution failed: {msg}"));
                                        }
                                        ComfyWsEvent::Interrupted => {
                                            return Err(anyhow!("ComfyUI generation cancelled"));
                                        }
                                    }
                                }
                            }
                            None => {
                                // WS closed; seamlessly fall back to smart HTTP polling
                                ws = None;
                                check_history_now = true;
                            }
                        }
                    }
                    _ = ui_tick.tick() => {
                        if last_emit.elapsed() >= Duration::from_secs(1) {
                            last_emit = Instant::now();
                            on_progress(make_progress(&current_stage, current_step, current_max));
                        }
                        if last_ws_activity.elapsed() >= ws_watchdog_interval
                            && last_history_poll.elapsed() >= ws_watchdog_interval
                        {
                            check_history_now = true;
                        }
                    }
                }
            } else {
                ui_tick.tick().await;
                if !seen_ws_activity && current_stage == "queued" {
                    current_stage = "rendering".to_string();
                }
                if last_emit.elapsed() >= Duration::from_secs(1) {
                    last_emit = Instant::now();
                    on_progress(make_progress(&current_stage, current_step, current_max));
                }
                if last_history_poll.elapsed() >= http_poll_interval {
                    check_history_now = true;
                }
            }

            if !check_history_now {
                continue;
            }
            last_history_poll = Instant::now();

            if cancel.load(Ordering::SeqCst) {
                self.interrupt().await;
                return Err(anyhow!("ComfyUI generation cancelled"));
            }

            if let Ok(h_resp) = self
                .http
                .get(format!("{}/history/{}", self.base_url, prompt_id))
                .header("Accept", "application/json")
                .timeout(self.request_timeout(8, 20))
                .send()
                .await
                && let Ok(h_json) = h_resp.json::<Value>().await
                && let Some(entry) = h_json.get(&prompt_id)
                && entry.is_object()
            {
                let st_obj = entry.get("status").and_then(Value::as_object);
                if st_obj
                    .and_then(|s| s.get("status_str"))
                    .and_then(Value::as_str)
                    == Some("error")
                {
                    let msgs = st_obj
                        .and_then(|s| s.get("messages"))
                        .map(|m| m.to_string())
                        .unwrap_or_default();
                    let short: String = msgs.chars().take(180).collect();
                    return Err(anyhow!("ComfyUI execution failed: {short}"));
                }
                let has_outputs = entry
                    .get("outputs")
                    .and_then(Value::as_object)
                    .map(|m| !m.is_empty())
                    .unwrap_or(false);
                let completed = st_obj
                    .and_then(|s| s.get("completed"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if has_outputs || completed {
                    history_entry = Some(entry.clone());
                    break;
                }
            }
        }

        let entry = history_entry.ok_or_else(|| {
            let secs = self.timeout_override.unwrap_or(
                crate::providers::ComfyProviderConfig::DEFAULT_RENDER_TIMEOUT_SECS,
            );
            anyhow!(
                "Timed out waiting for ComfyUI to finish rendering after {secs}s — adjust Timeout in Providers"
            )
        })?;

        on_progress(make_progress("downloading", None, None));

        let save_ids = inspect_comfy_workflow(patched_workflow).save_image_ids;
        let chosen = pick_output_image(&entry, &save_ids)
            .ok_or_else(|| anyhow!("ComfyUI finished but produced no output images"))?;

        let mut view_url = reqwest::Url::parse(&format!("{}/view", self.base_url))
            .context("invalid ComfyUI /view URL")?;
        view_url
            .query_pairs_mut()
            .append_pair("filename", &chosen.filename)
            .append_pair("subfolder", &chosen.subfolder)
            .append_pair("type", &chosen.img_type);

        let img_bytes = self
            .http
            .get(view_url)
            .timeout(self.request_timeout(30, 90))
            .send()
            .await
            .context("failed to download rendered image from ComfyUI /view")?
            .error_for_status()
            .context("ComfyUI /view returned HTTP error")?
            .bytes()
            .await
            .context("failed to read rendered image bytes")?;

        Ok((
            img_bytes.to_vec(),
            chosen.filename,
            started.elapsed().as_secs_f32(),
        ))
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn run_batch<F>(
        &self,
        workflow_path: &Path,
        workflow_label: &str,
        base_opts: &ComfyPatchOptions,
        batch_count: u8,
        output_root: &Path,
        session_name: &str,
        thumb_px: u32,
        cancel: &AtomicBool,
        mut on_progress: F,
    ) -> Result<Vec<RenderedImage>>
    where
        F: FnMut(ComfyProgress),
    {
        let raw_wf = std::fs::read_to_string(workflow_path)
            .with_context(|| format!("failed to read workflow {}", workflow_path.display()))?;
        let workflow_json: Value = serde_json::from_str(&raw_wf)
            .with_context(|| format!("invalid workflow JSON in {}", workflow_path.display()))?;

        let count = batch_count.clamp(1, 4);
        let safe_session = sanitize_session_folder(session_name);
        let session_dir = output_root.join(&safe_session);
        std::fs::create_dir_all(&session_dir)
            .with_context(|| format!("failed to create output dir {}", session_dir.display()))?;
        let thumbs_dir = default_thumbs_cache_dir()?;
        let clamped_thumb = thumb_px.clamp(MIN_COMFY_THUMB_PX, MAX_COMFY_THUMB_PX);

        let mut results = Vec::new();
        for idx in 0..count {
            if cancel.load(Ordering::SeqCst) {
                break;
            }
            let mut item_opts = base_opts.clone();
            // Keep explicit seed only on first image if user specified one; randomize subsequent items
            if idx > 0 {
                item_opts.seed = None;
            }
            // Sequential CacheCleaner optimization: keep models hot in VRAM for items 1..N-1,
            // flush on final item N unless the caller explicitly deferred cache eviction (`Some(false)`).
            item_opts.clean_cache = Some(base_opts.clean_cache.unwrap_or(true) && (idx + 1 == count));

            let (patched, meta) = patch_workflow_json(&workflow_json, &item_opts)?;
            let batch_index = idx + 1;
            on_progress(ComfyProgress {
                workflow: workflow_label.to_string(),
                batch_index,
                batch_total: count,
                stage: "submitting".to_string(),
                step: None,
                max_steps: None,
                elapsed_secs: 0,
            });

            let (raw_bytes, _remote_name, elapsed_secs) = self
                .run_single_workflow(
                    &patched,
                    workflow_label,
                    batch_index,
                    count,
                    cancel,
                    &mut on_progress,
                )
                .await?;

            let ts = Local::now().format("%Y%m%d_%H%M%S");
            let safe_wf = sanitize_session_folder(workflow_label);
            let local_filename = format!("{safe_wf}_{ts}_{:02}.png", idx + 1);
            let local_path = session_dir.join(&local_filename);
            std::fs::write(&local_path, &raw_bytes)
                .with_context(|| format!("failed to save {}", local_path.display()))?;

            let (width, height) = image::image_dimensions(&local_path).unwrap_or((0, 0));
            let thumb_path = ensure_thumbnail(&local_path, &thumbs_dir, clamped_thumb)
                .unwrap_or_else(|_| local_path.clone());

            results.push(RenderedImage {
                path: local_path,
                thumb_path,
                filename: local_filename,
                width,
                height,
                elapsed_secs,
                seed: meta.seed,
                workflow: workflow_label.to_string(),
                megapixels: meta.megapixels,
                aspect_ratio: meta.aspect_ratio,
            });
        }

        if results.is_empty() && cancel.load(Ordering::SeqCst) {
            return Err(anyhow!("ComfyUI generation cancelled"));
        }
        Ok(results)
    }
}

struct ComfyOutputImageRef {
    filename: String,
    subfolder: String,
    img_type: String,
}

fn pick_output_image(
    history_entry: &Value,
    preferred_save_ids: &[String],
) -> Option<ComfyOutputImageRef> {
    let outputs: &Map<String, Value> = history_entry.get("outputs")?.as_object()?;
    let extract_first = |nout: &Value, want_output: bool| -> Option<ComfyOutputImageRef> {
        let imgs = nout.get("images")?.as_array()?;
        for im in imgs {
            let Some(filename) = im.get("filename").and_then(Value::as_str) else {
                continue;
            };
            let subfolder = im
                .get("subfolder")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let img_type = im
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("output")
                .to_string();
            if !want_output || img_type == "output" {
                return Some(ComfyOutputImageRef {
                    filename: filename.to_string(),
                    subfolder,
                    img_type,
                });
            }
        }
        None
    };

    // 1. Strongly prefer explicit `SaveImage` nodes (`type == "output"`) so Upscale workflows
    //    that also emit a `PreviewImage` Shield Audit or `ImageCompare` never return the preview!
    for sid in preferred_save_ids {
        if let Some(nout) = outputs.get(sid)
            && let Some(item) = extract_first(nout, true)
        {
            return Some(item);
        }
    }
    // 2. Otherwise take any `type == "output"` image across all nodes.
    let mut fallback: Option<ComfyOutputImageRef> = None;
    for nout in outputs.values() {
        if let Some(item) = extract_first(nout, true) {
            return Some(item);
        }
        if fallback.is_none() {
            fallback = extract_first(nout, false);
        }
    }
    fallback
}

/// Parses a natural-language directive targeting a specific rendered session image, e.g.:
/// - `Update the prompt for moss-turbo_20261217_091533_01.png to tree in the clouds.`
/// - `Change prompt for <image.png> to sunlit mountain pass`
/// - `Re-render image.png as neon rainy Kyoto alley`
/// Returns `Some((resolved_image_name, new_prompt))`.
pub fn parse_image_prompt_update(prompt: &str, known_images: &[String]) -> Option<(String, String)> {
    static UPDATE_PROMPT_RE: OnceLock<Regex> = OnceLock::new();
    static RERENDER_RE: OnceLock<Regex> = OnceLock::new();

    let trimmed = prompt.trim();
    if trimmed.is_empty() {
        return None;
    }

    let update_re = UPDATE_PROMPT_RE.get_or_init(|| {
        Regex::new(
            r"(?is)^(?:please\s+)?(?:update|change|edit|replace|set|rewrite|revise)\s+(?:the\s+)?(?:image\s+)?prompt\s+(?:for|of|on)\s+([^\s]+)\s+(?:to|with|as)\s+(.+)$",
        )
        .unwrap()
    });
    let rerender_re = RERENDER_RE.get_or_init(|| {
        Regex::new(
            r"(?is)^(?:please\s+)?(?:re-?render|redraw|regenerate)\s+(?:(?:the\s+)?(?:image|img|pic|picture|render)\s+)?([^\s]+)\s+(?:to|with|as)\s+(.+)$",
        )
        .unwrap()
    });

    let caps = update_re.captures(trimmed).or_else(|| rerender_re.captures(trimmed))?;
    let raw_target = caps.get(1)?.as_str().trim_matches(|c: char| {
        matches!(c, '`' | '"' | '\'' | '<' | '>' | ',' | ';' | ':' | '(' | ')')
    });
    let new_prompt = caps
        .get(2)?
        .as_str()
        .trim()
        .trim_matches(|c: char| matches!(c, '"' | '\''));
    if raw_target.is_empty() || new_prompt.is_empty() {
        return None;
    }

    let target_low = raw_target.to_lowercase();
    if let Some(exact) = known_images
        .iter()
        .find(|img| img.to_lowercase() == target_low)
    {
        return Some((exact.clone(), new_prompt.to_string()));
    }
    if let Some(sub) = known_images
        .iter()
        .find(|img| img.to_lowercase().ends_with(&target_low))
    {
        return Some((sub.clone(), new_prompt.to_string()));
    }
    let has_img_ext = [".png", ".jpg", ".jpeg", ".webp"]
        .iter()
        .any(|ext| target_low.ends_with(ext));
    if has_img_ext {
        return Some((raw_target.to_string(), new_prompt.to_string()));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_moss_workflow() -> Value {
        json!({
            "9": {
                "inputs": { "filename_prefix": "moss-turbo", "images": ["18:8", 0] },
                "class_type": "SaveImage"
            },
            "29": {
                "inputs": { "clean_cache": true, "image_pass": ["18:8", 0] },
                "class_type": "CacheCleaner"
            },
            "30": {
                "inputs": { "aspect_ratio": "1:1 (Square)", "megapixels": 1, "multiple": 32 },
                "class_type": "ResolutionSelector"
            },
            "174": {
                "inputs": { "seed": 42 },
                "class_type": "SeedNode"
            },
            "18:4": {
                "inputs": { "text": "A tree", "clip": ["18:2", 0] },
                "class_type": "CLIPTextEncode",
                "_meta": { "title": "Positive Prompt" }
            },
            "18:5": {
                "inputs": { "text": " ", "clip": ["18:2", 0] },
                "class_type": "CLIPTextEncode",
                "_meta": { "title": "Negative Prompt" }
            },
            "18:6": {
                "inputs": { "width": ["30", 0], "height": ["30", 1], "batch_size": 1 },
                "class_type": "EmptyFlux2LatentImage"
            },
            "18:7": {
                "inputs": {
                    "seed": ["174", 0],
                    "steps": 4,
                    "cfg": 1,
                    "sampler_name": "euler",
                    "scheduler": "simple",
                    "positive": ["18:4", 0],
                    "negative": ["18:5", 0],
                    "latent_image": ["18:6", 0]
                },
                "class_type": "KSampler"
            }
        })
    }

    #[test]
    fn inspects_and_patches_moss_workflow_with_cache_cleaner() {
        let wf = sample_moss_workflow();
        let info = inspect_comfy_workflow(&wf);
        assert_eq!(info.sampler_id.as_deref(), Some("18:7"));
        assert_eq!(info.positive_id.as_deref(), Some("18:4"));
        assert_eq!(info.negative_id.as_deref(), Some("18:5"));
        assert_eq!(info.seed_id.as_deref(), Some("174"));
        assert_eq!(info.resolution_id.as_deref(), Some("30"));
        assert_eq!(info.cache_cleaner_ids, vec!["29".to_string()]);
        assert_eq!(info.defaults.steps, Some(4));

        let opts = ComfyPatchOptions {
            prompt: "Golden hour fox in snow".to_string(),
            seed: Some(987654),
            megapixels: Some(2.0),
            aspect_ratio: Some("16:9".to_string()),
            max_mp: 3.0,
            clean_cache: Some(false),
            ..Default::default()
        };
        let (patched, meta) = patch_workflow_json(&wf, &opts).unwrap();
        assert_eq!(patched["18:4"]["inputs"]["text"], "Golden hour fox in snow");
        assert_eq!(patched["174"]["inputs"]["seed"], 987654);
        assert_eq!(patched["30"]["inputs"]["megapixels"], 2);
        assert_eq!(patched["30"]["inputs"]["aspect_ratio"], "16:9 (Widescreen)");
        assert_eq!(patched["29"]["inputs"]["clean_cache"], false);
        assert_eq!(meta.seed, 987654);
        assert_eq!(meta.aspect_ratio.as_deref(), Some("16:9 (Widescreen)"));
        assert_eq!(meta.clean_cache, Some(false));
    }

    #[test]
    fn snaps_arbitrary_aspect_ratios_to_closest_valid_choice() {
        let valid: Vec<String> = COMFY_DEFAULT_ASPECT_RATIOS
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        assert_eq!(
            resolve_aspect_ratio_choice("portrait", &valid, None),
            "3:4 (Portrait Standard)"
        );
        assert_eq!(
            resolve_aspect_ratio_choice("4:5", &valid, None),
            "3:4 (Portrait Standard)"
        );
        assert_eq!(
            resolve_aspect_ratio_choice("16:10", &valid, None),
            "3:2 (Photo)"
        );
        assert_eq!(
            resolve_aspect_ratio_choice("17:9", &valid, None),
            "16:9 (Widescreen)"
        );
    }

    #[test]
    fn parses_render_overrides_and_workflow_slug() {
        let workflows = vec![
            ComfyWorkflowSummary {
                stem: "moss-turbo".into(),
                file_name: "moss-turbo.json".into(),
                path: PathBuf::from("/tmp/moss-turbo.json"),
                info: WorkflowInfo::default(),
            },
            ComfyWorkflowSummary {
                stem: "moss-quality".into(),
                file_name: "moss-quality.json".into(),
                path: PathBuf::from("/tmp/moss-quality.json"),
                info: WorkflowInfo::default(),
            },
        ];
        let parsed = parse_render_overrides("2mp 16:9 x3 moss-quality seed=777 softer lighting", &workflows);
        assert_eq!(parsed.megapixels, Some(2.0));
        assert_eq!(parsed.aspect_ratio.as_deref(), Some("16:9"));
        assert_eq!(parsed.batch_count, Some(3));
        assert_eq!(parsed.seed, Some(777));
        assert_eq!(parsed.workflow.as_deref(), Some("moss-quality"));
        assert_eq!(parsed.leftover_text, "softer lighting");

        // Common English words like "a", "it", "quality", "moss" MUST NOT hijack the selected workflow!
        let natural = parse_render_overrides(
            "Draw me a cat in a forest with high quality lighting and moss on it",
            &workflows,
        );
        assert_eq!(
            natural.workflow, None,
            "natural prompt words must never override selected workflow: {natural:?}"
        );
        // Explicit workflow= prefix still allows partial match
        let explicit = parse_render_overrides("workflow=turbo", &workflows);
        assert_eq!(explicit.workflow.as_deref(), Some("moss-turbo"));
    }

    #[test]
    fn extracts_latest_prompt_card_from_turns() {
        let turns = vec![
            TurnRecord {
                id: "1".into(),
                session_id: "s".into(),
                seq: 1,
                role: "assistant".into(),
                content: "Here you go:\n```prompt\nFirst fox\n```".into(),
                thinking: String::new(),
                model: "m".into(),
                kind: crate::TurnKind::DrawPrompt,
                images: Vec::new(),
                created_at: String::new(),
            },
            TurnRecord {
                id: "2".into(),
                session_id: "s".into(),
                seq: 2,
                role: "assistant".into(),
                content: "Refined version:\n```image\nNeon rainy Kyoto alley at midnight\n```".into(),
                thinking: String::new(),
                model: "m".into(),
                kind: crate::TurnKind::DrawPrompt,
                images: Vec::new(),
                created_at: String::new(),
            },
        ];
        assert_eq!(
            extract_latest_prompt_card(&turns).as_deref(),
            Some("Neon rainy Kyoto alley at midnight")
        );
    }

    #[test]
    fn detects_natural_render_intent_without_clashing_with_prompt_drafting() {
        assert!(detect_natural_render_intent("Draw me a tree in a lake"));
        assert!(detect_natural_render_intent("render an image of a fox 2mp 16:9"));
        assert!(detect_natural_render_intent("Create a picture of a lighthouse"));
        assert!(detect_natural_render_intent("Generate 3 images of a vintage brass motorcycle"));
        assert!(detect_natural_render_intent("Create 2 different pictures of a Tokyo alley"));
        assert!(detect_natural_render_intent("Make 4 variations of a red fox in snow"));
        assert!(detect_natural_render_intent("Make me multiple photos of a mountain cabin"));
        assert!(detect_natural_render_intent("Generate a few different shots of a lighthouse"));
        assert!(!detect_natural_render_intent("Create 3 files for the chapter outline"));
        assert!(!detect_natural_render_intent("Generate 3 JSON examples for config"));
        assert!(!detect_natural_render_intent("Make 4 table rows for expenses"));
        assert!(!detect_natural_render_intent("Help me refine this image prompt for MOSS"));
        assert!(!detect_natural_render_intent("Explain how diffusion samplers work"));
        assert!(!detect_natural_render_intent("Look up a real photo of a snow leopard"));
        // Figurative / non-visual idioms & mid-sentence prose must NEVER hijack into ComfyUI!
        assert!(!detect_natural_render_intent("Draw a comparison between Rust and Go"));
        assert!(!detect_natural_render_intent("Sketch out the SQLite architecture for sessions"));
        assert!(!detect_natural_render_intent("Paint a picture of daily life in ancient Rome"));
        assert!(!detect_natural_render_intent("Render this Markdown table cleanly"));
        assert!(!detect_natural_render_intent("Can you draw a parallel between Rayleigh scattering and ocean waves?"));
        // Ordinary prose `**Prompt:** > ...` must NOT be misclassified as an image prompt card!
        let writing_prompt_qa = "Here is a creative writing exercise:\n\n**Prompt:**\n> Write about a clockmaker who forgets time.";
        assert!(extract_prompt_cards(writing_prompt_qa).is_empty());
    }

    #[test]
    fn sanitize_draw_render_prompt_blocks_raw_markdown_qa_and_keeps_visual_cards() {
        let qa_markdown = "## Two Common Follow-up Questions\n\n\
            * **Why isn't the sky violet?** Human eyes are less sensitive to violet.\n\
            * **Why are sunsets red?** Sunlight passes through more atmosphere.";
        assert_eq!(sanitize_draw_render_prompt(qa_markdown), None);

        let fenced = "Here is your scene:\n\n```prompt\nVast deep cobalt daytime sky over rolling green hills, wispy cirrus clouds, warm sunlit horizon, crisp editorial landscape photography.\n```";
        let extracted = sanitize_draw_render_prompt(fenced).unwrap();
        assert!(extracted.contains("Vast deep cobalt daytime sky"));

        let clean_plain = "A glowing amber sunset over calm ocean waves with soft golden light.";
        assert_eq!(
            sanitize_draw_render_prompt(clean_plain).as_deref(),
            Some(clean_plain)
        );
    }

    #[test]
    fn parses_natural_image_prompt_update_directives() {
        let known = vec![
            "moss-turbo_20261217_091533_01.png".to_string(),
            "20261216_010107_moss-turbo_1101866055838728.png".to_string(),
        ];
        assert_eq!(
            parse_image_prompt_update(
                "Update the prompt for moss-turbo_20261217_091533_01.png to tree in the clouds.",
                &known
            ),
            Some((
                "moss-turbo_20261217_091533_01.png".to_string(),
                "tree in the clouds.".to_string()
            ))
        );
        assert_eq!(
            parse_image_prompt_update(
                "Replace prompt for <moss-turbo_20261217_091533_01.png>> with golden sunset over Alps",
                &known
            ),
            Some((
                "moss-turbo_20261217_091533_01.png".to_string(),
                "golden sunset over Alps".to_string()
            ))
        );
        assert_eq!(
            parse_image_prompt_update(
                "Re-render moss-turbo_20261217_091533_01.png as neon Kyoto alley",
                &known
            ),
            Some((
                "moss-turbo_20261217_091533_01.png".to_string(),
                "neon Kyoto alley".to_string()
            ))
        );
        // Should NOT falsely trigger on workspace markdown file updates!
        assert_eq!(
            parse_image_prompt_update("Update the title in notes.md to new title.", &known),
            None
        );
    }

    #[test]
    fn format_rendered_images_places_metadata_below_images_in_own_paragraph() {
        let single = vec![RenderedImage {
            path: PathBuf::from("/tmp/moss_01.png"),
            thumb_path: PathBuf::from("/tmp/moss_01_thumb.png"),
            filename: "moss_01.png".to_string(),
            seed: 42,
            width: 1024,
            height: 1024,
            megapixels: Some(1.0),
            aspect_ratio: Some("1:1".to_string()),
            workflow: "moss-turbo".to_string(),
            elapsed_secs: 4.5,
        }];
        let md1 = format_rendered_images_markdown(&single, "misty pines");
        assert!(
            md1.contains("[![moss_01.png](file:///tmp/moss_01.png)](file:///tmp/moss_01.png)\n\n*moss-turbo • 1024×1024 • 1:1 • seed 42 • 4.5s*"),
            "Single image metadata must be separated by blank line: {md1:?}"
        );

        let batch = vec![
            single[0].clone(),
            RenderedImage {
                path: PathBuf::from("/tmp/moss_02.png"),
                thumb_path: PathBuf::from("/tmp/moss_02_thumb.png"),
                filename: "moss_02.png".to_string(),
                seed: 43,
                width: 1024,
                height: 1024,
                megapixels: Some(1.0),
                aspect_ratio: Some("1:1".to_string()),
                workflow: "moss-turbo".to_string(),
                elapsed_secs: 4.0,
            },
        ];
        let md2 = format_rendered_images_markdown(&batch, "misty pines");
        assert!(
            md2.contains("[![moss_01.png](file:///tmp/moss_01.png)](file:///tmp/moss_01.png) [![moss_02.png](file:///tmp/moss_02.png)](file:///tmp/moss_02.png)\n\n*moss-turbo • 1024×1024 • 1:1 • seeds 42, 43 • 8.5s*"),
            "Batch images must sit together with metadata below on its own line: {md2:?}"
        );
    }

    #[test]
    fn parses_comfy_ws_events_and_formats_live_progress() {
        let wf = serde_json::json!({
            "3": { "class_type": "KSampler", "_meta": { "title": "MOSS Sampler" } },
            "8": { "class_type": "VAEDecode" }
        });
        assert_eq!(workflow_node_label(&wf, "3"), "MOSS Sampler");
        assert_eq!(workflow_node_label(&wf, "8"), "VAEDecode");

        // Executing node event
        let ev1 = parse_comfy_ws_event(
            r#"{"type":"executing","data":{"node":"3","prompt_id":"pid-1"}}"#,
            "pid-1",
        );
        assert_eq!(ev1, Some(ComfyWsEvent::ExecutingNode("3".to_string())));

        // Different prompt_id is ignored
        assert_eq!(
            parse_comfy_ws_event(
                r#"{"type":"executing","data":{"node":"3","prompt_id":"other"}}"#,
                "pid-1",
            ),
            None
        );

        // Progress event
        let ev2 = parse_comfy_ws_event(
            r#"{"type":"progress","data":{"value":12,"max":20,"prompt_id":"pid-1","node":"3"}}"#,
            "pid-1",
        );
        assert_eq!(
            ev2,
            Some(ComfyWsEvent::Progress {
                node: Some("3".to_string()),
                value: 12,
                max: 20,
            })
        );

        // Newer progress_state event
        let ev3 = parse_comfy_ws_event(
            r#"{"type":"progress_state","data":{"prompt_id":"pid-1","nodes":{"3":{"state":"running","value":15,"max":20}}}}"#,
            "pid-1",
        );
        assert_eq!(
            ev3,
            Some(ComfyWsEvent::Progress {
                node: Some("3".to_string()),
                value: 15,
                max: 20,
            })
        );

        // Execution done (node: null)
        assert_eq!(
            parse_comfy_ws_event(
                r#"{"type":"executing","data":{"node":null,"prompt_id":"pid-1"}}"#,
                "pid-1",
            ),
            Some(ComfyWsEvent::ExecutionDone)
        );

        // Formatting & batch fraction math
        let p = ComfyProgress {
            workflow: "moss-turbo".to_string(),
            batch_index: 2,
            batch_total: 4,
            stage: "KSampler".to_string(),
            step: Some(10),
            max_steps: Some(20),
            elapsed_secs: 6,
        };
        assert!((p.fraction().unwrap() - 0.375).abs() < 0.001);
        assert_eq!(
            p.format_status(),
            "ComfyUI (moss-turbo 2/4): KSampler — step 10/20 (50%) • 6s"
        );
    }

    #[test]
    fn comfy_ws_url_maps_lan_modal_comfy_cloud_and_subpaths() {
        assert_eq!(
            comfy_ws_url("http://192.168.1.50:8188", "cid1").as_deref(),
            Some("ws://192.168.1.50:8188/ws?clientId=cid1")
        );
        assert_eq!(
            comfy_ws_url(
                "https://example--jinrai-comfy-server.us-east.modal.run",
                "cid2"
            )
            .as_deref(),
            Some("wss://example--jinrai-comfy-server.us-east.modal.run/ws?clientId=cid2")
        );
        assert_eq!(
            comfy_ws_url("https://cloud.comfy.org/api", "cid3").as_deref(),
            Some("wss://cloud.comfy.org/ws?clientId=cid3")
        );
        assert_eq!(
            comfy_ws_url("https://gpu.example.com/comfy/", "cid4").as_deref(),
            Some("wss://gpu.example.com/comfy/ws?clientId=cid4")
        );
    }

    #[tokio::test]
    async fn comfy_ws_stream_decodes_text_and_skips_binary_frames() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            let (sock, _) = listener.accept().await.unwrap();
            let mut ws_srv = tokio_tungstenite::accept_async(sock).await.unwrap();
            // Send binary latent preview frame followed by a JSON progress frame
            ws_srv
                .send(Message::Binary(vec![1u8, 2, 3, 4].into()))
                .await
                .unwrap();
            ws_srv
                .send(Message::Text(
                    r#"{"type":"progress","data":{"value":4,"max":8,"prompt_id":"p1"}}"#.into(),
                ))
                .await
                .unwrap();
        });

        let mut ws = ComfyWsStream::connect(&format!("http://{addr}"), "test-client", None, false)
            .await
            .expect("ws connect");
        let txt = ws.next_text_message().await.expect("text frame");
        assert_eq!(
            parse_comfy_ws_event(&txt, "p1"),
            Some(ComfyWsEvent::Progress {
                node: None,
                value: 4,
                max: 8,
            })
        );
        server.await.unwrap();
    }

    #[test]
    fn comfy_client_uses_cold_start_timeouts_for_remote_urls() {
        let local = ComfyClient::new("http://192.168.1.50:8188").unwrap();
        assert!(!local.is_remote());
        assert_eq!(local.request_timeout(6, 180), Duration::from_secs(6));
        assert_eq!(local.request_timeout(15, 180), Duration::from_secs(15));

        let remote = ComfyClient::new(
            "https://example--jinrai-comfy-server.us-east.modal.run",
        )
        .unwrap();
        assert!(remote.is_remote());
        assert_eq!(remote.request_timeout(6, 180), Duration::from_secs(180));
        assert_eq!(remote.request_timeout(15, 180), Duration::from_secs(180));
    }

    #[test]
    fn structured_prompt_cards_parse_directives_strip_metadata_and_preserve_plain_cards() {
        let wfs = vec![
            ComfyWorkflowSummary {
                stem: "moss-quality".to_string(),
                file_name: "moss-quality.json".to_string(),
                path: PathBuf::from("/tmp/moss-quality.json"),
                info: WorkflowInfo::default(),
            },
            ComfyWorkflowSummary {
                stem: "qwen-turbo".to_string(),
                file_name: "qwen-turbo.json".to_string(),
                path: PathBuf::from("/tmp/qwen-turbo.json"),
                info: WorkflowInfo::default(),
            },
        ];

        // 1. Multi-card reply (canonical `key: val\n---\ncaption` + YAML frontmatter + plain card)
        let reply = r#"Here are two distinct sky scenes:

```prompt
workflow: moss-quality
aspect_ratio: 16:9 (Widescreen)
megapixels: 1.5mp
count: 2
steps: 24
cfg: 4.5
seed: 777
negative: blurry, watermark
---
A dramatic wide-angle photograph of a towering storm front with indigo clouds and a single jagged bolt of white lightning.
```

```prompt
---
workflow: qwen-turbo
ar: 1:1
mp: 2
---
A serene golden-hour sunset with fiery vermillion horizon and glowing wispy clouds.
```

```prompt
A misty alpine meadow at dawn with wildflowers catching soft amber sunlight.
```"#;

        let cards = sanitize_draw_render_cards(reply, &wfs);
        assert_eq!(cards.len(), 3);

        assert_eq!(cards[0].overrides.workflow.as_deref(), Some("moss-quality"));
        assert_eq!(cards[0].overrides.aspect_ratio.as_deref(), Some("16:9"));
        assert_eq!(cards[0].overrides.megapixels, Some(1.5));
        assert_eq!(cards[0].overrides.batch_count, Some(2));
        assert_eq!(cards[0].overrides.steps, Some(24));
        assert_eq!(cards[0].overrides.cfg, Some(4.5));
        assert_eq!(cards[0].overrides.seed, Some(777));
        assert_eq!(
            cards[0].overrides.negative_prompt.as_deref(),
            Some("blurry, watermark")
        );
        assert!(cards[0].prompt.starts_with("A dramatic wide-angle photograph"));
        assert!(!cards[0].prompt.contains("moss-quality"));
        assert!(!cards[0].prompt.contains("megapixels"));

        assert_eq!(cards[1].overrides.workflow.as_deref(), Some("qwen-turbo"));
        assert_eq!(cards[1].overrides.aspect_ratio.as_deref(), Some("1:1"));
        assert_eq!(cards[1].overrides.megapixels, Some(2.0));
        assert!(cards[1].prompt.starts_with("A serene golden-hour sunset"));
        assert!(!cards[1].prompt.contains("qwen-turbo"));

        assert_eq!(cards[2].overrides, RenderOverrides::default());
        assert!(cards[2].prompt.starts_with("A misty alpine meadow"));

        // Plain `extract_prompt_cards` also strips all directive headers cleanly.
        let plain_cards = extract_prompt_cards(reply);
        assert_eq!(plain_cards.len(), 3);
        assert!(!plain_cards[0].contains("workflow:"));
        assert!(!plain_cards[1].contains("qwen-turbo"));

        // 2. Leading directives without `---` separator + unknown workflow fallback (still stripped!)
        let no_sep = "```prompt\nworkflow: nonexistent-model\ncount: 9\nmegapixels: 1.2\n\nA sunlit glass greenhouse filled with ferns.\n```";
        let parsed = extract_structured_prompt_cards(no_sep, &wfs);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].overrides.workflow, None);
        assert_eq!(parsed[0].overrides.batch_count, Some(MAX_AUTO_RENDER_IMAGES as u8));
        assert_eq!(parsed[0].overrides.megapixels, Some(1.2));
        assert_eq!(
            parsed[0].prompt,
            "A sunlit glass greenhouse filled with ferns."
        );

        // 3. Explicit user overrides win over card directives via `merge_over`.
        let user_ov = parse_render_overrides("2mp portrait steps=12 cfg=3.5", &wfs);
        let merged = user_ov.merge_over(&cards[0].overrides);
        assert_eq!(merged.megapixels, Some(2.0));
        assert_eq!(merged.aspect_ratio.as_deref(), Some("portrait"));
        assert_eq!(merged.steps, Some(12));
        assert_eq!(merged.cfg, Some(3.5));
        assert_eq!(merged.workflow.as_deref(), Some("moss-quality"));
        assert_eq!(merged.batch_count, Some(2));

        // 4. Live manifest builder reflects active/available workflows and bounds.
        let manifest = build_draw_system_prompt_with_context(&ComfyDrawContext {
            active_workflow: Some("qwen-turbo".to_string()),
            available_workflows: vec!["moss-quality".to_string(), "qwen-turbo".to_string()],
            default_aspect_ratio: Some("3:2 (Photo)".to_string()),
            default_megapixels: Some(2.0),
            max_mp: 4.0,
            default_batch_count: 1,
            default_steps: Some(8),
            default_cfg: Some(1.0),
            valid_aspect_ratios: vec!["1:1 (Square)".to_string(), "16:9 (Widescreen)".to_string()],
        });
        assert!(manifest.contains("Active workflow: qwen-turbo"));
        assert!(manifest.contains("Available workflows: moss-quality, qwen-turbo"));
        assert!(manifest.contains("max 4.0mp"));
        assert!(manifest.contains(&format!("up to {MAX_AUTO_RENDER_IMAGES} total images")));
    }

    #[test]
    fn inspect_workflow_extracts_default_negative_and_handles_missing_negative() {
        let with_neg: Value = serde_json::json!({
            "3": {
                "class_type": "KSampler",
                "inputs": {
                    "positive": ["6", 0],
                    "negative": ["7", 0],
                    "steps": 20,
                    "cfg": 6.5
                }
            },
            "6": {
                "class_type": "CLIPTextEncode",
                "inputs": { "text": "a sunlit meadow" }
            },
            "7": {
                "class_type": "CLIPTextEncode",
                "inputs": { "text": "blurry, watermark, extra fingers" }
            }
        });
        let info = inspect_comfy_workflow(&with_neg);
        assert_eq!(info.negative_id.as_deref(), Some("7"));
        assert_eq!(
            info.defaults.negative_prompt.as_deref(),
            Some("blurry, watermark, extra fingers")
        );

        let no_neg: Value = serde_json::json!({
            "3": {
                "class_type": "KSampler",
                "inputs": {
                    "positive": ["6", 0],
                    "steps": 8,
                    "cfg": 1.0
                }
            },
            "6": {
                "class_type": "CLIPTextEncode",
                "inputs": { "text": "a portrait" }
            }
        });
        let info_no_neg = inspect_comfy_workflow(&no_neg);
        assert_eq!(info_no_neg.negative_id, None);
        assert_eq!(info_no_neg.defaults.negative_prompt, None);
    }

    #[test]
    fn draw_normalizer_unwraps_dalle_json_blocks_raw_json_and_detects_pure_rerender() {
        let dalle = r#"{
  "action": "dalle.text2im",
  "action_input": "{ \"prompt\": \"A 16-bit pixel art chicken soaring at twilight\", \"negative_prompt\": \"blurry\" }"
}"#;
        let normalized = normalize_draw_prompt_reply(dalle);
        assert!(normalized.starts_with("```prompt\n"), "got: {normalized}");
        assert!(normalized.contains("negative: blurry"));
        assert!(normalized.contains("A 16-bit pixel art chicken soaring at twilight"));

        let cards = sanitize_draw_render_cards(dalle, &[]);
        assert_eq!(cards.len(), 1);
        assert_eq!(
            cards[0].prompt,
            "A 16-bit pixel art chicken soaring at twilight"
        );
        assert_eq!(cards[0].overrides.negative_prompt.as_deref(), Some("blurry"));

        // Raw non-prompt JSON is strictly refused
        assert!(sanitize_draw_render_cards(r#"{"status": "ok", "id": 42}"#, &[]).is_empty());
        assert_eq!(sanitize_active_comfy_prompt(r#"{"status": "ok"}"#), None);
        assert_eq!(
            sanitize_active_comfy_prompt(dalle).as_deref(),
            Some("A 16-bit pixel art chicken soaring at twilight")
        );

        // Pure re-render fast path: true ONLY when no new visual edits exist
        let wf = ComfyWorkflowSummary {
            file_name: "qwen-turbo.json".into(),
            stem: "qwen-turbo".into(),
            path: std::path::PathBuf::from("qwen-turbo.json"),
            info: WorkflowInfo::default(),
        };
        for fast in [
            "render it",
            "draw it",
            "please render it 2mp 16:9",
            "reroll 3 variations",
            "render it with qwen-turbo",
            "re-render same seed",
        ] {
            assert!(
                is_pure_rerender_active_prompt(fast, std::slice::from_ref(&wf)),
                "expected pure re-render for {fast:?}"
            );
        }
        for needs_llm in [
            "render it at night",
            "draw a frog",
            "make the sky darker and render it",
            "render it with dramatic lighting",
            "yes please",
            "should we render it?",
        ] {
            assert!(
                !is_pure_rerender_active_prompt(needs_llm, std::slice::from_ref(&wf)),
                "expected LLM routing for {needs_llm:?}"
            );
        }
    }

    #[test]
    fn embedded_sample_workflows_inspect_cleanly_and_install_non_destructively() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(SAMPLE_COMFY_WORKFLOWS.len(), 12);

        let installed = install_sample_comfy_workflows(dir.path()).unwrap();
        assert_eq!(installed, 12);

        let listed = list_comfy_workflows(dir.path());
        assert_eq!(listed.len(), 12);
        let stems: Vec<&str> = listed.iter().map(|w| w.stem.as_str()).collect();
        assert_eq!(
            stems,
            vec![
                "birefnet-cutout",
                "lama-remove",
                "moss-quality",
                "moss-turbo",
                "qwen-create-quality",
                "qwen-create-turbo",
                "qwen-edit-quality",
                "qwen-edit-turbo",
                "qwen-pose-quality",
                "qwen-pose-turbo",
                "sdxl-fooocus-inpaint",
                "sdxl-fooocus-remove",
            ]
        );

        let pose_quality = listed
            .iter()
            .find(|w| w.stem == "qwen-pose-quality")
            .expect("bundled qwen-pose-quality");
        assert_eq!(pose_quality.info.role, WorkflowRole::Pose);
        assert_eq!(pose_quality.info.positive_id.as_deref(), Some("104"));
        assert_eq!(pose_quality.info.positive_field, "value");
        assert_eq!(pose_quality.info.load_image_id.as_deref(), Some("101"));
        assert_eq!(pose_quality.info.seed_id.as_deref(), Some("102"));
        assert_eq!(pose_quality.info.defaults.steps, Some(28));
        assert_eq!(pose_quality.info.defaults.cfg, Some(2.5));
        assert_eq!(pose_quality.info.resolution_id.as_deref(), Some("301:19"));
        assert_eq!(pose_quality.info.latent_id.as_deref(), Some("301:20"));
        assert_eq!(pose_quality.info.subject_placeholder.as_deref(), Some("{SUBJECT}"));
        assert_eq!(pose_quality.info.save_image_ids, vec!["401".to_string()]);
        assert_eq!(pose_quality.info.cache_cleaner_ids, vec!["301:520".to_string()]);

        // MultiSelectSubjectImages patches ALL uploaded reference filenames as a JSON array string
        let raw_pq: Value =
            serde_json::from_str(&std::fs::read_to_string(&pose_quality.path).unwrap()).unwrap();
        let (patched_pq, _) = patch_workflow_json(
            &raw_pq,
            &ComfyPatchOptions {
                prompt: "walking along an autumn riverbank".into(),
                input_image_names: vec!["front.png".into(), "profile.png".into()],
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            patched_pq["101"]["inputs"]["selected_images"].as_str(),
            Some("[\"front.png\",\"profile.png\"]")
        );
        assert_eq!(
            patched_pq["104"]["inputs"]["value"].as_str(),
            Some("{SUBJECT}, walking along an autumn riverbank")
        );
        assert_eq!(
            patched_pq["401"]["inputs"]["filename_prefix"].as_str(),
            Some("qwen-pose-quality")
        );

        let pose_wf = listed
            .iter()
            .find(|w| w.stem == "qwen-pose-turbo")
            .expect("bundled qwen-pose-turbo");
        assert_eq!(pose_wf.info.role, WorkflowRole::Pose);
        assert_eq!(pose_wf.info.positive_id.as_deref(), Some("104"));
        assert_eq!(pose_wf.info.positive_field, "value");
        assert_eq!(pose_wf.info.load_image_id.as_deref(), Some("101"));
        assert_eq!(pose_wf.info.load_image_ids, vec!["101".to_string()]);
        assert_eq!(pose_wf.info.seed_id.as_deref(), Some("102"));
        assert_eq!(pose_wf.info.resolution_id.as_deref(), Some("301:19"));
        assert_eq!(pose_wf.info.latent_id.as_deref(), Some("301:20"));
        assert_eq!(pose_wf.info.subject_placeholder.as_deref(), Some("{SUBJECT}"));
        assert_eq!(pose_wf.info.save_image_ids, vec!["401".to_string()]);
        assert_eq!(pose_wf.info.cache_cleaner_ids, vec!["301:520".to_string()]);

        // Patching Pose auto-prepends `{SUBJECT}, ` if omitted, converts standalone ALL-CAPS
        // `SUBJECT` to `{SUBJECT}`, and preserves `{SUBJECT}` when present.
        assert_eq!(
            ensure_pose_subject_placeholder("Wide shot of SUBJECT leaning on a bridge", "{SUBJECT}"),
            ("Wide shot of {SUBJECT} leaning on a bridge".to_string(), false)
        );
        assert_eq!(
            ensure_pose_subject_placeholder("SUBJECT in rain, SUBJECT smiling", "{SUBJECT}"),
            ("{SUBJECT} in rain, {SUBJECT} smiling".to_string(), false)
        );
        assert_eq!(
            ensure_pose_subject_placeholder("the subject of the photo on a bridge", "{SUBJECT}"),
            ("{SUBJECT}, the subject of the photo on a bridge".to_string(), true)
        );
        assert!(prompt_has_pose_subject("Wide shot of SUBJECT leaning"));
        assert!(!prompt_has_pose_subject("the subject of the photo"));
        let raw_pose: Value =
            serde_json::from_str(&std::fs::read_to_string(&pose_wf.path).unwrap()).unwrap();
        let (patched_auto, _) = patch_workflow_json(
            &raw_pose,
            &ComfyPatchOptions {
                prompt: "seated at a sunny Paris cafe holding espresso".into(),
                input_image_names: vec!["portrait_ref.png".into()],
                aspect_ratio: Some("16:9".into()),
                megapixels: Some(1.5),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            patched_auto["104"]["inputs"]["value"].as_str(),
            Some("{SUBJECT}, seated at a sunny Paris cafe holding espresso")
        );
        assert_eq!(
            patched_auto["101"]["inputs"]["image"].as_str(),
            Some("portrait_ref.png")
        );
        assert_eq!(patched_auto["301:19"]["inputs"]["megapixels"].as_f64(), Some(1.5));

        let (patched_explicit, _) = patch_workflow_json(
            &raw_pose,
            &ComfyPatchOptions {
                prompt: "Wide shot of {subject} leaning on a bridge at dusk".into(),
                input_image_names: vec!["portrait_ref.png".into()],
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            patched_explicit["104"]["inputs"]["value"].as_str(),
            Some("Wide shot of {SUBJECT} leaning on a bridge at dusk")
        );

        for wf in &listed {
            if matches!(wf.info.role, WorkflowRole::Cutout | WorkflowRole::Upscale) {
                assert!(
                    wf.info.load_image_id.is_some(),
                    "{} must detect LoadImage node",
                    wf.stem
                );
                continue;
            }
            if wf.info.is_promptless_inpaint() {
                assert!(
                    wf.info.load_image_id.is_some(),
                    "{} must detect LoadImage node",
                    wf.stem
                );
                assert!(
                    wf.info.mask_image_id.is_some(),
                    "{} must detect LoadImageMask node",
                    wf.stem
                );
                assert!(
                    !wf.info.cache_cleaner_ids.is_empty(),
                    "{} must detect CacheCleaner node",
                    wf.stem
                );
                continue;
            }
            assert!(
                wf.info.positive_id.is_some(),
                "{} must detect positive prompt node",
                wf.stem
            );
            assert!(
                wf.info.negative_id.is_some(),
                "{} must detect negative prompt node",
                wf.stem
            );
            assert!(
                wf.info.seed_id.is_some(),
                "{} must detect seed node",
                wf.stem
            );
            assert!(
                wf.info.sampler_id.is_some(),
                "{} must detect KSampler node",
                wf.stem
            );
            if wf.info.role == WorkflowRole::Edit {
                assert!(
                    wf.info.load_image_id.is_some(),
                    "{} must detect LoadImage node",
                    wf.stem
                );
                assert!(
                    wf.info.edit_res_id.is_some(),
                    "{} must detect edit resolution node",
                    wf.stem
                );
            } else if wf.info.role == WorkflowRole::Inpaint {
                assert!(
                    wf.info.load_image_id.is_some(),
                    "{} must detect LoadImage node",
                    wf.stem
                );
                assert!(
                    wf.info.mask_image_id.is_some(),
                    "{} must detect LoadImageMask node",
                    wf.stem
                );
            } else {
                assert!(
                    wf.info.resolution_id.is_some(),
                    "{} must detect ResolutionSelector node",
                    wf.stem
                );
                assert!(
                    wf.info.latent_id.is_some(),
                    "{} must detect latent image node",
                    wf.stem
                );
            }
            assert!(
                !wf.info.cache_cleaner_ids.is_empty(),
                "{} must detect CacheCleaner node",
                wf.stem
            );
        }

        // Customize one file and verify re-installing NEVER overwrites user edits
        let custom_path = dir.path().join("moss-quality.json");
        std::fs::write(&custom_path, "{\"custom\": true}").unwrap();
        let second = install_sample_comfy_workflows(dir.path()).unwrap();
        assert_eq!(second, 0);
        assert_eq!(
            std::fs::read_to_string(&custom_path).unwrap(),
            "{\"custom\": true}"
        );

        // Removing one template restores ONLY the missing template
        std::fs::remove_file(dir.path().join("qwen-create-turbo.json")).unwrap();
        let restored = install_sample_comfy_workflows(dir.path()).unwrap();
        assert_eq!(restored, 1);
        assert!(dir.path().join("qwen-create-turbo.json").is_file());
        assert_eq!(
            std::fs::read_to_string(&custom_path).unwrap(),
            "{\"custom\": true}"
        );
    }

    #[test]
    fn phase_1_3a_inspects_and_patches_qwen_edit_seedvr2_and_hybrid_upscale_workflows() {
        // 1. Qwen-Image-Edit (LoadImage + combined TextEncodeQwenImage21 with prompt/negative_prompt/resolution)
        let qwen_edit = serde_json::json!({
            "70": {
                "class_type": "KSampler",
                "inputs": {
                    "seed": ["91", 0],
                    "steps": 25,
                    "cfg": 2,
                    "sampler_name": "euler",
                    "scheduler": "simple",
                    "denoise": 1,
                    "positive": ["122", 0],
                    "negative": ["122", 1],
                    "latent_image": ["122", 2]
                }
            },
            "91": { "class_type": "SeedNode", "inputs": { "seed": 12345 } },
            "94": { "class_type": "SaveImage", "inputs": { "filename_prefix": "qwen-edit" } },
            "116": { "class_type": "CacheCleaner", "inputs": { "clean_cache": true } },
            "121": { "class_type": "LoadImage", "inputs": { "image": "old.jpg" } },
            "122": {
                "class_type": "TextEncodeQwenImage21",
                "inputs": {
                    "prompt": "old edit prompt",
                    "negative_prompt": " ",
                    "resolution": 1024,
                    "images.image_1": ["121", 0]
                }
            }
        });
        let info = inspect_comfy_workflow(&qwen_edit);
        assert_eq!(info.role, WorkflowRole::Edit);
        assert_eq!(info.load_image_id.as_deref(), Some("121"));
        assert_eq!(info.positive_id.as_deref(), Some("122"));
        assert_eq!(info.positive_field, "prompt");
        assert_eq!(info.negative_id.as_deref(), Some("122"));
        assert_eq!(info.negative_field, "negative_prompt");
        assert_eq!(info.edit_res_id.as_deref(), Some("122"));
        assert_eq!(info.defaults.edit_resolution, Some(1024));
        assert_eq!(info.save_image_ids, vec!["94"]);

        let (patched_edit, _) = patch_workflow_json(
            &qwen_edit,
            &ComfyPatchOptions {
                prompt: "Change lighting to golden hour".to_string(),
                negative_prompt: Some("harsh glare".to_string()),
                input_image_name: Some("jinrai_source.png".to_string()),
                edit_resolution: Some(1280),
                steps: Some(12),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(patched_edit["121"]["inputs"]["image"], "jinrai_source.png");
        assert_eq!(
            patched_edit["122"]["inputs"]["prompt"],
            "Change lighting to golden hour"
        );
        assert_eq!(patched_edit["122"]["inputs"]["negative_prompt"], "harsh glare");
        assert_eq!(patched_edit["122"]["inputs"]["resolution"], 1280);
        assert_eq!(patched_edit["70"]["inputs"]["steps"], 12);

        // 2. Hybrid Upscale (LoadImage + upstream ImageScaleBy [77] scale_by=4 + downstream [92] scale_by=1 + PreviewImage [89] + SaveImage [91])
        let hybrid_up = serde_json::json!({
            "1": { "class_type": "LoadImage", "inputs": { "image": "orig.jpg" } },
            "77": { "class_type": "ImageScaleBy", "inputs": { "scale_by": 4, "image": ["1", 0] } },
            "83": { "class_type": "KSampler", "inputs": { "seed": 42, "steps": 1, "cfg": 1, "sampler_name": "euler", "scheduler": "simple", "denoise": 1, "positive": ["84", 0], "negative": ["84", 1], "latent_image": ["80", 0] } },
            "84": { "class_type": "SeedVR2Conditioning", "inputs": {} },
            "89": { "class_type": "PreviewImage", "inputs": {} },
            "91": { "class_type": "SaveImage", "inputs": { "filename_prefix": "Hybrid" } },
            "92": { "class_type": "ImageScaleBy", "inputs": { "scale_by": 1, "image": ["90", 0] } }
        });
        let h_info = inspect_comfy_workflow(&hybrid_up);
        assert_eq!(h_info.role, WorkflowRole::Upscale);
        assert_eq!(h_info.load_image_id.as_deref(), Some("1"));
        assert_eq!(h_info.scale_id.as_deref(), Some("77"));
        assert_eq!(h_info.scale_field, "scale_by");
        assert_eq!(h_info.defaults.scale_factor, Some(4.0));
        assert_eq!(h_info.save_image_ids, vec!["91"]);

        let (patched_up, _) = patch_workflow_json(
            &hybrid_up,
            &ComfyPatchOptions {
                input_image_name: Some("jinrai_in.png".to_string()),
                scale_factor: Some(2.0),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(patched_up["1"]["inputs"]["image"], "jinrai_in.png");
        assert_eq!(patched_up["77"]["inputs"]["scale_by"], 2);
        assert_eq!(patched_up["92"]["inputs"]["scale_by"], 1);

        // SaveImage output [91] MUST beat PreviewImage [89] in history extraction!
        let history = serde_json::json!({
            "outputs": {
                "89": { "images": [{ "filename": "shield_audit.png", "subfolder": "", "type": "temp" }] },
                "91": { "images": [{ "filename": "final_upscaled.png", "subfolder": "", "type": "output" }] }
            }
        });
        let picked = pick_output_image(&history, &h_info.save_image_ids).unwrap();
        assert_eq!(picked.filename, "final_upscaled.png");

        // 3. SeedVR2 Upscale (ResizeImageMaskNode `resize_type.multiplier: 2`)
        let seedvr2_up = serde_json::json!({
            "1": { "class_type": "LoadImage", "inputs": { "image": "banner.png" } },
            "9": { "class_type": "SaveImage", "inputs": { "filename_prefix": "seedvr2" } },
            "66:54": { "class_type": "KSampler", "inputs": { "seed": 99, "steps": 1, "cfg": 1, "sampler_name": "euler", "scheduler": "simple", "denoise": 1, "positive": ["66:61", 0], "negative": ["66:61", 1] } },
            "66:57": { "class_type": "ResizeImageMaskNode", "inputs": { "resize_type": "scale by multiplier", "resize_type.multiplier": 2 } },
            "66:61": { "class_type": "SeedVR2Conditioning", "inputs": {} }
        });
        let s_info = inspect_comfy_workflow(&seedvr2_up);
        assert_eq!(s_info.role, WorkflowRole::Upscale);
        assert_eq!(s_info.scale_id.as_deref(), Some("66:57"));
        assert_eq!(s_info.scale_field, "resize_type.multiplier");
        assert_eq!(s_info.defaults.scale_factor, Some(2.0));
        let (patched_s, _) = patch_workflow_json(
            &seedvr2_up,
            &ComfyPatchOptions {
                input_image_name: Some("jinrai_banner.png".to_string()),
                scale_factor: Some(3.0),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(patched_s["1"]["inputs"]["image"], "jinrai_banner.png");
        assert_eq!(patched_s["66:57"]["inputs"]["resize_type.multiplier"], 3);
    }

    #[test]
    fn rejects_llm_fake_render_claims_and_extracts_user_fallback_prompt() {
        assert_eq!(sanitize_draw_render_prompt("I rendered it!"), None);
        assert_eq!(
            sanitize_draw_render_prompt("Done! I've rendered the image for you."),
            None
        );
        assert_eq!(
            sanitize_draw_render_prompt("Sure, rendering that now..."),
            None
        );
        assert_eq!(
            extract_direct_render_fallback_prompt(
                "render a brass lighthouse on basalt sea cliffs at blue hour 2mp 16:9",
                &[]
            )
            .as_deref(),
            Some("a brass lighthouse on basalt sea cliffs at blue hour")
        );
        assert_eq!(extract_direct_render_fallback_prompt("render it", &[]), None);

        // Leading `render <visual prompt>` must beat implicit Workspace write heuristics
        let intent = crate::dataspace::classify_prompt_intent(
            "render a woman in a red coat set against twilight snow with lanterns",
            crate::dataspace::IntentOverride::Auto,
            true,
            Some("notes.md"),
            &[],
            true,
            false,
            &[],
        );
        assert_eq!(
            intent,
            crate::dataspace::PromptIntent::ComfyRender { target_image: None }
        );
    }

    #[test]
    fn active_prompt_injection_and_multi_section_card_splitting_prevent_stuck_prompts() {
        // 1. Fresh standalone subjects & multi-image requests MUST NOT inject old Active Prompt!
        assert!(!should_inject_active_comfy_prompt("draw an image of a puppy"));
        assert!(!should_inject_active_comfy_prompt("draw a normal looking happy dog"));
        assert!(!should_inject_active_comfy_prompt(
            "Create five random images to express the five senses."
        ));
        assert!(!should_inject_active_comfy_prompt(
            "draw 5 different images representing the 5 senses."
        ));
        assert!(!should_inject_active_comfy_prompt(
            "draw all of these as separate images."
        ));
        assert!(!should_inject_active_comfy_prompt(
            "I wanted 5 different separate images."
        ));
        assert!(!should_inject_active_comfy_prompt(
            "You are trying to describe everything in a single prompt, I want five different prompts of five different renders."
        ));
        assert!(!should_inject_active_comfy_prompt(
            "start over with a red motorcycle on a coastal highway"
        ));
        assert!(!should_inject_active_comfy_prompt(
            "/render-image-prompt a mountain cabin in winter snow"
        ));

        // 2. Genuine refinements, variations & parameter follow-ups MUST keep Active Prompt active!
        assert!(should_inject_active_comfy_prompt("render it"));
        assert!(should_inject_active_comfy_prompt("reroll 3 variations"));
        assert!(should_inject_active_comfy_prompt("make it darker and moodier"));
        assert!(should_inject_active_comfy_prompt(
            "change the lighting to golden hour"
        ));
        assert!(should_inject_active_comfy_prompt(
            "keep the puppy but make its fur normal brown"
        ));
        assert!(should_inject_active_comfy_prompt("try it in 16:9 2mp"));
        assert!(should_inject_active_comfy_prompt(
            "add falling rain and wet reflections"
        ));
        assert!(should_inject_active_comfy_prompt(
            "/draft-image-prompt make the sky warmer"
        ));

        // 3. Natural-language multi-image intent detects spelled-out counts & adjectives
        assert!(detect_natural_render_intent(
            "Create five random images to express the five senses."
        ));
        assert!(detect_natural_render_intent(
            "I wanted 5 different separate images."
        ));
        assert!(!detect_natural_render_intent(
            "Create five JSON config files for testing."
        ));
        assert!(!detect_natural_render_intent(
            "I want to understand how images work."
        ));

        // 4. Defensive multi-section splitting inside a single ```prompt block strips `#`/`##`
        //    Markdown headings and yields all 5 clean separate cards!
        let five_in_one = r#"```prompt
# Five Senses — Higher Level Representation

## Sight
A person sitting on a windowsill looking out at a sweeping mountain landscape bathed in golden afternoon light.

## Hearing
A musician's hands drawing a violin bow across strings in a sunlit timber studio.

## Touch
Bare feet pressing into cool emerald moss beside smooth river stones along a quiet forest stream.

## Taste
A hand reaching toward a ripe sunlit peach on a worn wooden cutting board, juice glistening on the skin.

## Smell
Warm aromatic steam rising in soft curls from a fresh ceramic bowl of herb bread on a rustic oak table.
```"#;
        let cards = extract_structured_prompt_cards(five_in_one, &[]);
        assert_eq!(cards.len(), 5, "all 5 sections must split into separate cards");
        assert!(cards[0].prompt.starts_with("A person sitting on a windowsill"));
        assert!(cards[1].prompt.starts_with("A musician's hands"));
        assert!(cards[4].prompt.starts_with("Warm aromatic steam"));
        for card in &cards {
            assert!(!card.prompt.contains("##"), "no Markdown headings may leak: {}", card.prompt);
            assert!(!card.prompt.contains("# Five Senses"));
        }
        assert!(
            MAX_AUTO_RENDER_IMAGES >= 5,
            "auto-render cap must accommodate 5-image requests like the 5 senses"
        );
    }

    #[test]
    fn kobo_bundled_workflows_detect_inpaint_cutout_inline_cache_cleaner_and_dynamic_multi_edit() {
        assert_eq!(SAMPLE_COMFY_WORKFLOWS.len(), 12);
        let mut by_name = std::collections::HashMap::new();
        for &(name, raw) in SAMPLE_COMFY_WORKFLOWS {
            let v: Value = serde_json::from_str(raw).unwrap();
            let info = inspect_comfy_workflow(&v);
            assert!(
                !info.cache_cleaner_ids.is_empty(),
                "{name} must wire CacheCleaner"
            );
            // Verify CacheCleaner is wired IN-LINE into SaveImage so ComfyUI never prunes it!
            let save_id = info.save_image_ids.first().expect("SaveImage missing");
            let save_src = v[save_id]["inputs"]["images"]
                .as_array()
                .and_then(|a| a.first())
                .and_then(Value::as_str)
                .unwrap_or("");
            assert!(
                info.cache_cleaner_ids.iter().any(|id| id == save_src),
                "{name} SaveImage({save_id}) must read from CacheCleaner({:?}), got {save_src:?}",
                info.cache_cleaner_ids
            );
            by_name.insert(name, (v, info));
        }

        // 0. Renamed Qwen Create workflows (`qwen-create-turbo.json`, `qwen-create-quality.json`)
        for (name, stem) in [
            ("qwen-create-turbo.json", "qwen-create-turbo"),
            ("qwen-create-quality.json", "qwen-create-quality"),
        ] {
            let (v, info) = &by_name[name];
            assert_eq!(info.role, WorkflowRole::Create, "{name} role");
            let save_id = info.save_image_ids.first().unwrap();
            assert_eq!(v[save_id]["inputs"]["filename_prefix"].as_str(), Some(stem));
        }

        // 1. Cutout (`birefnet-cutout.json`)
        let (cut_v, cut_info) = &by_name["birefnet-cutout.json"];
        assert_eq!(cut_info.role, WorkflowRole::Cutout);
        assert_eq!(cut_info.load_image_id.as_deref(), Some("1"));
        assert!(cut_info.positive_id.is_none());
        let (patched_cut, _) = patch_workflow_json(
            cut_v,
            &ComfyPatchOptions {
                input_image_name: Some("uploaded_chair.png".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(patched_cut["1"]["inputs"]["image"], "uploaded_chair.png");

        // 2. LaMa Promptless Object Removal (`lama-remove.json`)
        let (lama_v, lama_info) = &by_name["lama-remove.json"];
        assert_eq!(lama_info.role, WorkflowRole::Inpaint);
        assert!(lama_info.is_promptless_inpaint());
        assert_eq!(lama_info.load_image_id.as_deref(), Some("1"));
        assert_eq!(lama_info.mask_image_id.as_deref(), Some("2"));
        assert!(lama_info.positive_id.is_none());
        assert!(lama_info.sampler_id.is_none());
        assert!(lama_info.summary_line().contains("erase: ok"));
        let (patched_lama, _) = patch_workflow_json(
            lama_v,
            &ComfyPatchOptions {
                prompt: String::new(),
                input_image_name: Some("beach.png".into()),
                mask_image_name: Some("beach_mask.png".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(patched_lama["1"]["inputs"]["image"], "beach.png");
        assert_eq!(patched_lama["2"]["inputs"]["image"], "beach_mask.png");

        // 3. Uncensored SDXL Fooocus Inpaint (`sdxl-fooocus-inpaint.json`)
        let (sdxl_v, sdxl_info) = &by_name["sdxl-fooocus-inpaint.json"];
        assert_eq!(sdxl_info.role, WorkflowRole::Inpaint);
        assert!(!sdxl_info.is_promptless_inpaint());
        assert_eq!(sdxl_info.load_image_id.as_deref(), Some("3"));
        assert_eq!(sdxl_info.mask_image_id.as_deref(), Some("4"));
        assert_eq!(sdxl_info.positive_id.as_deref(), Some("5"));
        assert_eq!(sdxl_info.negative_id.as_deref(), Some("6"));
        assert_eq!(sdxl_info.seed_id.as_deref(), Some("14"));
        assert_eq!(sdxl_info.sampler_id.as_deref(), Some("15"));
        assert_eq!(sdxl_info.defaults.steps, Some(26));
        assert_eq!(sdxl_info.defaults.cfg, Some(5.0));
        assert_eq!(sdxl_info.defaults.denoise, Some(0.76));
        assert!(
            sdxl_info
                .defaults
                .negative_prompt
                .as_deref()
                .is_some_and(|n| n.contains("vignette")),
            "sdxl-fooocus-inpaint default negative prompt must be detected"
        );
        let (patched_sdxl, _) = patch_workflow_json(
            sdxl_v,
            &ComfyPatchOptions {
                prompt: "an antique brass compass on weathered wood".into(),
                input_image_name: Some("desk.png".into()),
                mask_image_name: Some("desk_mask.png".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(patched_sdxl["3"]["inputs"]["image"], "desk.png");
        assert_eq!(patched_sdxl["4"]["inputs"]["image"], "desk_mask.png");
        assert_eq!(
            patched_sdxl["5"]["inputs"]["text"],
            "an antique brass compass on weathered wood"
        );
        // Default negative prompt & 0.76 denoise must stay intact when not overridden!
        assert!(
            patched_sdxl["6"]["inputs"]["text"]
                .as_str()
                .unwrap()
                .contains("darkened corners")
        );
        assert_eq!(patched_sdxl["15"]["inputs"]["denoise"], 0.76);

        // 3b. Generative Object Removal (`sdxl-fooocus-remove.json`)
        let (rem_v, rem_info) = &by_name["sdxl-fooocus-remove.json"];
        assert_eq!(rem_info.role, WorkflowRole::Inpaint);
        assert!(!rem_info.is_promptless_inpaint());
        assert_eq!(rem_info.load_image_id.as_deref(), Some("3"));
        assert_eq!(rem_info.mask_image_id.as_deref(), Some("4"));
        assert_eq!(rem_info.positive_id.as_deref(), Some("5"));
        assert_eq!(rem_info.negative_id.as_deref(), Some("6"));
        assert_eq!(rem_info.seed_id.as_deref(), Some("14"));
        assert_eq!(rem_info.sampler_id.as_deref(), Some("15"));
        assert_eq!(rem_info.defaults.steps, Some(24));
        assert_eq!(rem_info.defaults.cfg, Some(5.5));
        assert_eq!(rem_info.defaults.denoise, Some(1.0));
        assert!(
            rem_info
                .defaults
                .negative_prompt
                .as_deref()
                .is_some_and(|n| n.contains("watermark") && n.contains("mosaic"))
        );
        // 0-prompt Erase Object must preserve Node "5"'s built-in removal prompt & Node "6"'s anti-object negative!
        let (patched_rem_zero, _) = patch_workflow_json(
            rem_v,
            &ComfyPatchOptions {
                prompt: String::new(),
                input_image_name: Some("cockpit.png".into()),
                mask_image_name: Some("cockpit_mask.png".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(patched_rem_zero["3"]["inputs"]["image"], "cockpit.png");
        assert_eq!(patched_rem_zero["4"]["inputs"]["image"], "cockpit_mask.png");
        assert!(
            patched_rem_zero["5"]["inputs"]["text"]
                .as_str()
                .unwrap()
                .contains("empty blank background continuation"),
            "0-prompt Erase must preserve sdxl-fooocus-remove built-in Positive Prompt"
        );
        assert!(
            patched_rem_zero["6"]["inputs"]["text"]
                .as_str()
                .unwrap()
                .contains("pixelation")
        );
        assert_eq!(patched_rem_zero["15"]["inputs"]["denoise"], 1.0);
        // Explicit optional hint overrides Positive Prompt cleanly
        let (patched_rem_hint, _) = patch_workflow_json(
            rem_v,
            &ComfyPatchOptions {
                prompt: "clean walnut wood table surface".into(),
                input_image_name: Some("desk.png".into()),
                mask_image_name: Some("desk_mask.png".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            patched_rem_hint["5"]["inputs"]["text"],
            "clean walnut wood table surface"
        );

        // Role resolvers: Inpaint prefers sdxl-fooocus-inpaint; Erase prefers sdxl-fooocus-remove (with lama-remove explicit opt-in)!
        let dir = tempfile::tempdir().unwrap();
        install_sample_comfy_workflows(dir.path()).unwrap();
        let all = list_comfy_workflows(dir.path());
        assert_eq!(
            resolve_comfy_workflow_for_role(&all, WorkflowRole::Inpaint, None)
                .unwrap()
                .stem,
            "sdxl-fooocus-inpaint"
        );
        assert_eq!(
            resolve_comfy_erase_workflow(&all, None).unwrap().stem,
            "sdxl-fooocus-remove"
        );
        assert_eq!(
            resolve_comfy_erase_workflow(&all, Some("lama-remove"))
                .unwrap()
                .stem,
            "lama-remove"
        );
        // Legacy alias lookup maps `qwen-turbo` -> `qwen-create-turbo` seamlessly
        assert_eq!(
            resolve_comfy_workflow_exact(&all, "qwen-turbo").unwrap().stem,
            "qwen-create-turbo"
        );
        assert_eq!(
            resolve_comfy_workflow_exact(&all, "qwen-quality").unwrap().stem,
            "qwen-create-quality"
        );

        // 4. Slot-exact patching & unused-ref pruning on 4-ref `qwen-edit-turbo.json` (`images.image_1`..`images.image_4`)
        let (edit_v, edit_info) = &by_name["qwen-edit-turbo.json"];
        assert_eq!(edit_info.role, WorkflowRole::Edit);
        assert_eq!(edit_info.qwen_edit_encoder_id.as_deref(), Some("122"));
        // 4a. Single-image edit prunes unused `images.image_2..4` AND orphaned `123`/`124`/`125` nodes!
        let (patched_1, _) = patch_workflow_json(
            edit_v,
            &ComfyPatchOptions {
                prompt: "Shift lighting to golden hour".into(),
                input_image_name: Some("desk.png".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(patched_1["121"]["inputs"]["image"], "desk.png");
        assert!(patched_1["122"]["inputs"].get("images.image_2").is_none());
        assert!(patched_1["122"]["inputs"].get("images.image_3").is_none());
        assert!(patched_1["122"]["inputs"].get("images.image_4").is_none());
        assert!(patched_1.get("123").is_none());
        assert!(patched_1.get("124").is_none());
        assert!(patched_1.get("125").is_none());

        // 4b. 3-image edit patches slots 1..3 and prunes slot 4 + node 125!
        let (patched_3, _) = patch_workflow_json(
            edit_v,
            &ComfyPatchOptions {
                prompt: "Place lamp from <image2> and teapot from <image3> on desk in <image1>".into(),
                input_image_names: vec!["desk.png".into(), "lamp.png".into(), "teapot.png".into()],
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(patched_3["121"]["inputs"]["image"], "desk.png");
        let img2_id = patched_3["122"]["inputs"]["images.image_2"][0].as_str().unwrap();
        let img3_id = patched_3["122"]["inputs"]["images.image_3"][0].as_str().unwrap();
        assert_eq!(patched_3[img2_id]["inputs"]["image"], "lamp.png");
        assert_eq!(patched_3[img3_id]["inputs"]["image"], "teapot.png");
        assert!(patched_3["122"]["inputs"].get("images.image_4").is_none());
        assert!(patched_3.get("125").is_none());

        // 4c. 4-image edit patches ALL FOUR pre-wired slots (`<image1>`..`<image4>`)!
        let (patched_4, _) = patch_workflow_json(
            edit_v,
            &ComfyPatchOptions {
                prompt: "Combine <image1>, <image2>, <image3>, and <image4>".into(),
                input_image_names: vec![
                    "desk.png".into(),
                    "lamp.png".into(),
                    "teapot.png".into(),
                    "compass.png".into(),
                ],
                ..Default::default()
            },
        )
        .unwrap();
        let img4_id = patched_4["122"]["inputs"]["images.image_4"][0].as_str().unwrap();
        assert_eq!(patched_4[img4_id]["inputs"]["image"], "compass.png");
    }

    #[test]
    fn masked_inpaint_tight_mask_bypasses_lama_and_decouples_outpaint() {
        let dir = tempfile::tempdir().unwrap();
        install_sample_comfy_workflows(dir.path()).unwrap();
        let all = list_comfy_workflows(dir.path());

        // 1. Masked Inpaint pool exposes strictly real mask-conditioned Inpaint workflows
        //    (NEVER raw full-frame Qwen Edit workflows, NEVER Erase workflows!)
        let masked_wfs = workflows_for_masked_inpaint(&all);
        let masked_stems: Vec<&str> = masked_wfs.iter().map(|w| w.stem.as_str()).collect();
        assert_eq!(masked_stems, vec!["sdxl-fooocus-inpaint"]);
        assert!(!masked_stems.contains(&"qwen-edit-quality"));
        assert!(!masked_stems.contains(&"qwen-edit-turbo"));
        assert!(!masked_stems.contains(&"sdxl-fooocus-remove"));
        assert!(!masked_stems.contains(&"lama-remove"));

        // 2. Outpaint pool is strictly non-Qwen generative Inpaint (NEVER Qwen Edit, NEVER Erase!)
        let outpaint_wfs = workflows_for_outpaint(&all);
        let outpaint_stems: Vec<&str> = outpaint_wfs.iter().map(|w| w.stem.as_str()).collect();
        assert!(outpaint_stems.contains(&"sdxl-fooocus-inpaint"));
        assert!(!outpaint_stems.iter().any(|s| s.contains("qwen")));
        assert!(!outpaint_stems.contains(&"sdxl-fooocus-remove"));

        // 3. Tight Masked SDXL Inpaint (`inpaint_tight_mask: true`) bypasses 256px LaMa crush,
        //    tightens ExpandMask (`grow<=4, blur<=8`), and defaults `denoise` to `0.88`!
        let sdxl_wf = all
            .iter()
            .find(|w| w.stem == "sdxl-fooocus-inpaint")
            .unwrap();
        let raw_json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&sdxl_wf.path).unwrap()).unwrap();
        let load_img_id = raw_json
            .as_object()
            .unwrap()
            .iter()
            .find(|(_, n)| n.get("class_type").and_then(|c| c.as_str()) == Some("LoadImage"))
            .map(|(id, _)| id.clone())
            .unwrap();

        let (tight_patched, _) = patch_workflow_json(
            &raw_json,
            &ComfyPatchOptions {
                prompt: "red leather strap".into(),
                input_image_name: Some("zoom_crop.png".into()),
                mask_image_name: Some("zoom_mask.png".into()),
                inpaint_tight_mask: true,
                ..Default::default()
            },
        )
        .unwrap();

        let expand_node = tight_patched
            .as_object()
            .unwrap()
            .values()
            .find(|n| n.get("class_type").and_then(|c| c.as_str()) == Some("INPAINT_ExpandMask"))
            .unwrap();
        assert!(expand_node["inputs"]["grow"].as_i64().unwrap() <= 4);
        assert!(expand_node["inputs"]["blur"].as_i64().unwrap() <= 8);

        let vae_enc = tight_patched
            .as_object()
            .unwrap()
            .values()
            .find(|n| {
                n.get("class_type").and_then(|c| c.as_str())
                    == Some("INPAINT_VAEEncodeInpaintConditioning")
            })
            .unwrap();
        assert_eq!(
            vae_enc["inputs"]["pixels"][0].as_str(),
            Some(load_img_id.as_str()),
            "Tight SDXL Inpaint must wire pixels directly from LoadImage, bypassing 256px LaMa"
        );

        let ksampler = tight_patched
            .as_object()
            .unwrap()
            .values()
            .find(|n| n.get("class_type").and_then(|c| c.as_str()) == Some("KSampler"))
            .unwrap();
        assert!(
            (ksampler["inputs"]["denoise"].as_f64().unwrap() - 0.88).abs() < 1e-4,
            "Tight SDXL Inpaint must default denoise to 0.88"
        );

        // 4. Negative invariant: Outpaint (`inpaint_tight_mask: false`) keeps LaMa pre-fill,
        //    wide ExpandMask blur, and calibrated Outpaint denoise completely untouched!
        let (outpaint_patched, _) = patch_workflow_json(
            &raw_json,
            &ComfyPatchOptions {
                prompt: "blue ocean horizon".into(),
                input_image_name: Some("outpaint_canvas.png".into()),
                mask_image_name: Some("outpaint_mask.png".into()),
                inpaint_tight_mask: false,
                ..Default::default()
            },
        )
        .unwrap();
        let out_expand = outpaint_patched
            .as_object()
            .unwrap()
            .values()
            .find(|n| n.get("class_type").and_then(|c| c.as_str()) == Some("INPAINT_ExpandMask"))
            .unwrap();
        assert!(out_expand["inputs"]["blur"].as_i64().unwrap() >= 20);
        let out_vae = outpaint_patched
            .as_object()
            .unwrap()
            .values()
            .find(|n| {
                n.get("class_type").and_then(|c| c.as_str())
                    == Some("INPAINT_VAEEncodeInpaintConditioning")
            })
            .unwrap();
        assert_ne!(
            out_vae["inputs"]["pixels"][0].as_str(),
            Some(load_img_id.as_str()),
            "Outpaint must preserve LaMa pre-fill wiring for seamless sky gradients"
        );

        // 5. Pixel-locked Masked Qwen 2.1 Inpaint (`qwen-edit-turbo` with `inpaint_tight_mask: true`
        //    + `mask_image_name`) injects stock `LoadImageMask` -> `GrowMask(2)` -> `ImageBlur(6, 2.5)` ->
        //    `VAEEncode` -> `SetLatentNoiseMask` while preserving native `shift = 3.5` and `denoise = 1.0`!
        let qwen_wf = all.iter().find(|w| w.stem == "qwen-edit-turbo").unwrap();
        let qwen_json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&qwen_wf.path).unwrap()).unwrap();
        let (qwen_masked, _) = patch_workflow_json(
            &qwen_json,
            &ComfyPatchOptions {
                prompt: "add tribal tattoo to her upper arm".into(),
                input_image_name: Some("zoom_crop_512.png".into()),
                mask_image_name: Some("zoom_mask_512.png".into()),
                edit_resolution: Some(512),
                inpaint_tight_mask: true,
                ..Default::default()
            },
        )
        .unwrap();
        let qmap = qwen_masked.as_object().unwrap();
        assert_eq!(qmap["122"]["inputs"]["resolution"], 512);
        assert!(
            (qmap["69"]["inputs"]["shift"].as_f64().unwrap() - 3.5).abs() < 1e-4,
            "Masked Qwen Edit must keep native AuraFlow shift = 3.5 so edits fire cleanly"
        );
        assert!(
            (qmap["70"]["inputs"]["denoise"].as_f64().unwrap() - 1.0).abs() < 1e-4,
            "Masked Qwen Edit must keep denoise = 1.0 so edits are not starved"
        );
        assert!(qmap.values().any(|n| n["class_type"] == "LoadImageMask"
            && n["inputs"]["image"] == "zoom_mask_512.png"));
        assert!(qmap.values().any(|n| n["class_type"] == "VAEEncode"));
        assert!(qmap.values().any(|n| n["class_type"] == "SetLatentNoiseMask"));
        let ks_lat_src = qmap["70"]["inputs"]["latent_image"][0].as_str().unwrap();
        assert_eq!(qmap[ks_lat_src]["class_type"], "SetLatentNoiseMask");

        // Negative invariant: standard full-frame Image Edit (`inpaint_tight_mask: false`) must NOT
        // inject SetLatentNoiseMask, DifferentialDiffusion, or lower shift/denoise!
        let (qwen_plain, _) = patch_workflow_json(
            &qwen_json,
            &ComfyPatchOptions {
                prompt: "shift lighting to golden hour".into(),
                input_image_name: Some("full.png".into()),
                inpaint_tight_mask: false,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(
            !qwen_plain
                .as_object()
                .unwrap()
                .values()
                .any(|n| n["class_type"] == "SetLatentNoiseMask")
        );
        assert!((qwen_plain["69"]["inputs"]["shift"].as_f64().unwrap() - 3.5).abs() < 1e-4);
        assert!((qwen_plain["70"]["inputs"]["denoise"].as_f64().unwrap() - 1.0).abs() < 1e-4);
    }
}
