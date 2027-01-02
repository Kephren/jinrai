use anyhow::{Context, Result, anyhow};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::embeddings::EmbeddingsConfig;
use crate::ollama::DEFAULT_OLLAMA_URL;
use crate::providers::{ComfyAuthMode, ProvidersConfig};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct JinraiConfig {
    pub ollama: OllamaConfig,
    pub providers: ProvidersConfig,
    pub embeddings: EmbeddingsConfig,
    pub ui: UiConfig,
    pub editor: EditorConfig,
    pub comfyui: ComfyUiConfig,
    pub workspace: WorkspaceConfig,
    /// Optional per-action keyboard shortcut overrides (`action_id = "ctrl-shift-d"`).
    /// Empty = platform defaults (Linux/Windows Alt-tier; macOS Rectangle-safe ⌘ / ⌘⌥ / ⌃⇧).
    #[serde(default)]
    pub keybindings: BTreeMap<String, String>,
}

impl Default for JinraiConfig {
    fn default() -> Self {
        Self {
            ollama: OllamaConfig::default(),
            providers: ProvidersConfig::default(),
            embeddings: EmbeddingsConfig::default(),
            ui: UiConfig::default(),
            editor: EditorConfig::default(),
            comfyui: ComfyUiConfig::default(),
            workspace: WorkspaceConfig::default(),
            keybindings: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct OllamaConfig {
    pub default_url: String,
    pub default_thinking: bool,
    pub default_online: bool,
    pub auto_compact: bool,
    pub auto_compact_threshold_pct: u8,
    /// Hard thinking token ceiling before StreamGuard stops a runaway thought spiral (`0` = off).
    pub max_thinking_tokens: u32,
}

impl Default for OllamaConfig {
    fn default() -> Self {
        Self {
            default_url: DEFAULT_OLLAMA_URL.to_string(),
            default_thinking: true,
            default_online: false,
            auto_compact: false,
            auto_compact_threshold_pct: 85,
            max_thinking_tokens: crate::stream_guard::DEFAULT_MAX_THINKING_TOKENS,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UiConfig {
    /// "dark" or "light"
    pub theme_mode: String,
    /// Automatically tint UI with ~/.config/omarchy/current/theme/colors.toml when present
    pub follow_omarchy_theme: bool,
    /// UI font size in px (applies uniformly to all UI controls, bars, menus, status, search)
    pub font_size: f32,
    /// Prompt / Editor / Code font size in px (0.0 migrates from `font_size`)
    #[serde(default)]
    pub prompt_font_size: f32,
    /// Document / Results prose font size in px (0.0 migrates from `font_size * doc_font_scale`)
    #[serde(default)]
    pub doc_font_size: f32,
    /// Optional UI font family override (empty = system default)
    pub ui_font: String,
    /// Optional Prompt/Code/Vim monospace font family override (empty = system mono)
    pub mono_font: String,
    /// Optional Document Column prose font family override (empty = match UI font)
    pub doc_font: String,
    /// Legacy relative scale multiplier kept only for seamless migration of older config.toml files
    pub doc_font_scale: f32,
    pub sidebar_open: bool,
    pub sidebar_width: f32,
    pub doc_column_width: f32,
    pub prompt_height: f32,
    pub lexicon_width: f32,
    pub lexicon_height: f32,
    pub markdown_formatted: bool,
    pub brief_mode: bool,
    pub show_images: bool,
    /// Session sidebar sort field: `"recent"` (last accessed), `"name"`, or `"manual"`
    pub session_sort: String,
    /// Sort direction: `false` = descending (default for Recent), `true` = ascending
    pub session_sort_asc: bool,
    /// 2D Dataspace navigation arrow orientation: `"tabs"` (Left/Right=Breadth, Up/Down=Depth)
    /// or `"tree"` (Up/Down=Breadth, Left/Right=Depth).
    pub dataspace_arrows: String,
    /// Persistent Kōbō (工房) workspace pane dimensions.
    #[serde(default = "default_kobo_rail_width")]
    pub kobo_rail_width: f32,
    #[serde(default = "default_kobo_inspector_width")]
    pub kobo_inspector_width: f32,
    #[serde(default = "default_kobo_prompt_height")]
    pub kobo_prompt_height: f32,
    #[serde(default = "default_kobo_milestone_prompt_height")]
    pub kobo_milestone_prompt_height: f32,
    #[serde(default)]
    pub kobo_gallery_height: Option<f32>,
}

fn default_kobo_rail_width() -> f32 {
    52.0
}
fn default_kobo_inspector_width() -> f32 {
    320.0
}
fn default_kobo_prompt_height() -> f32 {
    92.0
}
fn default_kobo_milestone_prompt_height() -> f32 {
    76.0
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            theme_mode: "dark".to_string(),
            follow_omarchy_theme: true,
            font_size: 14.0,
            prompt_font_size: 14.0,
            doc_font_size: 14.0,
            ui_font: String::new(),
            mono_font: String::new(),
            doc_font: String::new(),
            doc_font_scale: 1.0,
            sidebar_open: true,
            sidebar_width: 220.0,
            doc_column_width: 460.0,
            prompt_height: 156.0,
            lexicon_width: 720.0,
            lexicon_height: 480.0,
            markdown_formatted: true,
            brief_mode: false,
            show_images: true,
            session_sort: "recent".to_string(),
            session_sort_asc: false,
            dataspace_arrows: "tabs".to_string(),
            kobo_rail_width: default_kobo_rail_width(),
            kobo_inspector_width: default_kobo_inspector_width(),
            kobo_prompt_height: default_kobo_prompt_height(),
            kobo_milestone_prompt_height: default_kobo_milestone_prompt_height(),
            kobo_gallery_height: None,
        }
    }
}

impl UiConfig {
    /// Normalizes the 3 independent font sizes (UI, Prompt, Document) and seamlessly migrates
    /// older configs that only specified `font_size` + `doc_font_scale`.
    pub fn normalize_fonts(&mut self) {
        self.font_size = self.font_size.clamp(10.0, 28.0);
        if self.prompt_font_size <= 0.0 {
            self.prompt_font_size = self.font_size;
        }
        self.prompt_font_size = self.prompt_font_size.clamp(10.0, 28.0);
        if self.doc_font_size <= 0.0 {
            let scale = if self.doc_font_scale > 0.0 {
                self.doc_font_scale.clamp(0.75, 2.0)
            } else {
                1.0
            };
            self.doc_font_size = (self.font_size * scale).round();
        }
        self.doc_font_size = self.doc_font_size.clamp(10.0, 28.0);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct EditorConfig {
    pub vim_mode: bool,
    pub spellcheck: bool,
    pub cursor_blink: bool,
    /// Opt-in live grammar checking (quiet by default so creative drafting stays calm).
    pub grammar: bool,
    /// Opt-in inline safe auto-correct on space/punctuation (undoable with Backspace).
    pub autocorrect: bool,
    /// Active grammar profile: `"light"`, `"standard"`, or `"strict"`.
    pub grammar_mode: String,
    /// English dialect: `"american"`, `"british"`, `"canadian"`, or `"australian"`.
    pub grammar_dialect: String,
    /// Harper rule names explicitly silenced by the user (e.g. `["SentenceCapitalization"]`).
    pub grammar_ignored_rules: Vec<String>,
}

impl Default for EditorConfig {
    fn default() -> Self {
        Self {
            vim_mode: false,
            spellcheck: true,
            cursor_blink: false,
            grammar: false,
            autocorrect: false,
            grammar_mode: "standard".to_string(),
            grammar_dialect: "american".to_string(),
            grammar_ignored_rules: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ComfyWorkflowProfile {
    pub megapixels: Option<f32>,
    pub aspect_ratio: Option<String>,
    pub batch_count: Option<u8>,
    pub steps: Option<u32>,
    pub cfg: Option<f32>,
    pub sampler_name: Option<String>,
    pub scheduler: Option<String>,
    pub negative_prompt: Option<String>,
    /// Target edit resolution (e.g. `1024` for `TextEncodeQwenImage21` Edit workflows).
    pub edit_resolution: Option<u32>,
    /// Denoise strength for traditional img2img workflows (`0.05..=1.0`).
    pub denoise: Option<f32>,
    /// Scale multiplier for Upscale workflows (e.g. `2.0`, `4.0`).
    pub scale_factor: Option<f32>,
}

impl ComfyWorkflowProfile {
    pub fn is_empty(&self) -> bool {
        self.megapixels.is_none()
            && self.aspect_ratio.is_none()
            && self.batch_count.is_none_or(|b| b <= 1)
            && self.steps.is_none()
            && self.cfg.is_none()
            && self.sampler_name.is_none()
            && self.scheduler.is_none()
            && self.negative_prompt.is_none()
            && self.edit_resolution.is_none()
            && self.denoise.is_none()
            && self.scale_factor.is_none()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ComfyUiConfig {
    pub default_enabled: bool,
    pub url: String,
    pub auth_mode: ComfyAuthMode,
    pub auth_username: String,
    pub auth_header_name: String,
    pub output_dir: String,
    pub thumb_px: u32,
    pub batch_count: u8,
    pub max_mp: f32,
    pub megapixels: Option<f32>,
    pub aspect_ratio: Option<String>,
    pub steps: Option<u32>,
    pub cfg: Option<f32>,
    pub sampler_name: Option<String>,
    pub scheduler: Option<String>,
    pub negative_prompt: Option<String>,
    /// Persisted default Image Edit workflow stem (e.g. `"qwen-edit-quality"`).
    pub default_edit_workflow: Option<String>,
    /// Persisted default Image Pose workflow stem (e.g. `"qwen-pose-turbo"`).
    pub default_pose_workflow: Option<String>,
    /// Persisted default Image Inpaint workflow stem (e.g. `"sdxl-fooocus-inpaint"` or `"qwen-edit-quality"`).
    pub default_inpaint_workflow: Option<String>,
    /// Persisted default Outpaint workflow stem (strictly generative Inpaint/Outpaint, e.g. `"sdxl-fooocus-inpaint"`).
    #[serde(default)]
    pub default_outpaint_workflow: Option<String>,
    /// Persisted default Erase Object workflow stem (e.g. `"sdxl-fooocus-remove"` or `"lama-remove"`).
    #[serde(default)]
    pub default_erase_workflow: Option<String>,
    /// Persisted default Image Cutout workflow stem (e.g. `"birefnet-cutout"`).
    pub default_cutout_workflow: Option<String>,
    /// Persisted default Image Upscale workflow stem (e.g. `"seedvr2-upscale"`).
    pub default_upscale_workflow: Option<String>,
    pub edit_resolution: Option<u32>,
    pub denoise: Option<f32>,
    pub scale_factor: Option<f32>,
    /// Per-workflow saved render overrides keyed by workflow stem (e.g. `"qwen-edit-quality"`).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub workflow_profiles: std::collections::BTreeMap<String, ComfyWorkflowProfile>,
}

/// Returns the OS-native default folder for saving ComfyUI renders
/// (`<Pictures>/jinrai` on Linux/macOS/Windows, falling back to `~/Pictures/jinrai`).
pub fn default_comfy_output_dir() -> String {
    if let Some(ud) = directories::UserDirs::new()
        && let Some(pics) = ud.picture_dir()
    {
        return pics.join("jinrai").to_string_lossy().to_string();
    }
    "~/Pictures/jinrai".to_string()
}

impl Default for ComfyUiConfig {
    fn default() -> Self {
        Self {
            default_enabled: true,
            url: "http://127.0.0.1:8188".to_string(),
            auth_mode: ComfyAuthMode::None,
            auth_username: String::new(),
            auth_header_name: "X-API-Key".to_string(),
            output_dir: default_comfy_output_dir(),
            thumb_px: 320,
            batch_count: 1,
            max_mp: 3.0,
            megapixels: None,
            aspect_ratio: None,
            steps: None,
            cfg: None,
            sampler_name: None,
            scheduler: None,
            negative_prompt: None,
            default_edit_workflow: None,
            default_pose_workflow: None,
            default_inpaint_workflow: None,
            default_outpaint_workflow: None,
            default_erase_workflow: None,
            default_cutout_workflow: None,
            default_upscale_workflow: None,
            edit_resolution: None,
            denoise: None,
            scale_factor: None,
            workflow_profiles: std::collections::BTreeMap::new(),
        }
    }
}

impl ComfyUiConfig {
    /// Returns the saved per-workflow profile for `workflow_stem` (or default `✦` values).
    pub fn profile_for(&self, workflow_stem: &str) -> ComfyWorkflowProfile {
        self.workflow_profiles
            .get(workflow_stem.trim())
            .cloned()
            .unwrap_or_default()
    }

    /// Saves or removes an explicit per-workflow profile for `workflow_stem`.
    pub fn set_profile_for(&mut self, workflow_stem: &str, prof: ComfyWorkflowProfile) {
        let key = workflow_stem.trim();
        if key.is_empty() {
            return;
        }
        if prof.is_empty() {
            self.workflow_profiles.remove(key);
        } else {
            self.workflow_profiles.insert(key.to_string(), prof);
        }
    }

    /// Captures the currently active ComfyUI render overrides into `workflow_profiles[stem]`.
    /// Removes the map entry when every override is back to workflow default (`None` / batch 1).
    pub fn save_workflow_profile(&mut self, workflow_stem: &str) {
        let key = workflow_stem.trim();
        if key.is_empty() {
            return;
        }
        let prof = ComfyWorkflowProfile {
            megapixels: self.megapixels,
            aspect_ratio: self.aspect_ratio.clone(),
            batch_count: (self.batch_count > 1).then_some(self.batch_count.clamp(1, 4)),
            steps: self.steps,
            cfg: self.cfg,
            sampler_name: self.sampler_name.clone(),
            scheduler: self.scheduler.clone(),
            negative_prompt: self.negative_prompt.clone(),
            edit_resolution: self.edit_resolution,
            denoise: self.denoise,
            scale_factor: self.scale_factor,
        };
        if prof.is_empty() {
            self.workflow_profiles.remove(key);
        } else {
            self.workflow_profiles.insert(key.to_string(), prof);
        }
    }

    /// Loads saved per-workflow overrides for `workflow_stem` into the active render fields
    /// (resetting to `None` / batch 1 when that workflow has no saved overrides).
    pub fn apply_workflow_profile(&mut self, workflow_stem: &str) {
        let prof = self
            .workflow_profiles
            .get(workflow_stem.trim())
            .cloned()
            .unwrap_or_default();
        self.megapixels = prof.megapixels;
        self.aspect_ratio = prof.aspect_ratio;
        self.batch_count = prof.batch_count.unwrap_or(1).clamp(1, 4);
        self.steps = prof.steps;
        self.cfg = prof.cfg;
        self.sampler_name = prof.sampler_name;
        self.scheduler = prof.scheduler;
        self.negative_prompt = prof.negative_prompt;
        self.edit_resolution = prof.edit_resolution;
        self.denoise = prof.denoise;
        self.scale_factor = prof.scale_factor;
    }

    /// Resets all active render overrides back to workflow defaults (`✦`) and removes the saved profile.
    pub fn reset_workflow_profile(&mut self, workflow_stem: Option<&str>) {
        self.megapixels = None;
        self.aspect_ratio = None;
        self.batch_count = 1;
        self.steps = None;
        self.cfg = None;
        self.sampler_name = None;
        self.scheduler = None;
        self.negative_prompt = None;
        self.edit_resolution = None;
        self.denoise = None;
        self.scale_factor = None;
        if let Some(stem) = workflow_stem.map(str::trim).filter(|s| !s.is_empty()) {
            self.workflow_profiles.remove(stem);
        }
    }

    /// Returns true if any active render override differs from workflow defaults.
    pub fn has_any_render_override(&self) -> bool {
        self.megapixels.is_some()
            || self.aspect_ratio.is_some()
            || self.batch_count > 1
            || self.steps.is_some()
            || self.cfg.is_some()
            || self.sampler_name.is_some()
            || self.scheduler.is_some()
            || self.negative_prompt.is_some()
    }
    /// Builds the optional HTTP auth header `(name, value)` using a secret token from `secrets.toml`.
    pub fn build_auth_header(&self, token: Option<&str>) -> Option<(String, String)> {
        let tok = token.map(str::trim).filter(|s| !s.is_empty())?;
        match self.auth_mode {
            ComfyAuthMode::None => None,
            ComfyAuthMode::Bearer => Some(("Authorization".to_string(), format!("Bearer {tok}"))),
            ComfyAuthMode::Basic => {
                let creds = format!("{}:{tok}", self.auth_username.trim());
                let encoded = crate::export::base64_encode(creds.as_bytes());
                Some(("Authorization".to_string(), format!("Basic {encoded}")))
            }
            ComfyAuthMode::Header => {
                let hdr = if self.auth_header_name.trim().is_empty() {
                    "X-API-Key"
                } else {
                    self.auth_header_name.trim()
                };
                Some((hdr.to_string(), tok.to_string()))
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WorkspaceConfig {
    /// "approval" or "yolo"
    pub default_mode: String,
    /// Parent folder for per-session workspaces (default: `<OS Documents>/jinrai`, mirroring `<Pictures>/jinrai`).
    pub root_dir: String,
}

impl Default for WorkspaceConfig {
    fn default() -> Self {
        Self {
            default_mode: "approval".to_string(),
            root_dir: crate::workspace::default_workspaces_root()
                .to_string_lossy()
                .to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OmarchyPalette {
    pub name: String,
    pub is_dark: bool,
    pub background: String,
    pub panel: String,
    pub surface: String,
    pub border: String,
    pub selection: String,
    pub foreground: String,
    pub accent: String,
    pub muted: String,
    pub success: String,
    pub warning: String,
    pub danger: String,
}

impl JinraiConfig {
    /// Returns the OS-native config directory path without creating it on disk.
    pub fn config_dir_path_no_create() -> Option<PathBuf> {
        ProjectDirs::from("ai", "jinr", "jinrai").map(|p| p.config_dir().to_path_buf())
    }

    /// Returns the OS-native local data directory path without creating it on disk.
    pub fn data_dir_path_no_create() -> Option<PathBuf> {
        ProjectDirs::from("ai", "jinr", "jinrai").map(|p| p.data_local_dir().to_path_buf())
    }

    pub fn default_config_dir() -> Result<PathBuf> {
        let proj = ProjectDirs::from("ai", "jinr", "jinrai")
            .ok_or_else(|| anyhow!("could not resolve OS config directory for jinrai"))?;
        let dir = proj.config_dir().to_path_buf();
        std::fs::create_dir_all(&dir)
            .with_context(|| format!("failed to create config dir {}", dir.display()))?;
        Ok(dir)
    }

    pub fn default_config_path() -> Result<PathBuf> {
        Ok(Self::default_config_dir()?.join("config.toml"))
    }

    pub fn load_or_create_default() -> Result<(Self, PathBuf)> {
        let path = Self::default_config_path()?;
        let cfg = Self::load_or_create(&path)?;
        Ok((cfg, path))
    }

    pub fn load_or_create(path: &Path) -> Result<Self> {
        if path.is_file() {
            let raw = std::fs::read_to_string(path)
                .with_context(|| format!("failed to read {}", path.display()))?;
            let mut cfg: JinraiConfig = toml::from_str(&raw)
                .with_context(|| format!("failed to parse TOML in {}", path.display()))?;
            cfg.ui.normalize_fonts();
            cfg.providers.normalize(&cfg.ollama.default_url);
            cfg.providers.normalize_comfy(&cfg.comfyui);
            // Migrate renamed bundled workflow stems (`qwen-turbo` -> `qwen-create-turbo`, etc.)
            for (old_k, new_k) in [
                ("qwen-turbo", "qwen-create-turbo"),
                ("qwen-quality", "qwen-create-quality"),
            ] {
                if let Some(prof) = cfg.comfyui.workflow_profiles.remove(old_k) {
                    cfg.comfyui
                        .workflow_profiles
                        .entry(new_k.to_string())
                        .or_insert(prof);
                }
            }
            if cfg
                .comfyui
                .default_inpaint_workflow
                .as_deref()
                .is_some_and(|s| {
                    matches!(
                        s.to_ascii_lowercase().as_str(),
                        "flux-inpaint-turbo"
                            | "flux-inpaint-quality"
                            | "qwen-inpaint-turbo"
                            | "qwen-inpaint-quality"
                            | "lama-remove"
                            | "sdxl-fooocus-remove"
                    )
                })
            {
                cfg.comfyui.default_inpaint_workflow = Some("sdxl-fooocus-inpaint".to_string());
            }
            return Ok(cfg);
        }
        let mut cfg = Self::default();
        cfg.ui.normalize_fonts();
        cfg.providers.normalize(&cfg.ollama.default_url);
        cfg.providers.normalize_comfy(&cfg.comfyui);
        cfg.save(path)?;
        Ok(cfg)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let body = toml::to_string_pretty(self).context("failed to serialize JinraiConfig")?;
        let header = "# Jinrai (jinr.ai) configuration — human-readable, local-first defaults\n\n";
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, format!("{header}{body}"))
            .with_context(|| format!("failed to write {}", tmp.display()))?;
        std::fs::rename(&tmp, path)
            .with_context(|| format!("failed to commit {}", path.display()))?;
        Ok(())
    }
}

pub fn parse_hex_rgb(hex: &str) -> Option<(u8, u8, u8)> {
    let s = hex.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some((r, g, b))
}

pub fn relative_luminance(hex: &str) -> f32 {
    let Some((r, g, b)) = parse_hex_rgb(hex) else {
        return 0.0;
    };
    let to_lin = |c: u8| {
        let v = (c as f32) / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * to_lin(r) + 0.7152 * to_lin(g) + 0.0722 * to_lin(b)
}

pub fn load_omarchy_palette() -> Option<OmarchyPalette> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let xdg_state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/state"));
    let xdg_config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));

    // Modern Omarchy puts live theme in ~/.local/state/omarchy/current/theme/colors.toml;
    // older Omarchy used ~/.config/omarchy/current/theme/colors.toml.
    let candidates = [
        xdg_state.join("omarchy/current"),
        xdg_config.join("omarchy/current"),
    ];
    for current in candidates {
        let colors_path = current.join("theme/colors.toml");
        if !colors_path.is_file() {
            continue;
        }
        let name_path = current.join("theme.name");
        let name = std::fs::read_to_string(name_path)
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Omarchy".to_string());
        if let Some(pal) = parse_omarchy_colors_toml(&colors_path, &name) {
            return Some(pal);
        }
    }
    None
}

pub fn parse_omarchy_colors_toml(path: &Path, name: &str) -> Option<OmarchyPalette> {
    if !path.is_file() {
        return None;
    }
    let raw = std::fs::read_to_string(path).ok()?;
    let table: toml::Table = toml::from_str(&raw).ok()?;
    let get_hex = |key: &str| -> Option<String> {
        let v = table.get(key)?.as_str()?.trim();
        parse_hex_rgb(v)?;
        Some(if v.starts_with('#') {
            v.to_string()
        } else {
            format!("#{v}")
        })
    };

    let background = get_hex("background").or_else(|| get_hex("color0"))?;
    let foreground = get_hex("foreground").or_else(|| get_hex("color7"))?;
    let accent = get_hex("accent")
        .or_else(|| get_hex("blue"))
        .or_else(|| get_hex("color4"))
        .or_else(|| get_hex("cyan"))
        .or_else(|| get_hex("color6"))
        .unwrap_or_else(|| "#7aa2f7".to_string());
    let panel = get_hex("dark_background")
        .or_else(|| {
            get_hex("color0")
                .filter(|c| c.to_lowercase() != background.to_lowercase())
        })
        .or_else(|| get_hex("darker_background"))
        .unwrap_or_else(|| background.clone());
    let surface = get_hex("lighter_background")
        .or_else(|| get_hex("selection"))
        .or_else(|| get_hex("selection_background"))
        .unwrap_or_else(|| panel.clone());
    let border = get_hex("selection")
        .or_else(|| get_hex("lighter_background"))
        .or_else(|| get_hex("muted"))
        .or_else(|| get_hex("color8"))
        .unwrap_or_else(|| "#44475a".to_string());
    let selection = get_hex("selection")
        .or_else(|| get_hex("selection_background"))
        .unwrap_or_else(|| surface.clone());
    // Prefer light_foreground so muted labels & 0.5-opacity Fish ghost text remain clearly readable
    let muted = get_hex("light_foreground")
        .or_else(|| get_hex("color8"))
        .or_else(|| get_hex("muted"))
        .unwrap_or_else(|| "#a9b1d6".to_string());
    let success = get_hex("green")
        .or_else(|| get_hex("color2"))
        .unwrap_or_else(|| "#9ece6a".to_string());
    let warning = get_hex("yellow")
        .or_else(|| get_hex("orange"))
        .or_else(|| get_hex("color3"))
        .unwrap_or_else(|| "#e0af68".to_string());
    let danger = get_hex("red")
        .or_else(|| get_hex("color1"))
        .unwrap_or_else(|| "#f7768e".to_string());
    let is_dark = match table.get("mode").and_then(|v| v.as_str()) {
        Some(m) if m.eq_ignore_ascii_case("dark") => true,
        Some(m) if m.eq_ignore_ascii_case("light") => false,
        _ => relative_luminance(&background) < 0.42,
    };

    Some(OmarchyPalette {
        name: name.to_string(),
        is_dark,
        background,
        panel,
        surface,
        border,
        selection,
        foreground,
        accent,
        muted,
        success,
        warning,
        danger,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn creates_and_reloads_config_toml_with_partial_override() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("config.toml");

        let cfg = JinraiConfig::load_or_create(&path).unwrap();
        assert_eq!(cfg.ollama.default_url, DEFAULT_OLLAMA_URL);
        assert!(!cfg.ollama.default_online);
        assert!(cfg.comfyui.default_enabled);
        assert!(path.is_file());

        // Partial user edit preserves defaults for unspecified fields
        std::fs::write(
            &path,
            "[ui]\ntheme_mode = \"light\"\nfont_size = 15.5\nui_font = \"Adwaita Sans\"\nmono_font = \"JetBrainsMono Nerd Font\"\ndoc_font = \"iA Writer Quattro S\"\ndoc_font_scale = 1.15\n",
        )
        .unwrap();
        let reloaded = JinraiConfig::load_or_create(&path).unwrap();
        assert_eq!(reloaded.ui.theme_mode, "light");
        assert_eq!(reloaded.ui.font_size, 15.5);
        assert_eq!(reloaded.ui.ui_font, "Adwaita Sans");
        assert_eq!(reloaded.ui.mono_font, "JetBrainsMono Nerd Font");
        assert_eq!(reloaded.ui.doc_font, "iA Writer Quattro S");
        assert!((reloaded.ui.doc_font_scale - 1.15).abs() < 1e-6);
        assert_eq!(reloaded.ollama.default_url, DEFAULT_OLLAMA_URL);
        assert_eq!(reloaded.comfyui.thumb_px, 320);
    }

    #[test]
    fn parses_omarchy_dark_and_light_palettes() {
        let dir = TempDir::new().unwrap();
        let dark_p = dir.path().join("dark.toml");
        std::fs::write(
            &dark_p,
            "background = \"#1a1b26\"\nforeground = \"#c0caf5\"\naccent = \"#7aa2f7\"\ncolor8 = \"#565f89\"\n",
        )
        .unwrap();
        let pal = parse_omarchy_colors_toml(&dark_p, "Tokyo Night").unwrap();
        assert!(pal.is_dark);
        assert_eq!(pal.accent, "#7aa2f7");

        let light_p = dir.path().join("light.toml");
        std::fs::write(
            &light_p,
            "background = \"#eff1f5\"\nforeground = \"#4c4f69\"\naccent = \"#1e66f5\"\n",
        )
        .unwrap();
        let pal_l = parse_omarchy_colors_toml(&light_p, "Latte").unwrap();
        assert!(!pal_l.is_dark);

        // Modern Omarchy (~/.local/state/omarchy/current/theme/colors.toml) format
        let modern_p = dir.path().join("gruvbox.toml");
        std::fs::write(
            &modern_p,
            "mode = \"dark\"\naccent = \"#7daea3\"\nselection = \"#504945\"\nbackground = \"#282828\"\ndark_background = \"#1e1e1e\"\nlighter_background = \"#3c3836\"\nforeground = \"#d4be98\"\nlight_foreground = \"#bdae93\"\ngreen = \"#a9b665\"\nyellow = \"#d8a657\"\nred = \"#ea6962\"\n",
        )
        .unwrap();
        let gruv = parse_omarchy_colors_toml(&modern_p, "gruvbox").unwrap();
        assert!(gruv.is_dark);
        assert_eq!(gruv.panel, "#1e1e1e");
        assert_eq!(gruv.surface, "#3c3836");
        assert_eq!(gruv.accent, "#7daea3");
        assert_eq!(gruv.muted, "#bdae93");
        assert_eq!(gruv.success, "#a9b665");
    }

    #[test]
    fn comfy_workflow_profiles_roundtrip_in_config_toml() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("config.toml");

        let mut cfg = JinraiConfig::load_or_create(&path).unwrap();
        cfg.comfyui.megapixels = Some(1.5);
        cfg.comfyui.aspect_ratio = Some("16:9 (Widescreen)".to_string());
        cfg.comfyui.batch_count = 3;
        cfg.comfyui.steps = Some(28);
        cfg.comfyui.cfg = Some(3.5);
        cfg.comfyui.sampler_name = Some("dpmpp_2m".to_string());
        cfg.comfyui.scheduler = Some("karras".to_string());
        cfg.comfyui.save_workflow_profile("flux-dev");

        // Switch to another workflow with its own distinct overrides
        cfg.comfyui.apply_workflow_profile("sdxl-turbo");
        assert_eq!(cfg.comfyui.megapixels, None);
        assert_eq!(cfg.comfyui.batch_count, 1);
        cfg.comfyui.steps = Some(4);
        cfg.comfyui.cfg = Some(1.0);
        cfg.comfyui.save_workflow_profile("sdxl-turbo");
        cfg.save(&path).unwrap();

        let mut reloaded = JinraiConfig::load_or_create(&path).unwrap();
        reloaded.comfyui.apply_workflow_profile("flux-dev");
        assert_eq!(reloaded.comfyui.megapixels, Some(1.5));
        assert_eq!(
            reloaded.comfyui.aspect_ratio.as_deref(),
            Some("16:9 (Widescreen)")
        );
        assert_eq!(reloaded.comfyui.batch_count, 3);
        assert_eq!(reloaded.comfyui.steps, Some(28));
        assert_eq!(reloaded.comfyui.cfg, Some(3.5));
        assert_eq!(reloaded.comfyui.sampler_name.as_deref(), Some("dpmpp_2m"));
        assert_eq!(reloaded.comfyui.scheduler.as_deref(), Some("karras"));

        reloaded.comfyui.reset_workflow_profile(Some("flux-dev"));
        assert!(!reloaded.comfyui.has_any_render_override());
        assert!(!reloaded.comfyui.workflow_profiles.contains_key("flux-dev"));
        assert!(reloaded.comfyui.workflow_profiles.contains_key("sdxl-turbo"));
    }
}
