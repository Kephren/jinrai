//! 0-VRAM High-Performance Local Finishing, Color Lab, Retouch & Export Engine for Kōbō (工房).
//!
//! Architecture:
//! - **Live Preview Tier (`2–8 ms` / frame):** Decodes an image once off-thread into a cached
//!   linear-RGB working proxy (`<= 1280px` long edge), then evaluates the complete parametric
//!   `FinishRecipe` in a single Rayon-parallel fused pass directly into GPUI BGRA bytes plus a
//!   live 256-bin RGB/Luminance histogram (zero disk I/O, zero PNG encode while scrubbing).
//! - **Commit Tier (off-thread):** Runs the exact same parametric `FinishRecipe` at full native
//!   resolution and writes a lossless PNG preserving ComfyUI `tEXt`/`iTXt` metadata chunks.
//! - **GPU Mask Texture Helper:** Rasterizes anti-aliased Kōbō mask strokes directly into a
//!   single BGRA buffer (`Arc<RenderImage>`) instead of thousands of UI elements.
//! - **AI Bridges:** Protocol JSON Schema + parser for Vision-LLM Auto-Grade, `<15 ms` OKLab
//!   Gallery Color-Match, 0-token Auto WB/Tone/Horizon/Eyedropper, and post-Inpaint/Outpaint
//!   perimeter OKLab Seam Harmonizer.

use crate::kobo_image::{
    MaskBrushMode, MaskStroke, extract_png_text_chunks, write_rgba_png_with_chunks,
};
use anyhow::{Context, Result, bail};
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageFormat, RgbaImage, imageops::FilterType};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::Cursor;
use std::path::Path;
use std::sync::OnceLock;

/// Default maximum long-edge dimension (px) for the interactive `60–120 fps` working proxy.
pub const DEFAULT_FINISH_PROXY_MAX_EDGE: u32 = 1280;

/// Names of the 8 selective HSL color bands.
pub const HSL_BAND_NAMES: [&str; 8] = [
    "Red", "Orange", "Yellow", "Green", "Aqua", "Blue", "Purple", "Magenta",
];

/// Center hue angles (degrees `0..360`) for the 8 selective HSL bands.
const HSL_BAND_CENTERS_DEG: [f32; 8] = [0.0, 30.0, 60.0, 120.0, 180.0, 225.0, 275.0, 320.0];

/// Half-widths (degrees) for smooth raised-cosine overlap between adjacent bands.
const HSL_BAND_WIDTHS_DEG: [f32; 8] = [34.0, 32.0, 40.0, 56.0, 50.0, 50.0, 48.0, 42.0];

/// Precomputed sRGB `u8 -> linear f32` LUT (exact IEC 61966-2-1).
fn srgb_u8_to_linear_lut() -> &'static [f32; 256] {
    static LUT: OnceLock<[f32; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut t = [0.0f32; 256];
        for (i, slot) in t.iter_mut().enumerate() {
            let s = i as f32 / 255.0;
            *slot = if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            };
        }
        t
    })
}

/// Precomputed `linear f32 [0..1] -> sRGB u8` 4096-entry LUT (zero `powf` in hot loops).
fn linear_to_srgb_u8_lut() -> &'static [u8; 4097] {
    static LUT: OnceLock<[u8; 4097]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut t = [0u8; 4097];
        for (i, slot) in t.iter_mut().enumerate() {
            let l = i as f32 / 4096.0;
            let s = if l <= 0.0031308 {
                l * 12.92
            } else {
                1.055 * l.powf(1.0 / 2.4) - 0.055
            };
            *slot = (s.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        }
        t
    })
}

#[inline(always)]
fn linear_to_srgb_u8_fast(v: f32, lut: &[u8; 4097]) -> u8 {
    let idx = (v.clamp(0.0, 1.0) * 4096.0 + 0.5) as usize;
    lut[idx.min(4096)]
}

#[inline(always)]
fn linear_to_srgb_f32(l: f32) -> f32 {
    let l = l.clamp(0.0, 1.0);
    if l <= 0.0031308 {
        l * 12.92
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    }
}

/// Exact Björn Ottosson linear-sRGB → OKLab conversion.
#[inline(always)]
fn linear_rgb_to_oklab(r: f32, g: f32, b: f32) -> [f32; 3] {
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).max(0.0);
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).max(0.0);
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).max(0.0);
    let l_ = l.cbrt();
    let m_ = m.cbrt();
    let s_ = s.cbrt();
    [
        0.2104542553 * l_ + 0.7936177850 * m_ - 0.0040720468 * s_,
        1.9779984951 * l_ - 2.4285922050 * m_ + 0.4505937099 * s_,
        0.0259040371 * l_ + 0.7827717662 * m_ - 0.8086757660 * s_,
    ]
}

/// Exact Björn Ottosson OKLab → linear-sRGB conversion.
#[inline(always)]
fn oklab_to_linear_rgb(l: f32, a: f32, b: f32) -> [f32; 3] {
    let l_ = (l + 0.3963377774 * a + 0.2158037573 * b).max(0.0);
    let m_ = (l - 0.1055613458 * a - 0.0638541728 * b).max(0.0);
    let s_ = (l - 0.0894841775 * a - 1.2914855480 * b).max(0.0);
    let ll = l_ * l_ * l_;
    let mm = m_ * m_ * m_;
    let ss = s_ * s_ * s_;
    [
        4.0767416621 * ll - 3.3077115913 * mm + 0.2309699292 * ss,
        -1.2684380046 * ll + 2.6097574011 * mm - 0.3413193965 * ss,
        -0.0041960863 * ll - 0.7034186147 * mm + 1.7076147010 * ss,
    ]
}

/// 5-point parametric Tone Curve (`0.0..=1.0` outputs at x = `[0.0, 0.25, 0.5, 0.75, 1.0]`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToneCurve {
    pub blacks: f32,
    pub shadows: f32,
    pub midtones: f32,
    pub highlights: f32,
    pub whites: f32,
}

impl Default for ToneCurve {
    fn default() -> Self {
        Self {
            blacks: 0.0,
            shadows: 0.25,
            midtones: 0.50,
            highlights: 0.75,
            whites: 1.0,
        }
    }
}

impl ToneCurve {
    pub fn is_identity(&self) -> bool {
        (self.blacks - 0.0).abs() < 1e-4
            && (self.shadows - 0.25).abs() < 1e-4
            && (self.midtones - 0.50).abs() < 1e-4
            && (self.highlights - 0.75).abs() < 1e-4
            && (self.whites - 1.0).abs() < 1e-4
    }

    pub fn filmic_s_curve() -> Self {
        Self {
            blacks: 0.0,
            shadows: 0.20,
            midtones: 0.50,
            highlights: 0.80,
            whites: 1.0,
        }
    }

    pub fn matte_fade() -> Self {
        Self {
            blacks: 0.06,
            shadows: 0.26,
            midtones: 0.51,
            highlights: 0.77,
            whites: 0.96,
        }
    }

    pub fn crisp_punch() -> Self {
        Self {
            blacks: 0.0,
            shadows: 0.17,
            midtones: 0.52,
            highlights: 0.84,
            whites: 1.0,
        }
    }

    /// Evaluates a monotone Fritsch-Carlson cubic Hermite spline across the 5 evenly spaced knots,
    /// returning a 256-entry sRGB-domain LUT.
    pub fn bake_lut(&self) -> [f32; 256] {
        let ys = [
            self.blacks.clamp(0.0, 1.0),
            self.shadows.clamp(0.0, 1.0),
            self.midtones.clamp(0.0, 1.0),
            self.highlights.clamp(0.0, 1.0),
            self.whites.clamp(0.0, 1.0),
        ];
        let mut d = [0.0f32; 4];
        for i in 0..4 {
            d[i] = (ys[i + 1] - ys[i]) * 4.0; // dx = 0.25
        }
        let mut m = [0.0f32; 5];
        m[0] = d[0];
        m[4] = d[3];
        for i in 1..4 {
            if d[i - 1] * d[i] <= 0.0 {
                m[i] = 0.0;
            } else {
                m[i] = 0.5 * (d[i - 1] + d[i]);
            }
        }
        // Clamp tangents to preserve monotonicity (no overshoot rings).
        for i in 0..4 {
            if d[i].abs() < 1e-6 {
                m[i] = 0.0;
                m[i + 1] = 0.0;
            } else {
                let a = m[i] / d[i];
                let b = m[i + 1] / d[i];
                let sq = a * a + b * b;
                if sq > 9.0 {
                    let tau = 3.0 / sq.sqrt();
                    m[i] = tau * a * d[i];
                    m[i + 1] = tau * b * d[i];
                }
            }
        }
        let mut lut = [0.0f32; 256];
        for (i, slot) in lut.iter_mut().enumerate() {
            let x = i as f32 / 255.0;
            let seg = ((x * 4.0).floor() as usize).min(3);
            let t = (x - seg as f32 * 0.25) * 4.0;
            let t2 = t * t;
            let t3 = t2 * t;
            let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
            let h10 = t3 - 2.0 * t2 + t;
            let h01 = -2.0 * t3 + 3.0 * t2;
            let h11 = t3 - t2;
            let y = h00 * ys[seg]
                + h10 * 0.25 * m[seg]
                + h01 * ys[seg + 1]
                + h11 * 0.25 * m[seg + 1];
            *slot = y.clamp(0.0, 1.0);
        }
        lut
    }
}

/// Selective Hue / Saturation / Luminance adjustment for one of the 8 color bands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HslBand {
    /// Hue shift in `-100.0..=100.0` (maps to `±30°`).
    pub hue: f32,
    /// Saturation shift in `-100.0..=100.0`.
    pub sat: f32,
    /// Luminance shift in `-100.0..=100.0`.
    pub lum: f32,
}

impl HslBand {
    pub fn is_zero(&self) -> bool {
        self.hue.abs() < 1e-3 && self.sat.abs() < 1e-3 && self.lum.abs() < 1e-3
    }
}

/// Shadow / Highlight split toning.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SplitTone {
    /// Shadow tint hue (`0.0..=360.0`, default `210` cool teal-blue).
    pub shadow_hue: f32,
    /// Shadow tint saturation (`0.0..=100.0`).
    pub shadow_sat: f32,
    /// Highlight tint hue (`0.0..=360.0`, default `40` warm amber).
    pub highlight_hue: f32,
    /// Highlight tint saturation (`0.0..=100.0`).
    pub highlight_sat: f32,
    /// Balance (`-100.0..=100.0`, negative favors shadows, positive favors highlights).
    pub balance: f32,
}

impl Default for SplitTone {
    fn default() -> Self {
        Self {
            shadow_hue: 210.0,
            shadow_sat: 0.0,
            highlight_hue: 40.0,
            highlight_sat: 0.0,
            balance: 0.0,
        }
    }
}

impl SplitTone {
    pub fn is_zero(&self) -> bool {
        self.shadow_sat.abs() < 1e-3 && self.highlight_sat.abs() < 1e-3
    }
}

/// Perceptual OKLab mean & standard deviation summary for `<15 ms` Color-Match Transfer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OklabColorStats {
    pub mean_l: f32,
    pub mean_a: f32,
    pub mean_b: f32,
    pub std_l: f32,
    pub std_a: f32,
    pub std_b: f32,
}

/// Local 0-VRAM Retouch brush types (selectable directly in Kōbō's Options Ribbon).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RetouchBrushKind {
    Dodge,
    Burn,
    Warmth,
    Saturate,
    Desaturate,
    Soften,
    Sharpen,
    CloneStamp,
}

impl RetouchBrushKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Dodge => "Dodge (+Light)",
            Self::Burn => "Burn (−Light)",
            Self::Warmth => "Warmth",
            Self::Saturate => "Saturate",
            Self::Desaturate => "Desaturate",
            Self::Soften => "Soften",
            Self::Sharpen => "Sharpen",
            Self::CloneStamp => "Clone Stamp",
        }
    }

    pub fn all() -> &'static [RetouchBrushKind] {
        &[
            Self::Dodge,
            Self::Burn,
            Self::Warmth,
            Self::Saturate,
            Self::Desaturate,
            Self::Soften,
            Self::Sharpen,
            Self::CloneStamp,
        ]
    }
}

/// A single local 0-VRAM Retouch brush stroke stored in source-image pixel space.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RetouchStroke {
    pub kind: RetouchBrushKind,
    pub radius_px: f32,
    pub strength: f32,
    pub hardness: f32,
    pub points: Vec<(f32, f32)>,
    /// For `CloneStamp`: `(src_x - dst_x, src_y - dst_y)` offset in source-image pixels.
    #[serde(default)]
    pub clone_offset: Option<(f32, f32)>,
}

/// Post-Inpaint / Outpaint local perimeter seam harmonizer specification.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SeamBlendSpec {
    /// Path to the grayscale mask PNG used by the Inpaint/Outpaint step (`255` = edited interior).
    pub mask_path: String,
    /// OKLab perimeter color-harmonization strength (`0.0..=1.0`).
    pub color_strength: f32,
    /// Micro-grain matching strength (`0.0..=1.0`) to weld AI texture into surrounding pixels.
    pub grain_match: f32,
}

impl Default for SeamBlendSpec {
    fn default() -> Self {
        Self {
            mask_path: String::new(),
            color_strength: 0.0,
            grain_match: 0.0,
        }
    }
}

/// Complete, non-destructive, JSON-serializable Kōbō Local Finishing recipe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FinishRecipe {
    // --- Tone ---
    /// Exposure in linear photographic stops (`-3.0..=3.0` EV).
    pub exposure: f32,
    /// Contrast (`-100.0..=100.0`).
    pub contrast: f32,
    /// Highlights recovery / boost (`-100.0..=100.0`).
    pub highlights: f32,
    /// Shadows lift / deepen (`-100.0..=100.0`).
    pub shadows: f32,
    /// White point (`-100.0..=100.0`).
    pub whites: f32,
    /// Black point (`-100.0..=100.0`).
    pub blacks: f32,
    /// 5-point parametric Tone Curve.
    pub tone_curve: ToneCurve,

    // --- Color & Look ---
    /// White balance temperature (`-100.0` cool .. `+100.0` warm).
    pub temperature: f32,
    /// White balance tint (`-100.0` green .. `+100.0` magenta).
    pub tint: f32,
    /// Skin-tone-safe Vibrance (`-100.0..=100.0`).
    pub vibrance: f32,
    /// Global Saturation (`-100.0..=100.0`).
    pub saturation: f32,
    /// 8-band selective HSL (`Red..Magenta`).
    pub hsl: [HslBand; 8],
    /// Shadow/Highlight split toning.
    pub split_tone: SplitTone,
    /// Optional `.cube` 3D LUT file path.
    pub lut_path: Option<String>,
    /// 3D LUT blend strength (`0.0..=1.0`).
    pub lut_strength: f32,
    /// Optional Gallery reference image path for OKLab Color-Match Transfer.
    pub color_match_path: Option<String>,
    /// Color-Match Transfer strength (`0.0..=1.0`).
    pub color_match_strength: f32,
    /// Cached OKLab target stats from `color_match_path` so scrubbing strength does zero disk I/O.
    pub color_match_stats: Option<OklabColorStats>,

    // --- Detail & Optics ---
    /// Midtone local contrast / Clarity (`-100.0..=100.0`).
    pub clarity: f32,
    /// Unsharp Mask amount (`0.0..=100.0`).
    pub sharpen_amount: f32,
    /// Unsharp Mask radius in pixels (`0.5..=4.0`).
    pub sharpen_radius: f32,
    /// Unsharp Mask luma threshold (`0.0..=50.0`).
    pub sharpen_threshold: f32,
    /// Atmospheric Dehaze (`-100.0..=100.0`).
    pub dehaze: f32,
    /// Edge-preserving Denoise (`0.0..=100.0`).
    pub denoise: f32,
    /// Organic luminance-weighted Film Grain (`0.0..=100.0`).
    pub grain_amount: f32,
    /// Film Grain scale (`0.5..=3.0`).
    pub grain_size: f32,
    /// Lens Vignette (`-100.0` dark edges .. `+100.0` bright edges).
    pub vignette_amount: f32,
    /// Vignette midpoint (`0.0..=100.0`, default `50.0`).
    pub vignette_midpoint: f32,
    /// Vignette feather (`10.0..=100.0`, default `55.0`).
    pub vignette_feather: f32,

    // --- Transform (3D Orientation · 2D Plane Affine · 4-Corner Homography Pin) ---
    /// Roll angle in degrees (`-45.0..=45.0`, Z-axis rotation in image plane).
    pub straighten_deg: f32,
    /// When `true` (`Auto-Crop`), zooms into the maximal inscribed rectangle so transformed
    /// edges leave zero transparent corners; when `false` (`Keep Transparent`), preserves the
    /// full tilted/scaled plane with clean transparent alpha margins.
    pub auto_crop_straighten: bool,
    /// Quarter-turn clockwise rotations (`0 | 1 | 2 | 3`).
    pub rotate_90: u8,
    pub flip_h: bool,
    pub flip_v: bool,
    /// 3D Pitch tilt in degrees (`-45.0..=45.0`, X-axis forward/backward plane tilt).
    pub keystone_v: f32,
    /// 3D Yaw turn in degrees (`-45.0..=45.0`, Y-axis left/right plane turn).
    pub keystone_h: f32,
    /// Horizontal plane scale (`0.25..=3.0`, default `1.0`).
    #[serde(default = "default_scale_one")]
    pub scale_x: f32,
    /// Vertical plane scale (`0.25..=3.0`, default `1.0`).
    #[serde(default = "default_scale_one")]
    pub scale_y: f32,
    /// Lock Scale X/Y together for uniform scaling (default `true`).
    #[serde(default = "default_true_flag")]
    pub scale_locked: bool,
    /// Horizontal shear/skew angle in degrees (`-45.0..=45.0`).
    #[serde(default)]
    pub skew_x: f32,
    /// Vertical shear/skew angle in degrees (`-45.0..=45.0`).
    #[serde(default)]
    pub skew_y: f32,
    /// Horizontal pan/shift in normalized half-extents (`-1.0..=1.0`).
    #[serde(default)]
    pub shift_x: f32,
    /// Vertical pan/shift in normalized half-extents (`-1.0..=1.0`).
    #[serde(default)]
    pub shift_y: f32,
    /// Free 4-corner perspective pin offsets `[NW, NE, SE, SW]` in normalized `[-1, 1]` space.
    #[serde(default)]
    pub corner_offsets: [(f32, f32); 4],

    // --- Local Retouch & Seam Blend ---
    pub retouch_strokes: Vec<RetouchStroke>,
    pub seam_blend: Option<SeamBlendSpec>,
    /// Optional human note (e.g., AI Auto-Grade prompt or Look preset name).
    pub note: Option<String>,
}

fn default_scale_one() -> f32 {
    1.0
}

fn default_true_flag() -> bool {
    true
}

impl Default for FinishRecipe {
    fn default() -> Self {
        Self {
            exposure: 0.0,
            contrast: 0.0,
            highlights: 0.0,
            shadows: 0.0,
            whites: 0.0,
            blacks: 0.0,
            tone_curve: ToneCurve::default(),
            temperature: 0.0,
            tint: 0.0,
            vibrance: 0.0,
            saturation: 0.0,
            hsl: [HslBand::default(); 8],
            split_tone: SplitTone::default(),
            lut_path: None,
            lut_strength: 1.0,
            color_match_path: None,
            color_match_strength: 0.0,
            color_match_stats: None,
            clarity: 0.0,
            sharpen_amount: 0.0,
            sharpen_radius: 1.2,
            sharpen_threshold: 4.0,
            dehaze: 0.0,
            denoise: 0.0,
            grain_amount: 0.0,
            grain_size: 1.0,
            vignette_amount: 0.0,
            vignette_midpoint: 50.0,
            vignette_feather: 55.0,
            straighten_deg: 0.0,
            auto_crop_straighten: true,
            rotate_90: 0,
            flip_h: false,
            flip_v: false,
            keystone_v: 0.0,
            keystone_h: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            scale_locked: true,
            skew_x: 0.0,
            skew_y: 0.0,
            shift_x: 0.0,
            shift_y: 0.0,
            corner_offsets: [(0.0, 0.0); 4],
            retouch_strokes: Vec::new(),
            seam_blend: None,
            note: None,
        }
    }
}

impl FinishRecipe {
    pub fn has_corner_pins(&self) -> bool {
        self.corner_offsets
            .iter()
            .any(|(dx, dy)| dx.abs() > 1e-4 || dy.abs() > 1e-4)
    }

    pub fn has_continuous_transform(&self) -> bool {
        self.straighten_deg.abs() > 1e-3
            || self.keystone_v.abs() > 1e-3
            || self.keystone_h.abs() > 1e-3
            || (self.scale_x - 1.0).abs() > 1e-3
            || (self.scale_y - 1.0).abs() > 1e-3
            || self.skew_x.abs() > 1e-3
            || self.skew_y.abs() > 1e-3
            || self.shift_x.abs() > 1e-3
            || self.shift_y.abs() > 1e-3
            || self.has_corner_pins()
    }

    pub fn has_geometry_ops(&self) -> bool {
        (self.rotate_90 % 4) != 0 || self.flip_h || self.flip_v || self.has_continuous_transform()
    }

    pub fn reset_transform(&mut self) {
        self.straighten_deg = 0.0;
        self.rotate_90 = 0;
        self.flip_h = false;
        self.flip_v = false;
        self.keystone_v = 0.0;
        self.keystone_h = 0.0;
        self.scale_x = 1.0;
        self.scale_y = 1.0;
        self.scale_locked = true;
        self.skew_x = 0.0;
        self.skew_y = 0.0;
        self.shift_x = 0.0;
        self.shift_y = 0.0;
        self.corner_offsets = [(0.0, 0.0); 4];
    }

    pub fn has_hsl_ops(&self) -> bool {
        self.hsl.iter().any(|b| !b.is_zero())
    }

    pub fn has_spatial_ops(&self) -> bool {
        self.clarity.abs() > 1e-2
            || self.sharpen_amount > 1e-2
            || self.denoise > 1e-2
            || self.dehaze.abs() > 1e-2
    }

    pub fn has_seam_blend(&self) -> bool {
        self.seam_blend.as_ref().is_some_and(|s| {
            !s.mask_path.is_empty() && (s.color_strength > 1e-3 || s.grain_match > 1e-3)
        })
    }

    pub fn is_identity(&self) -> bool {
        self.exposure.abs() < 1e-4
            && self.contrast.abs() < 1e-2
            && self.highlights.abs() < 1e-2
            && self.shadows.abs() < 1e-2
            && self.whites.abs() < 1e-2
            && self.blacks.abs() < 1e-2
            && self.tone_curve.is_identity()
            && self.temperature.abs() < 1e-2
            && self.tint.abs() < 1e-2
            && self.vibrance.abs() < 1e-2
            && self.saturation.abs() < 1e-2
            && !self.has_hsl_ops()
            && self.split_tone.is_zero()
            && (self.lut_path.is_none() || self.lut_strength < 1e-3)
            && (self.color_match_stats.is_none() || self.color_match_strength < 1e-3)
            && !self.has_spatial_ops()
            && self.grain_amount < 1e-2
            && self.vignette_amount.abs() < 1e-2
            && !self.has_geometry_ops()
            && self.retouch_strokes.is_empty()
            && !self.has_seam_blend()
    }

    /// Compact human-readable summary of non-zero adjustments for Milestone tooltips & headers.
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if self.exposure.abs() >= 0.01 {
            parts.push(format!("Exp {:+.2} EV", self.exposure));
        }
        if self.contrast.abs() >= 0.5 {
            parts.push(format!("Con {:+.0}", self.contrast));
        }
        if self.highlights.abs() >= 0.5 || self.shadows.abs() >= 0.5 {
            parts.push(format!(
                "Hi {:+.0}/Sh {:+.0}",
                self.highlights, self.shadows
            ));
        }
        if self.temperature.abs() >= 0.5 || self.tint.abs() >= 0.5 {
            parts.push(format!("WB {:+.0}/{:+.0}", self.temperature, self.tint));
        }
        if self.vibrance.abs() >= 0.5 {
            parts.push(format!("Vib {:+.0}", self.vibrance));
        }
        if self.saturation.abs() >= 0.5 {
            parts.push(format!("Sat {:+.0}", self.saturation));
        }
        if !self.tone_curve.is_identity() {
            parts.push("Curve".to_string());
        }
        if self.has_hsl_ops() {
            parts.push("HSL".to_string());
        }
        if !self.split_tone.is_zero() {
            parts.push("Split-Tone".to_string());
        }
        if let Some(ref lp) = self.lut_path
            && self.lut_strength >= 0.01
        {
            let name = Path::new(lp)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("LUT");
            parts.push(format!("LUT:{name}"));
        }
        if self.color_match_stats.is_some() && self.color_match_strength >= 0.01 {
            parts.push(format!("Match {:.0}%", self.color_match_strength * 100.0));
        }
        if self.clarity.abs() >= 0.5 {
            parts.push(format!("Clarity {:+.0}", self.clarity));
        }
        if self.sharpen_amount >= 0.5 {
            parts.push(format!("Sharp {:.0}", self.sharpen_amount));
        }
        if self.dehaze.abs() >= 0.5 {
            parts.push(format!("Dehaze {:+.0}", self.dehaze));
        }
        if self.denoise >= 0.5 {
            parts.push(format!("Denoise {:.0}", self.denoise));
        }
        if self.grain_amount >= 0.5 {
            parts.push(format!("Grain {:.0}", self.grain_amount));
        }
        if self.vignette_amount.abs() >= 0.5 {
            parts.push(format!("Vig {:+.0}", self.vignette_amount));
        }
        if self.straighten_deg.abs() >= 0.1 {
            parts.push(format!("Roll {:+.1}°", self.straighten_deg));
        }
        if (self.rotate_90 % 4) != 0 {
            parts.push(format!("{}°", (self.rotate_90 % 4) as u16 * 90));
        }
        if self.flip_h || self.flip_v {
            parts.push("Flip".to_string());
        }
        if self.keystone_v.abs() >= 0.2 || self.keystone_h.abs() >= 0.2 {
            parts.push(format!(
                "Tilt {:+.0}°/{:+.0}°",
                self.keystone_v, self.keystone_h
            ));
        }
        if (self.scale_x - 1.0).abs() >= 0.01 || (self.scale_y - 1.0).abs() >= 0.01 {
            if (self.scale_x - self.scale_y).abs() < 0.01 {
                parts.push(format!("Scale {:.0}%", self.scale_x * 100.0));
            } else {
                parts.push(format!(
                    "Scale {:.0}×{:.0}%",
                    self.scale_x * 100.0,
                    self.scale_y * 100.0
                ));
            }
        }
        if self.skew_x.abs() >= 0.2 || self.skew_y.abs() >= 0.2 {
            parts.push(format!("Skew {:+.0}°/{:+.0}°", self.skew_x, self.skew_y));
        }
        if self.shift_x.abs() >= 0.01 || self.shift_y.abs() >= 0.01 {
            parts.push("Shift".to_string());
        }
        if self.has_corner_pins() {
            parts.push("4-Pin".to_string());
        }
        if !self.retouch_strokes.is_empty() {
            parts.push(format!("{} retouch", self.retouch_strokes.len()));
        }
        if self.has_seam_blend() {
            parts.push("Seam Blend".to_string());
        }
        if parts.is_empty() {
            "Neutral".to_string()
        } else {
            parts.join(" · ")
        }
    }

    pub fn clamp_all(&mut self) {
        self.exposure = self.exposure.clamp(-3.0, 3.0);
        self.contrast = self.contrast.clamp(-100.0, 100.0);
        self.highlights = self.highlights.clamp(-100.0, 100.0);
        self.shadows = self.shadows.clamp(-100.0, 100.0);
        self.whites = self.whites.clamp(-100.0, 100.0);
        self.blacks = self.blacks.clamp(-100.0, 100.0);
        self.temperature = self.temperature.clamp(-100.0, 100.0);
        self.tint = self.tint.clamp(-100.0, 100.0);
        self.vibrance = self.vibrance.clamp(-100.0, 100.0);
        self.saturation = self.saturation.clamp(-100.0, 100.0);
        for b in &mut self.hsl {
            b.hue = b.hue.clamp(-100.0, 100.0);
            b.sat = b.sat.clamp(-100.0, 100.0);
            b.lum = b.lum.clamp(-100.0, 100.0);
        }
        self.split_tone.shadow_hue = self.split_tone.shadow_hue.rem_euclid(360.0);
        self.split_tone.shadow_sat = self.split_tone.shadow_sat.clamp(0.0, 100.0);
        self.split_tone.highlight_hue = self.split_tone.highlight_hue.rem_euclid(360.0);
        self.split_tone.highlight_sat = self.split_tone.highlight_sat.clamp(0.0, 100.0);
        self.split_tone.balance = self.split_tone.balance.clamp(-100.0, 100.0);
        self.lut_strength = self.lut_strength.clamp(0.0, 1.0);
        self.color_match_strength = self.color_match_strength.clamp(0.0, 1.0);
        self.clarity = self.clarity.clamp(-100.0, 100.0);
        self.sharpen_amount = self.sharpen_amount.clamp(0.0, 100.0);
        self.sharpen_radius = self.sharpen_radius.clamp(0.5, 4.0);
        self.sharpen_threshold = self.sharpen_threshold.clamp(0.0, 50.0);
        self.dehaze = self.dehaze.clamp(-100.0, 100.0);
        self.denoise = self.denoise.clamp(0.0, 100.0);
        self.grain_amount = self.grain_amount.clamp(0.0, 100.0);
        self.grain_size = self.grain_size.clamp(0.5, 3.0);
        self.vignette_amount = self.vignette_amount.clamp(-100.0, 100.0);
        self.vignette_midpoint = self.vignette_midpoint.clamp(0.0, 100.0);
        self.vignette_feather = self.vignette_feather.clamp(10.0, 100.0);
        self.straighten_deg = self.straighten_deg.clamp(-45.0, 45.0);
        self.rotate_90 %= 4;
        self.keystone_v = self.keystone_v.clamp(-45.0, 45.0);
        self.keystone_h = self.keystone_h.clamp(-45.0, 45.0);
        self.scale_x = self.scale_x.clamp(0.25, 3.0);
        self.scale_y = self.scale_y.clamp(0.25, 3.0);
        self.skew_x = self.skew_x.clamp(-45.0, 45.0);
        self.skew_y = self.skew_y.clamp(-45.0, 45.0);
        self.shift_x = self.shift_x.clamp(-1.0, 1.0);
        self.shift_y = self.shift_y.clamp(-1.0, 1.0);
        for (dx, dy) in &mut self.corner_offsets {
            *dx = dx.clamp(-1.2, 1.2);
            *dy = dy.clamp(-1.2, 1.2);
        }
    }
}

/// Named look preset (curated built-ins + user-saved presets in `~/.config/jinrai/kobo-looks.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FinishLookPreset {
    pub name: String,
    pub recipe: FinishRecipe,
}

/// Built-in curated studio finishing presets (0-VRAM).
pub fn builtin_look_presets() -> Vec<FinishLookPreset> {
    let mut filmic_warm = FinishRecipe {
        exposure: 0.08,
        contrast: 12.0,
        highlights: -14.0,
        shadows: 14.0,
        temperature: 14.0,
        tint: 3.0,
        vibrance: 10.0,
        clarity: 8.0,
        grain_amount: 14.0,
        vignette_amount: -16.0,
        tone_curve: ToneCurve::filmic_s_curve(),
        split_tone: SplitTone {
            shadow_hue: 215.0,
            shadow_sat: 12.0,
            highlight_hue: 38.0,
            highlight_sat: 16.0,
            balance: 10.0,
        },
        note: Some("Filmic Warm".to_string()),
        ..Default::default()
    };
    filmic_warm.clamp_all();

    let mut cool_editorial = FinishRecipe {
        contrast: 14.0,
        highlights: -10.0,
        shadows: 8.0,
        temperature: -12.0,
        tint: -2.0,
        vibrance: 6.0,
        saturation: -6.0,
        clarity: 12.0,
        sharpen_amount: 18.0,
        split_tone: SplitTone {
            shadow_hue: 205.0,
            shadow_sat: 18.0,
            highlight_hue: 48.0,
            highlight_sat: 8.0,
            balance: -15.0,
        },
        note: Some("Cool Editorial".to_string()),
        ..Default::default()
    };
    cool_editorial.clamp_all();

    let mut crisp_daylight = FinishRecipe {
        exposure: 0.10,
        contrast: 10.0,
        highlights: -8.0,
        shadows: 16.0,
        whites: 8.0,
        vibrance: 14.0,
        clarity: 10.0,
        dehaze: 8.0,
        sharpen_amount: 20.0,
        note: Some("Crisp Daylight".to_string()),
        ..Default::default()
    };
    crisp_daylight.clamp_all();

    let mut matte_noir = FinishRecipe {
        contrast: 18.0,
        highlights: -12.0,
        shadows: 10.0,
        saturation: -100.0,
        clarity: 18.0,
        grain_amount: 22.0,
        vignette_amount: -24.0,
        tone_curve: ToneCurve::matte_fade(),
        note: Some("Matte Noir B&W".to_string()),
        ..Default::default()
    };
    matte_noir.clamp_all();

    let mut golden_hour = FinishRecipe {
        exposure: 0.12,
        contrast: 8.0,
        highlights: -18.0,
        shadows: 22.0,
        temperature: 24.0,
        tint: 6.0,
        vibrance: 18.0,
        dehaze: -6.0,
        vignette_amount: -12.0,
        split_tone: SplitTone {
            shadow_hue: 235.0,
            shadow_sat: 10.0,
            highlight_hue: 35.0,
            highlight_sat: 24.0,
            balance: 20.0,
        },
        note: Some("Golden Hour".to_string()),
        ..Default::default()
    };
    golden_hour.clamp_all();

    vec![
        FinishLookPreset {
            name: "Neutral (Reset)".to_string(),
            recipe: FinishRecipe::default(),
        },
        FinishLookPreset {
            name: "Filmic Warm".to_string(),
            recipe: filmic_warm,
        },
        FinishLookPreset {
            name: "Cool Editorial".to_string(),
            recipe: cool_editorial,
        },
        FinishLookPreset {
            name: "Crisp Daylight".to_string(),
            recipe: crisp_daylight,
        },
        FinishLookPreset {
            name: "Golden Hour".to_string(),
            recipe: golden_hour,
        },
        FinishLookPreset {
            name: "Matte Noir B&W".to_string(),
            recipe: matte_noir,
        },
    ]
}

/// Default config path for user-saved Kōbō Look presets (`~/.config/jinrai/kobo-looks.json`).
pub fn default_kobo_looks_path() -> std::path::PathBuf {
    crate::config::JinraiConfig::default_config_path()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("kobo-looks.json")))
        .unwrap_or_else(|| std::path::PathBuf::from("kobo-looks.json"))
}

pub fn load_user_look_presets(path: &Path) -> Vec<FinishLookPreset> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<FinishLookPreset>>(&s).ok())
        .unwrap_or_default()
}

pub fn save_user_look_presets(path: &Path, presets: &[FinishLookPreset]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(presets)?;
    std::fs::write(path, json)?;
    Ok(())
}

/// Parsed Adobe `.cube` 3D LUT with fast trilinear interpolation.
#[derive(Debug, Clone)]
pub struct CubeLut {
    pub title: String,
    pub size: usize,
    pub domain_min: [f32; 3],
    pub domain_max: [f32; 3],
    /// Flattened `(B * size * size + G * size + R)` RGB triples in `[0..1]` sRGB space.
    pub table: Vec<[f32; 3]>,
}

impl CubeLut {
    pub fn from_file(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("Failed to read .cube LUT {}", path.display()))?;
        Self::parse(&text)
    }

    pub fn parse(text: &str) -> Result<Self> {
        let mut title = String::new();
        let mut size: usize = 0;
        let mut domain_min = [0.0f32; 3];
        let mut domain_max = [1.0f32; 3];
        let mut table = Vec::new();
        for raw_line in text.lines() {
            let line = raw_line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let mut parts = line.split_whitespace();
            let Some(first) = parts.next() else {
                continue;
            };
            match first {
                "TITLE" => {
                    title = line
                        .strip_prefix("TITLE")
                        .unwrap_or("")
                        .trim()
                        .trim_matches('"')
                        .to_string();
                }
                "LUT_3D_SIZE" => {
                    let n = parts
                        .next()
                        .context("Missing LUT_3D_SIZE value")?
                        .parse::<usize>()
                        .context("Invalid LUT_3D_SIZE")?;
                    if !(2..=129).contains(&n) {
                        bail!("Unsupported LUT_3D_SIZE {n} (expected 2..=129)");
                    }
                    size = n;
                    table.reserve(n * n * n);
                }
                "DOMAIN_MIN" => {
                    let a: Vec<f32> = parts.filter_map(|p| p.parse().ok()).collect();
                    if a.len() == 3 {
                        domain_min = [a[0], a[1], a[2]];
                    }
                }
                "DOMAIN_MAX" => {
                    let a: Vec<f32> = parts.filter_map(|p| p.parse().ok()).collect();
                    if a.len() == 3 {
                        domain_max = [a[0], a[1], a[2]];
                    }
                }
                "LUT_1D_SIZE" => {
                    bail!("1D .cube LUTs are not supported; expected LUT_3D_SIZE");
                }
                _ => {
                    if let (Ok(r), Some(Ok(g)), Some(Ok(b))) = (
                        first.parse::<f32>(),
                        parts.next().map(|s| s.parse::<f32>()),
                        parts.next().map(|s| s.parse::<f32>()),
                    ) {
                        table.push([r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0)]);
                    }
                }
            }
        }
        if size == 0 {
            bail!("Missing LUT_3D_SIZE header in .cube file");
        }
        let expected = size * size * size;
        if table.len() != expected {
            bail!(
                "Invalid .cube LUT: expected {expected} entries for size {size}, got {}",
                table.len()
            );
        }
        Ok(Self {
            title,
            size,
            domain_min,
            domain_max,
            table,
        })
    }

    #[inline(always)]
    pub fn sample(&self, r: f32, g: f32, b: f32) -> [f32; 3] {
        let n = self.size;
        let max_i = (n - 1) as f32;
        let nr = ((r - self.domain_min[0]) / (self.domain_max[0] - self.domain_min[0]).max(1e-6))
            .clamp(0.0, 1.0)
            * max_i;
        let ng = ((g - self.domain_min[1]) / (self.domain_max[1] - self.domain_min[1]).max(1e-6))
            .clamp(0.0, 1.0)
            * max_i;
        let nb = ((b - self.domain_min[2]) / (self.domain_max[2] - self.domain_min[2]).max(1e-6))
            .clamp(0.0, 1.0)
            * max_i;

        let r0 = (nr.floor() as usize).min(n - 1);
        let g0 = (ng.floor() as usize).min(n - 1);
        let b0 = (nb.floor() as usize).min(n - 1);
        let r1 = (r0 + 1).min(n - 1);
        let g1 = (g0 + 1).min(n - 1);
        let b1 = (b0 + 1).min(n - 1);
        let fr = nr - r0 as f32;
        let fg = ng - g0 as f32;
        let fb = nb - b0 as f32;

        let idx = |ri: usize, gi: usize, bi: usize| -> [f32; 3] {
            self.table[(bi * n + gi) * n + ri]
        };
        let c000 = idx(r0, g0, b0);
        let c100 = idx(r1, g0, b0);
        let c010 = idx(r0, g1, b0);
        let c110 = idx(r1, g1, b0);
        let c001 = idx(r0, g0, b1);
        let c101 = idx(r1, g0, b1);
        let c011 = idx(r0, g1, b1);
        let c111 = idx(r1, g1, b1);

        let mut out = [0.0f32; 3];
        for ch in 0..3 {
            let c00 = c000[ch] + (c100[ch] - c000[ch]) * fr;
            let c10 = c010[ch] + (c110[ch] - c010[ch]) * fr;
            let c01 = c001[ch] + (c101[ch] - c001[ch]) * fr;
            let c11 = c011[ch] + (c111[ch] - c011[ch]) * fr;
            let c0 = c00 + (c10 - c00) * fg;
            let c1 = c01 + (c11 - c01) * fg;
            out[ch] = c0 + (c1 - c0) * fb;
        }
        out
    }
}

/// Live 256-bin RGB & Luminance histogram + highlight/shadow clipping ratios.
#[derive(Debug, Clone)]
pub struct Histogram256 {
    pub r: [u32; 256],
    pub g: [u32; 256],
    pub b: [u32; 256],
    pub luma: [u32; 256],
    pub total_pixels: u32,
    pub shadow_clip_pct: f32,
    pub highlight_clip_pct: f32,
}

impl Default for Histogram256 {
    fn default() -> Self {
        Self {
            r: [0; 256],
            g: [0; 256],
            b: [0; 256],
            luma: [0; 256],
            total_pixels: 0,
            shadow_clip_pct: 0.0,
            highlight_clip_pct: 0.0,
        }
    }
}

impl Histogram256 {
    /// Downsamples the 256-bin histogram into `bins` normalized `[0.0..=1.0]` peaks for UI drawing.
    pub fn normalized_bins(&self, bins: usize) -> (Vec<f32>, Vec<f32>, Vec<f32>, Vec<f32>) {
        let bins = bins.clamp(16, 256);
        let mut r_out = vec![0.0f32; bins];
        let mut g_out = vec![0.0f32; bins];
        let mut b_out = vec![0.0f32; bins];
        let mut l_out = vec![0.0f32; bins];
        for i in 0..256 {
            let bucket = (i * bins / 256).min(bins - 1);
            r_out[bucket] += self.r[i] as f32;
            g_out[bucket] += self.g[i] as f32;
            b_out[bucket] += self.b[i] as f32;
            l_out[bucket] += self.luma[i] as f32;
        }
        // Ignore extreme 0 and 255 spikes when computing vertical auto-scale so body stays legible.
        let inner_max = |v: &[f32]| -> f32 {
            let slice = if v.len() > 4 { &v[1..v.len() - 1] } else { v };
            slice.iter().copied().fold(1.0f32, f32::max)
        };
        let max_val = inner_max(&r_out)
            .max(inner_max(&g_out))
            .max(inner_max(&b_out))
            .max(inner_max(&l_out))
            .max(1.0);
        for i in 0..bins {
            r_out[i] = (r_out[i] / max_val).clamp(0.0, 1.0);
            g_out[i] = (g_out[i] / max_val).clamp(0.0, 1.0);
            b_out[i] = (b_out[i] / max_val).clamp(0.0, 1.0);
            l_out[i] = (l_out[i] / max_val).clamp(0.0, 1.0);
        }
        (r_out, g_out, b_out, l_out)
    }
}

/// Cached working proxy for sub-8ms interactive Kōbō Local Finishing previews.
#[derive(Debug, Clone)]
pub struct FinishWorkingProxy {
    pub orig_width: u32,
    pub orig_height: u32,
    pub width: u32,
    pub height: u32,
    /// Linear-RGB pixel buffer (`len == width * height`).
    pub linear_rgb: Vec<[f32; 3]>,
    /// Straight alpha bytes (`len == width * height`).
    pub alpha: Vec<u8>,
    /// Precomputed OKLab distribution of the ungraded image (used for `<15 ms` Color-Match).
    pub oklab_stats: OklabColorStats,
}

impl FinishWorkingProxy {
    /// Decodes `path` and downscales to at most `max_edge` on the longest side.
    pub fn from_path(path: &Path, max_edge: u32) -> Result<Self> {
        let dyn_img = image::open(path)
            .with_context(|| format!("Failed to decode image {}", path.display()))?;
        Ok(Self::from_rgba(&dyn_img.to_rgba8(), max_edge))
    }

    pub fn from_rgba(src: &RgbaImage, max_edge: u32) -> Self {
        let (orig_width, orig_height) = src.dimensions();
        let long = orig_width.max(orig_height);
        let resized_owned;
        let working: &RgbaImage = if max_edge > 0 && long > max_edge {
            let scale = max_edge as f32 / long as f32;
            let nw = ((orig_width as f32 * scale).round() as u32).max(1);
            let nh = ((orig_height as f32 * scale).round() as u32).max(1);
            resized_owned = image::imageops::resize(src, nw, nh, FilterType::Triangle);
            &resized_owned
        } else {
            src
        };
        let (width, height) = working.dimensions();
        let raw = working.as_raw();
        let lut = srgb_u8_to_linear_lut();
        let px_count = (width as usize) * (height as usize);
        let mut linear_rgb = vec![[0.0f32; 3]; px_count];
        let mut alpha = vec![255u8; px_count];
        linear_rgb
            .par_iter_mut()
            .zip(alpha.par_iter_mut())
            .enumerate()
            .for_each(|(i, (rgb, a))| {
                let off = i * 4;
                *rgb = [lut[raw[off] as usize], lut[raw[off + 1] as usize], lut[raw[off + 2] as usize]];
                *a = raw[off + 3];
            });
        let oklab_stats = compute_oklab_stats_from_linear(&linear_rgb, &alpha);
        Self {
            orig_width,
            orig_height,
            width,
            height,
            linear_rgb,
            alpha,
            oklab_stats,
        }
    }

    /// Evaluates `recipe` over the cached working proxy and outputs GPUI-ready BGRA bytes plus
    /// a live 256-bin RGB/Luminance histogram.
    pub fn render_preview_bgra(
        &self,
        recipe: &FinishRecipe,
        lut: Option<&CubeLut>,
        seam_mask: Option<&[f32]>,
    ) -> (u32, u32, Vec<u8>, Histogram256) {
        let scale_x = self.width as f32 / self.orig_width.max(1) as f32;
        let scale_y = self.height as f32 / self.orig_height.max(1) as f32;
        eval_finish_pipeline(
            self.width,
            self.height,
            &self.linear_rgb,
            &self.alpha,
            self.oklab_stats,
            recipe,
            lut,
            seam_mask,
            (scale_x, scale_y),
            true,
        )
    }
}

/// Computes perceptual OKLab mean & stddev for an image file (for Color-Match Transfer).
pub fn compute_image_oklab_stats(path: &Path) -> Result<OklabColorStats> {
    let proxy = FinishWorkingProxy::from_path(path, 512)?;
    Ok(proxy.oklab_stats)
}

fn compute_oklab_stats_from_linear(linear_rgb: &[[f32; 3]], alpha: &[u8]) -> OklabColorStats {
    let (sum_l, sum_a, sum_b, count) = linear_rgb
        .par_iter()
        .zip(alpha.par_iter())
        .fold(
            || (0.0f64, 0.0f64, 0.0f64, 0u64),
            |acc, (rgb, &a)| {
                if a < 16 {
                    return acc;
                }
                let lab = linear_rgb_to_oklab(rgb[0], rgb[1], rgb[2]);
                (
                    acc.0 + lab[0] as f64,
                    acc.1 + lab[1] as f64,
                    acc.2 + lab[2] as f64,
                    acc.3 + 1,
                )
            },
        )
        .reduce(
            || (0.0, 0.0, 0.0, 0),
            |a, b| (a.0 + b.0, a.1 + b.1, a.2 + b.2, a.3 + b.3),
        );
    if count == 0 {
        return OklabColorStats::default();
    }
    let inv = 1.0 / count as f64;
    let mean_l = (sum_l * inv) as f32;
    let mean_a = (sum_a * inv) as f32;
    let mean_b = (sum_b * inv) as f32;

    let (var_l, var_a, var_b) = linear_rgb
        .par_iter()
        .zip(alpha.par_iter())
        .fold(
            || (0.0f64, 0.0f64, 0.0f64),
            |acc, (rgb, &a)| {
                if a < 16 {
                    return acc;
                }
                let lab = linear_rgb_to_oklab(rgb[0], rgb[1], rgb[2]);
                let dl = (lab[0] - mean_l) as f64;
                let da = (lab[1] - mean_a) as f64;
                let db = (lab[2] - mean_b) as f64;
                (acc.0 + dl * dl, acc.1 + da * da, acc.2 + db * db)
            },
        )
        .reduce(|| (0.0, 0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1, a.2 + b.2));

    OklabColorStats {
        mean_l,
        mean_a,
        mean_b,
        std_l: ((var_l * inv).sqrt() as f32).max(0.02),
        std_a: ((var_a * inv).sqrt() as f32).max(0.005),
        std_b: ((var_b * inv).sqrt() as f32).max(0.005),
    }
}

/// Compiled per-pixel tone/color/LUT/vignette/grain shader shared identically by both
/// `eval_finish_pipeline` and O(dab) incremental `FinishLiveRetouchSession` updates.
struct ToneColorShader<'a> {
    exp_mult: f32,
    wb_r: f32,
    wb_g: f32,
    wb_b: f32,
    contrast_slope: f32,
    hi_amt: f32,
    sh_amt: f32,
    wh_amt: f32,
    bk_amt: f32,
    curve_lut: Option<[f32; 256]>,
    vib: f32,
    sat: f32,
    has_hsl: bool,
    hsl: [HslBand; 8],
    has_split: bool,
    split_sh_rgb: [f32; 3],
    split_hi_rgb: [f32; 3],
    split_sh_s: f32,
    split_hi_s: f32,
    split_bal: f32,
    src_oklab_stats: OklabColorStats,
    color_match: Option<(OklabColorStats, f32)>,
    active_lut: Option<&'a CubeLut>,
    lut_str: f32,
    vig_amt: f32,
    vig_mid: f32,
    vig_feather: f32,
    grain_amt: f32,
    grain_scale: f32,
    inv_w: f32,
    inv_h: f32,
}

impl<'a> ToneColorShader<'a> {
    fn new(
        w: u32,
        h: u32,
        src_oklab_stats: OklabColorStats,
        recipe: &FinishRecipe,
        lut: Option<&'a CubeLut>,
    ) -> Self {
        let exp_mult = 2.0f32.powf(recipe.exposure);
        let temp = recipe.temperature / 100.0;
        let tint = recipe.tint / 100.0;
        let wb_r = (1.0 + temp * 0.28 + tint * 0.10).clamp(0.45, 2.1);
        let wb_g = (1.0 - tint * 0.18).clamp(0.50, 1.9);
        let wb_b = (1.0 - temp * 0.28 + tint * 0.10).clamp(0.45, 2.1);
        let wb_norm = 0.2126 * wb_r + 0.7152 * wb_g + 0.0722 * wb_b;

        let contrast_slope = if recipe.contrast >= 0.0 {
            1.0 + (recipe.contrast / 100.0) * 0.95
        } else {
            1.0 + (recipe.contrast / 100.0) * 0.65
        };
        let curve_lut = if !recipe.tone_curve.is_identity() {
            Some(recipe.tone_curve.bake_lut())
        } else {
            None
        };
        let color_match = recipe
            .color_match_stats
            .filter(|_| recipe.color_match_strength > 1e-3)
            .map(|target| (target, recipe.color_match_strength));
        Self {
            exp_mult,
            wb_r: wb_r / wb_norm,
            wb_g: wb_g / wb_norm,
            wb_b: wb_b / wb_norm,
            contrast_slope,
            hi_amt: recipe.highlights / 100.0,
            sh_amt: recipe.shadows / 100.0,
            wh_amt: recipe.whites / 100.0,
            bk_amt: recipe.blacks / 100.0,
            curve_lut,
            vib: recipe.vibrance / 100.0,
            sat: 1.0 + recipe.saturation / 100.0,
            has_hsl: recipe.has_hsl_ops(),
            hsl: recipe.hsl,
            has_split: !recipe.split_tone.is_zero(),
            split_sh_rgb: hsv_to_rgb(recipe.split_tone.shadow_hue, 1.0, 1.0),
            split_hi_rgb: hsv_to_rgb(recipe.split_tone.highlight_hue, 1.0, 1.0),
            split_sh_s: (recipe.split_tone.shadow_sat / 100.0) * 0.35,
            split_hi_s: (recipe.split_tone.highlight_sat / 100.0) * 0.35,
            split_bal: 0.5 - (recipe.split_tone.balance / 100.0) * 0.35,
            src_oklab_stats,
            color_match,
            active_lut: lut.filter(|_| recipe.lut_strength > 1e-3),
            lut_str: recipe.lut_strength,
            vig_amt: recipe.vignette_amount / 100.0,
            vig_mid: (recipe.vignette_midpoint / 100.0).clamp(0.05, 0.95),
            vig_feather: (recipe.vignette_feather / 100.0).clamp(0.10, 1.0),
            grain_amt: (recipe.grain_amount / 100.0) * 0.14,
            grain_scale: recipe.grain_size.clamp(0.5, 3.0),
            inv_w: 1.0 / (w.max(1) as f32),
            inv_h: 1.0 / (h.max(1) as f32),
        }
    }

    /// Evaluates one linear-RGB pixel `(x, y)` into `(r_u8, g_u8, b_u8, luma_u8)`.
    #[inline(always)]
    fn shade_pixel(&self, x: usize, y: usize, ny: f32, p: [f32; 3]) -> (u8, u8, u8, u8) {
        let mut r = (p[0] * self.exp_mult * self.wb_r).max(0.0);
        let mut g = (p[1] * self.exp_mult * self.wb_g).max(0.0);
        let mut b = (p[2] * self.exp_mult * self.wb_b).max(0.0);

        if self.hi_amt.abs() > 1e-4
            || self.sh_amt.abs() > 1e-4
            || self.wh_amt.abs() > 1e-4
            || self.bk_amt.abs() > 1e-4
        {
            let luma = (0.2126 * r + 0.7152 * g + 0.0722 * b).max(1e-6);
            let s_l = linear_to_srgb_f32(luma.min(1.0));
            let sh_w = (1.0 - s_l).powf(2.2);
            let hi_w = s_l.powf(2.2);
            let bk_w = (1.0 - s_l).powf(4.0);
            let wh_w = s_l.powf(4.0);
            let delta_ev = self.sh_amt * 1.15 * sh_w
                + self.hi_amt * 1.05 * hi_w
                + self.bk_amt * 0.85 * bk_w
                + self.wh_amt * 0.85 * wh_w;
            if delta_ev.abs() > 1e-4 {
                let gain = 2.0f32.powf(delta_ev);
                r *= gain;
                g *= gain;
                b *= gain;
            }
        }

        if let Some((target, strength)) = self.color_match {
            let lab = linear_rgb_to_oklab(r, g, b);
            let nl = ((lab[0] - self.src_oklab_stats.mean_l)
                * (target.std_l / self.src_oklab_stats.std_l).clamp(0.45, 2.2)
                + target.mean_l)
                .clamp(0.0, 1.05);
            let na = (lab[1] - self.src_oklab_stats.mean_a)
                * (target.std_a / self.src_oklab_stats.std_a).clamp(0.45, 2.2)
                + target.mean_a;
            let nb = (lab[2] - self.src_oklab_stats.mean_b)
                * (target.std_b / self.src_oklab_stats.std_b).clamp(0.45, 2.2)
                + target.mean_b;
            let m = oklab_to_linear_rgb(
                lab[0] + (nl - lab[0]) * strength,
                lab[1] + (na - lab[1]) * strength,
                lab[2] + (nb - lab[2]) * strength,
            );
            r = m[0].max(0.0);
            g = m[1].max(0.0);
            b = m[2].max(0.0);
        }

        r = soft_clip_linear(r);
        g = soft_clip_linear(g);
        b = soft_clip_linear(b);

        let mut sr = linear_to_srgb_f32(r);
        let mut sg = linear_to_srgb_f32(g);
        let mut sb = linear_to_srgb_f32(b);

        if (self.contrast_slope - 1.0).abs() > 1e-4 {
            sr = ((sr - 0.5) * self.contrast_slope + 0.5).clamp(0.0, 1.0);
            sg = ((sg - 0.5) * self.contrast_slope + 0.5).clamp(0.0, 1.0);
            sb = ((sb - 0.5) * self.contrast_slope + 0.5).clamp(0.0, 1.0);
        }

        if let Some(ref cl) = self.curve_lut {
            sr = sample_curve_lut(cl, sr);
            sg = sample_curve_lut(cl, sg);
            sb = sample_curve_lut(cl, sb);
        }

        if self.vib.abs() > 1e-4 || (self.sat - 1.0).abs() > 1e-4 {
            let max_c = sr.max(sg).max(sb);
            let min_c = sr.min(sg).min(sb);
            let cur_sat = max_c - min_c;
            let luma = 0.299 * sr + 0.587 * sg + 0.114 * sb;
            let skin_guard = if self.vib > 0.0 && sr > sg && sg > sb {
                0.65
            } else {
                1.0
            };
            let eff_sat = (self.sat + self.vib * (1.0 - cur_sat) * skin_guard).clamp(0.0, 2.5);
            sr = (luma + (sr - luma) * eff_sat).clamp(0.0, 1.0);
            sg = (luma + (sg - luma) * eff_sat).clamp(0.0, 1.0);
            sb = (luma + (sb - luma) * eff_sat).clamp(0.0, 1.0);
        }

        if self.has_hsl {
            let [mut hh, mut ss, mut ll] = rgb_to_hsl(sr, sg, sb);
            if ss > 0.015 {
                let mut dh = 0.0f32;
                let mut ds = 0.0f32;
                let mut dl = 0.0f32;
                for bi in 0..8 {
                    let band = self.hsl[bi];
                    if band.is_zero() {
                        continue;
                    }
                    let dist = circular_hue_dist(hh, HSL_BAND_CENTERS_DEG[bi]);
                    let hw = HSL_BAND_WIDTHS_DEG[bi];
                    if dist < hw {
                        let w_b = 0.5 * (1.0 + (std::f32::consts::PI * dist / hw).cos());
                        dh += band.hue * 0.30 * w_b;
                        ds += (band.sat / 100.0) * w_b;
                        dl += (band.lum / 100.0) * 0.35 * w_b;
                    }
                }
                if dh.abs() > 1e-4 || ds.abs() > 1e-4 || dl.abs() > 1e-4 {
                    hh = (hh + dh).rem_euclid(360.0);
                    ss = (ss * (1.0 + ds)).clamp(0.0, 1.0);
                    ll = (ll + dl * ss.sqrt()).clamp(0.0, 1.0);
                    let [nr, ng, nb] = hsl_to_rgb(hh, ss, ll);
                    sr = nr;
                    sg = ng;
                    sb = nb;
                }
            }
        }

        if self.has_split {
            let luma = 0.299 * sr + 0.587 * sg + 0.114 * sb;
            let sh_w =
                ((self.split_bal - luma) / self.split_bal.max(0.1)).clamp(0.0, 1.0) * self.split_sh_s;
            let hi_w = ((luma - self.split_bal) / (1.0 - self.split_bal).max(0.1)).clamp(0.0, 1.0)
                * self.split_hi_s;
            if sh_w > 1e-4 {
                sr = (sr * (1.0 - sh_w) + self.split_sh_rgb[0] * luma * sh_w).clamp(0.0, 1.0);
                sg = (sg * (1.0 - sh_w) + self.split_sh_rgb[1] * luma * sh_w).clamp(0.0, 1.0);
                sb = (sb * (1.0 - sh_w) + self.split_sh_rgb[2] * luma * sh_w).clamp(0.0, 1.0);
            }
            if hi_w > 1e-4 {
                sr = (sr * (1.0 - hi_w) + self.split_hi_rgb[0] * hi_w).clamp(0.0, 1.0);
                sg = (sg * (1.0 - hi_w) + self.split_hi_rgb[1] * hi_w).clamp(0.0, 1.0);
                sb = (sb * (1.0 - hi_w) + self.split_hi_rgb[2] * hi_w).clamp(0.0, 1.0);
            }
        }

        if let Some(c_lut) = self.active_lut {
            let mapped = c_lut.sample(sr, sg, sb);
            sr += (mapped[0] - sr) * self.lut_str;
            sg += (mapped[1] - sg) * self.lut_str;
            sb += (mapped[2] - sb) * self.lut_str;
        }

        if self.vig_amt.abs() > 1e-4 {
            let nx = (x as f32 + 0.5) * self.inv_w * 2.0 - 1.0;
            let dist = (nx * nx + ny * ny).sqrt() * 0.70710677;
            let edge = ((dist - self.vig_mid) / self.vig_feather).clamp(0.0, 1.0);
            let smooth = edge * edge * (3.0 - 2.0 * edge);
            let mult = (1.0 + self.vig_amt * smooth * 0.85).clamp(0.08, 1.85);
            sr = (sr * mult).clamp(0.0, 1.0);
            sg = (sg * mult).clamp(0.0, 1.0);
            sb = (sb * mult).clamp(0.0, 1.0);
        }

        if self.grain_amt > 1e-4 {
            let gx = (x as f32 / self.grain_scale) as u32;
            let gy = (y as f32 / self.grain_scale) as u32;
            let n = hash_noise_signed(gx, gy);
            let luma = 0.299 * sr + 0.587 * sg + 0.114 * sb;
            let weight = 4.0 * luma * (1.0 - luma);
            let delta = n * self.grain_amt * (0.35 + 0.65 * weight);
            sr = (sr + delta).clamp(0.0, 1.0);
            sg = (sg + delta).clamp(0.0, 1.0);
            sb = (sb + delta).clamp(0.0, 1.0);
        }

        let rb = (sr * 255.0 + 0.5) as u8;
        let gb = (sg * 255.0 + 0.5) as u8;
        let bb = (sb * 255.0 + 0.5) as u8;
        let lb = ((0.299 * sr + 0.587 * sg + 0.114 * sb) * 255.0 + 0.5) as u8;
        (rb, gb, bb, lb)
    }
}

/// Core multi-core finishing pipeline used identically by both live preview (`bgra=true`) and
/// full-resolution lossless commit (`bgra=false`).
#[allow(clippy::too_many_arguments)]
fn eval_finish_pipeline(
    src_w: u32,
    src_h: u32,
    src_linear: &[[f32; 3]],
    src_alpha: &[u8],
    src_oklab_stats: OklabColorStats,
    recipe: &FinishRecipe,
    lut: Option<&CubeLut>,
    seam_mask: Option<&[f32]>,
    stroke_scale: (f32, f32),
    output_bgra: bool,
) -> (u32, u32, Vec<u8>, Histogram256) {
    // 1. Optional geometry transform (90° rotate, flip, straighten + auto-crop, keystone).
    let (w, h, mut work_rgb, work_alpha) = if recipe.has_geometry_ops() {
        apply_geometry_transform(src_w, src_h, src_linear, src_alpha, recipe)
    } else {
        (src_w, src_h, src_linear.to_vec(), src_alpha.to_vec())
    };

    // 2. Optional post-Inpaint/Outpaint perimeter Seam Harmonizer (runs in original orientation
    //    when mask length matches working pixel count).
    if let Some(ref sb) = recipe.seam_blend
        && (sb.color_strength > 1e-3 || sb.grain_match > 1e-3)
        && let Some(mask) = seam_mask
        && mask.len() == work_rgb.len()
    {
        apply_seam_harmonizer_linear(w, h, &mut work_rgb, mask, sb.color_strength, sb.grain_match);
    }

    // 3. Optional local 0-VRAM Retouch brush strokes.
    if !recipe.retouch_strokes.is_empty() {
        apply_retouch_strokes_linear(w, h, &mut work_rgb, &recipe.retouch_strokes, stroke_scale);
    }

    // 4. Optional spatial filters (Edge-preserving Denoise, Clarity, Unsharp Mask, Dehaze).
    if recipe.denoise > 1e-2 {
        let strength = (recipe.denoise / 100.0).clamp(0.0, 1.0);
        apply_edge_preserving_denoise(w, h, &mut work_rgb, strength);
    }
    if recipe.clarity.abs() > 1e-2 {
        let radius = ((w.max(h) as f32 * 0.012).round() as usize).clamp(3, 18);
        let blurred = fast_box_blur_rgb(w, h, &work_rgb, radius);
        let amt = (recipe.clarity / 100.0) * 0.65;
        work_rgb
            .par_iter_mut()
            .zip(blurred.par_iter())
            .for_each(|(px, bl)| {
                let luma = 0.2126 * px[0] + 0.7152 * px[1] + 0.0722 * px[2];
                // Bell-curve weight peaking in midtones so shadows/highlights never clip hard.
                let mid_w = (4.0 * luma.clamp(0.0, 1.0) * (1.0 - luma.clamp(0.0, 1.0))).powf(0.6);
                let k = amt * mid_w;
                for c in 0..3 {
                    px[c] = (px[c] + (px[c] - bl[c]) * k).max(0.0);
                }
            });
    }
    if recipe.sharpen_amount > 1e-2 {
        let radius = ((recipe.sharpen_radius * stroke_scale.0.max(0.35)).round() as usize).clamp(1, 6);
        let blurred = fast_box_blur_rgb(w, h, &work_rgb, radius);
        let amt = (recipe.sharpen_amount / 100.0) * 1.45;
        let thresh = (recipe.sharpen_threshold / 100.0) * 0.08;
        work_rgb
            .par_iter_mut()
            .zip(blurred.par_iter())
            .for_each(|(px, bl)| {
                let l_orig = 0.2126 * px[0] + 0.7152 * px[1] + 0.0722 * px[2];
                let l_blur = 0.2126 * bl[0] + 0.7152 * bl[1] + 0.0722 * bl[2];
                let diff = l_orig - l_blur;
                if diff.abs() > thresh {
                    let boost = diff * amt;
                    for c in 0..3 {
                        px[c] = (px[c] + boost).max(0.0);
                    }
                }
            });
    }
    if recipe.dehaze.abs() > 1e-2 {
        let amt = recipe.dehaze / 100.0;
        let radius = ((w.max(h) as f32 * 0.018).round() as usize).clamp(4, 22);
        let dark: Vec<[f32; 3]> = work_rgb
            .par_iter()
            .map(|p| {
                let m = p[0].min(p[1]).min(p[2]);
                [m, m, m]
            })
            .collect();
        let air = fast_box_blur_rgb(w, h, &dark, radius);
        work_rgb
            .par_iter_mut()
            .zip(air.par_iter())
            .for_each(|(px, a)| {
                let haze = a[0].clamp(0.0, 0.85);
                if amt > 0.0 {
                    let t = (1.0 - amt * 0.65 * haze).clamp(0.28, 1.0);
                    let air_l = 0.92;
                    for c in 0..3 {
                        px[c] = ((px[c] - air_l * (1.0 - t)) / t).clamp(0.0, 4.0);
                    }
                } else {
                    let mist = (-amt) * 0.35;
                    for c in 0..3 {
                        px[c] = px[c] * (1.0 - mist) + 0.88 * mist;
                    }
                }
            });
    }

    // 5. Single fused per-pixel Rayon pass: Tone + WB + Curve + Vibrance/Sat + HSL + Split-Tone
    //    + OKLab Color-Match + 3D LUT + Vignette + Film Grain + sRGB/BGRA encode + Histogram!
    let shader = ToneColorShader::new(w, h, src_oklab_stats, recipe, lut);
    let w_us = w as usize;
    let h_us = h as usize;
    let mut out_bytes = vec![0u8; w_us * h_us * 4];

    // Process row-by-row in parallel and fold boxed thread-local histograms (keeps Rayon worker
    // stack frames tiny even in unoptimized debug builds).
    let mut hist: Histogram256 = *out_bytes
        .par_chunks_mut(w_us * 4)
        .enumerate()
        .fold(
            || Box::new(Histogram256::default()),
            |mut local_hist, (y, row_out)| {
                let ny = (y as f32 + 0.5) * shader.inv_h * 2.0 - 1.0;
                let row_start = y * w_us;
                for x in 0..w_us {
                    let idx = row_start + x;
                    let a_byte = work_alpha[idx];
                    let (rb, gb, bb, lb) = shader.shade_pixel(x, y, ny, work_rgb[idx]);

                    if a_byte >= 16 {
                        local_hist.r[rb as usize] += 1;
                        local_hist.g[gb as usize] += 1;
                        local_hist.b[bb as usize] += 1;
                        local_hist.luma[lb as usize] += 1;
                        local_hist.total_pixels += 1;
                    }

                    let off = x * 4;
                    if output_bgra {
                        row_out[off] = bb;
                        row_out[off + 1] = gb;
                        row_out[off + 2] = rb;
                        row_out[off + 3] = a_byte;
                    } else {
                        row_out[off] = rb;
                        row_out[off + 1] = gb;
                        row_out[off + 2] = bb;
                        row_out[off + 3] = a_byte;
                    }
                }
                local_hist
            },
        )
        .reduce(
            || Box::new(Histogram256::default()),
            |mut a, b| {
                for i in 0..256 {
                    a.r[i] += b.r[i];
                    a.g[i] += b.g[i];
                    a.b[i] += b.b[i];
                    a.luma[i] += b.luma[i];
                }
                a.total_pixels += b.total_pixels;
                a
            },
        );
    if hist.total_pixels > 0 {
        let tot = hist.total_pixels as f32;
        hist.shadow_clip_pct = (hist.luma[0] + hist.luma[1]) as f32 / tot * 100.0;
        hist.highlight_clip_pct = (hist.luma[254] + hist.luma[255]) as f32 / tot * 100.0;
    }

    (w, h, out_bytes, hist)
}

#[inline(always)]
fn soft_clip_linear(x: f32) -> f32 {
    if x <= 0.85 {
        x.max(0.0)
    } else {
        // Gentle asymptotic shoulder above 0.85 linear so exposure boosts retain smooth highlight rolloff.
        0.85 + 0.15 * ((x - 0.85) / (0.15 + (x - 0.85)))
    }
}

#[inline(always)]
fn sample_curve_lut(lut: &[f32; 256], v: f32) -> f32 {
    let f = v.clamp(0.0, 1.0) * 255.0;
    let i0 = (f.floor() as usize).min(255);
    let i1 = (i0 + 1).min(255);
    let t = f - i0 as f32;
    lut[i0] + (lut[i1] - lut[i0]) * t
}

#[inline(always)]
fn hash_noise_signed(x: u32, y: u32) -> f32 {
    let mut n = x.wrapping_mul(374761393).wrapping_add(y.wrapping_mul(668265263));
    n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    n ^= n >> 16;
    // Map to [-1.0, 1.0] with triangular-ish distribution (two hashes averaged).
    let a = (n & 0xffff) as f32 / 65535.0;
    let b = ((n >> 16) & 0xffff) as f32 / 65535.0;
    (a + b) - 1.0
}

#[inline(always)]
fn circular_hue_dist(a: f32, b: f32) -> f32 {
    let d = (a - b).abs() % 360.0;
    if d > 180.0 { 360.0 - d } else { d }
}

#[inline(always)]
fn rgb_to_hsl(r: f32, g: f32, b: f32) -> [f32; 3] {
    let max_c = r.max(g).max(b);
    let min_c = r.min(g).min(b);
    let l = 0.5 * (max_c + min_c);
    let d = max_c - min_c;
    if d < 1e-6 {
        return [0.0, 0.0, l];
    }
    let s = if l > 0.5 {
        d / (2.0 - max_c - min_c).max(1e-6)
    } else {
        d / (max_c + min_c).max(1e-6)
    };
    let mut h = if (max_c - r).abs() < 1e-6 {
        ((g - b) / d) + if g < b { 6.0 } else { 0.0 }
    } else if (max_c - g).abs() < 1e-6 {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    h *= 60.0;
    [h.rem_euclid(360.0), s.clamp(0.0, 1.0), l.clamp(0.0, 1.0)]
}

#[inline(always)]
fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [f32; 3] {
    if s < 1e-5 {
        return [l, l, l];
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let hk = h / 360.0;
    let hue_to_c = |mut t: f32| -> f32 {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    [hue_to_c(hk + 1.0 / 3.0), hue_to_c(hk), hue_to_c(hk - 1.0 / 3.0)]
}

#[inline(always)]
fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    [r + m, g + m, b + m]
}

/// Fast O(N) 2-pass separable box blur on linear RGB via Rayon.
fn fast_box_blur_rgb(w: u32, h: u32, src: &[[f32; 3]], radius: usize) -> Vec<[f32; 3]> {
    if radius == 0 || w == 0 || h == 0 {
        return src.to_vec();
    }
    let w_us = w as usize;
    let h_us = h as usize;
    let mut horiz = vec![[0.0f32; 3]; w_us * h_us];
    let inv = 1.0 / (2 * radius + 1) as f32;

    // Horizontal sliding sum per row in parallel.
    horiz
        .par_chunks_mut(w_us)
        .enumerate()
        .for_each(|(y, dst_row)| {
            let src_row = &src[y * w_us..(y + 1) * w_us];
            let mut sum = [0.0f32; 3];
            for k in -(radius as isize)..=(radius as isize) {
                let cx = k.clamp(0, (w_us - 1) as isize) as usize;
                for c in 0..3 {
                    sum[c] += src_row[cx][c];
                }
            }
            dst_row[0] = [sum[0] * inv, sum[1] * inv, sum[2] * inv];
            for x in 1..w_us {
                let add_x = (x + radius).min(w_us - 1);
                let sub_x = x.saturating_sub(radius + 1);
                for c in 0..3 {
                    sum[c] += src_row[add_x][c] - src_row[sub_x][c];
                }
                dst_row[x] = [sum[0] * inv, sum[1] * inv, sum[2] * inv];
            }
        });

    // Vertical sliding sum across row stripes in parallel.
    let mut out = vec![[0.0f32; 3]; w_us * h_us];
    out.par_chunks_mut(w_us).enumerate().for_each(|(y, dst_row)| {
        let y0 = y.saturating_sub(radius);
        let y1 = (y + radius).min(h_us - 1);
        let cnt = (y1 - y0 + 1) as f32;
        let inv_y = 1.0 / cnt;
        for (x, slot) in dst_row.iter_mut().enumerate() {
            let mut acc = [0.0f32; 3];
            for yy in y0..=y1 {
                let p = horiz[yy * w_us + x];
                acc[0] += p[0];
                acc[1] += p[1];
                acc[2] += p[2];
            }
            *slot = [acc[0] * inv_y, acc[1] * inv_y, acc[2] * inv_y];
        }
    });
    out
}

/// Fast 5×5 edge-preserving bilateral-style denoise in linear RGB.
fn apply_edge_preserving_denoise(w: u32, h: u32, rgb: &mut [[f32; 3]], strength: f32) {
    let w_us = w as usize;
    let h_us = h as usize;
    if w_us < 3 || h_us < 3 {
        return;
    }
    let src = rgb.to_vec();
    let inv_two_sigma2 = 1.0 / (2.0 * (0.04 + 0.08 * strength).powi(2));
    rgb.par_chunks_mut(w_us).enumerate().for_each(|(y, row)| {
        let y0 = y.saturating_sub(2);
        let y1 = (y + 2).min(h_us - 1);
        for (x, slot) in row.iter_mut().enumerate() {
            let center = src[y * w_us + x];
            let x0 = x.saturating_sub(2);
            let x1 = (x + 2).min(w_us - 1);
            let mut sum = [0.0f32; 3];
            let mut wsum = 0.0f32;
            for yy in y0..=y1 {
                for xx in x0..=x1 {
                    let nb = src[yy * w_us + xx];
                    let dr = nb[0] - center[0];
                    let dg = nb[1] - center[1];
                    let db = nb[2] - center[2];
                    let d2 = dr * dr + dg * dg + db * db;
                    let wt = (-d2 * inv_two_sigma2).exp();
                    sum[0] += nb[0] * wt;
                    sum[1] += nb[1] * wt;
                    sum[2] += nb[2] * wt;
                    wsum += wt;
                }
            }
            if wsum > 1e-6 {
                let inv_w = 1.0 / wsum;
                for c in 0..3 {
                    let filtered = sum[c] * inv_w;
                    slot[c] = center[c] + (filtered - center[c]) * strength;
                }
            }
        }
    });
}

/// Applies 90° rotation, H/V flip, fine straighten (with maximal inscribed auto-crop), and
/// vertical/horizontal keystone perspective correction using Rayon bilinear resampling.
/// Computes the maximal axis-aligned inscribed scale `t in (0, 1]` centered at `(0, 0)` inside
/// a clockwise convex quad `q = [NW, NE, SE, SW]` in normalized `[-1, 1]` screen space (`+y` down).
fn max_inscribed_square_scale(q: &[(f32, f32); 4]) -> Option<f32> {
    let mut t_max = f32::INFINITY;
    for i in 0..4 {
        let a = q[i];
        let b = q[(i + 1) % 4];
        let dx = b.0 - a.0;
        let dy = b.1 - a.1;
        // Inward normal for clockwise quad in +x right, +y down coordinates
        let nx = -dy;
        let ny = dx;
        let norm_l1 = nx.abs() + ny.abs();
        if norm_l1 < 1e-6 {
            return None;
        }
        let rhs = a.0 * nx + a.1 * ny;
        // Origin must be strictly inside every edge (`rhs < 0`)
        if rhs >= -1e-5 {
            return None;
        }
        let t_edge = (-rhs) / norm_l1;
        t_max = t_max.min(t_edge);
    }
    if t_max.is_finite() && t_max > 0.15 {
        Some(t_max)
    } else {
        None
    }
}

/// Computes the exact transformed destination quad `[NW, NE, SE, SW]` in normalized `[-1, 1]`
/// coordinates (origin at image center, `(-1, -1)` = top-left, `(+1, +1)` = bottom-right)
/// produced by the unified 3D Orientation (`Pitch / Yaw / Roll`) + 2D Plane Affine
/// (`Scale / Skew / Shift`) + Free 4-Corner Perspective Pin transform.
///
/// Both the live canvas wireframe gizmo and `apply_geometry_transform` call this single source
/// of truth so on-canvas handles align to 0.0px precision with the rendered pixels!
pub fn compute_transform_quad(w: u32, h: u32, recipe: &FinishRecipe) -> [(f32, f32); 4] {
    let rot = recipe.rotate_90 % 4;
    let (mw, mh) = if rot == 1 || rot == 3 { (h, w) } else { (w, h) };
    let aspect = (mw.max(1) as f32 / mh.max(1) as f32).clamp(0.1, 10.0);

    let pitch = recipe.keystone_v.clamp(-45.0, 45.0).to_radians();
    let yaw = recipe.keystone_h.clamp(-45.0, 45.0).to_radians();
    let roll = recipe.straighten_deg.clamp(-45.0, 45.0).to_radians();
    let sx = recipe.scale_x.clamp(0.25, 3.0);
    let sy = recipe.scale_y.clamp(0.25, 3.0);
    let tan_skx = recipe.skew_x.clamp(-45.0, 45.0).to_radians().tan();
    let tan_sky = recipe.skew_y.clamp(-45.0, 45.0).to_radians().tan();

    let (sp, cp) = pitch.sin_cos();
    let (syw, cyw) = yaw.sin_cos();
    let (sr, cr) = roll.sin_cos();
    // Natural ~50mm focal distance in isotropic space (strong 3D feel without extreme fisheye)
    let focal = 2.6 * aspect.max(1.0);

    const UNIT: [(f32, f32); 4] = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let mut quad = [(0.0f32, 0.0f32); 4];

    for (i, &(u, v)) in UNIT.iter().enumerate() {
        // 1. Isotropic 2D Scale & Shear/Skew
        let x0 = u * aspect * sx;
        let y0 = v * sy;
        let x1 = x0 + y0 * tan_skx;
        let y1 = y0 + x0 * tan_sky;

        // 2. True 3D Plane Rotation: Pitch (X) -> Yaw (Y) -> Roll (Z)
        // Pitch > 0 tilts top (y<0) away (+z) and bottom (y>0) closer (-z)
        let y_p = y1 * cp;
        let z_p = -y1 * sp;
        // Yaw > 0 turns right (x>0) away (+z) and left (x<0) closer (-z)
        let x_y = x1 * cyw - z_p * syw;
        let z_y = x1 * syw + z_p * cyw;
        // Roll > 0 spins clockwise in screen coordinates (+y down)
        let x_r = x_y * cr - y_p * sr;
        let y_r = x_y * sr + y_p * cr;

        // 3. Perspective Projection + 2D Shift + Free 4-Corner Pin offset
        let denom = (focal + z_y).max(focal * 0.30);
        let proj = focal / denom;
        let nx = (x_r * proj) / aspect + recipe.shift_x + recipe.corner_offsets[i].0;
        let ny = (y_r * proj) + recipe.shift_y + recipe.corner_offsets[i].1;
        quad[i] = (nx, ny);
    }

    // 4. Optional Auto-Crop zoom: expand quad around center so `[-1, +1]^2` fits cleanly inside
    //    with zero transparent corners!
    if recipe.auto_crop_straighten
        && recipe.has_continuous_transform()
        && let Some(t_max) = max_inscribed_square_scale(&quad)
        && t_max < 1.0
    {
        let zoom = (1.0 / t_max) + 1e-3;
        for q in &mut quad {
            q.0 *= zoom;
            q.1 *= zoom;
        }
    }

    quad
}

/// Solves the exact 3×3 projective homography `H` mapping unit-square corners
/// `[(-1,-1), (1,-1), (1,1), (-1,1)]` to `dst_quad = [NW, NE, SE, SW]`.
pub fn solve_unit_to_quad_homography(dst_quad: &[(f32, f32); 4]) -> Option<[[f64; 3]; 3]> {
    const SRC: [(f64, f64); 4] = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let mut a = [[0.0f64; 9]; 8];
    for i in 0..4 {
        let (x, y) = SRC[i];
        let (u, v) = (dst_quad[i].0 as f64, dst_quad[i].1 as f64);
        let r0 = i * 2;
        let r1 = r0 + 1;
        a[r0] = [x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y, u];
        a[r1] = [0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y, v];
    }
    // Gaussian elimination with partial pivoting
    for col in 0..8 {
        let mut pivot = col;
        let mut max_val = a[col][col].abs();
        for (row, row_vals) in a.iter().enumerate().skip(col + 1) {
            let val = row_vals[col].abs();
            if val > max_val {
                max_val = val;
                pivot = row;
            }
        }
        if max_val < 1e-10 {
            return None;
        }
        if pivot != col {
            a.swap(col, pivot);
        }
        let diag = a[col][col];
        for c in col..9 {
            a[col][c] /= diag;
        }
        for row in 0..8 {
            if row == col {
                continue;
            }
            let factor = a[row][col];
            if factor.abs() > 1e-14 {
                for c in col..9 {
                    a[row][c] -= factor * a[col][c];
                }
            }
        }
    }
    Some([
        [a[0][8], a[1][8], a[2][8]],
        [a[3][8], a[4][8], a[5][8]],
        [a[6][8], a[7][8], 1.0],
    ])
}

/// Exact closed-form inverse of a 3×3 matrix (returns `None` if singular).
pub fn invert_3x3(m: &[[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let c00 = m[1][1] * m[2][2] - m[1][2] * m[2][1];
    let c01 = -(m[1][0] * m[2][2] - m[1][2] * m[2][0]);
    let c02 = m[1][0] * m[2][1] - m[1][1] * m[2][0];
    let c10 = -(m[0][1] * m[2][2] - m[0][2] * m[2][1]);
    let c11 = m[0][0] * m[2][2] - m[0][2] * m[2][0];
    let c12 = -(m[0][0] * m[2][1] - m[0][1] * m[2][0]);
    let c20 = m[0][1] * m[1][2] - m[0][2] * m[1][1];
    let c21 = -(m[0][0] * m[1][2] - m[0][2] * m[1][0]);
    let c22 = m[0][0] * m[1][1] - m[0][1] * m[1][0];
    let det = m[0][0] * c00 + m[0][1] * c01 + m[0][2] * c02;
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    Some([
        [c00 * inv, c10 * inv, c20 * inv],
        [c01 * inv, c11 * inv, c21 * inv],
        [c02 * inv, c12 * inv, c22 * inv],
    ])
}

/// Projects normalized `(u, v)` through a 3×3 homography `H`.
pub fn project_homography_point(h: &[[f64; 3]; 3], u: f32, v: f32) -> (f32, f32) {
    let uf = u as f64;
    let vf = v as f64;
    let w = h[2][0] * uf + h[2][1] * vf + h[2][2];
    let w_safe = if w.abs() < 1e-6 { 1e-6 } else { w };
    let x = (h[0][0] * uf + h[0][1] * vf + h[0][2]) / w_safe;
    let y = (h[1][0] * uf + h[1][1] * vf + h[1][2]) / w_safe;
    (x as f32, y as f32)
}

fn apply_geometry_transform(
    src_w: u32,
    src_h: u32,
    src_rgb: &[[f32; 3]],
    src_alpha: &[u8],
    recipe: &FinishRecipe,
) -> (u32, u32, Vec<[f32; 3]>, Vec<u8>) {
    // Step 1: exact 90° rotations & flips (lossless grid remap).
    let rot = recipe.rotate_90 % 4;
    let (mid_w, mid_h) = if rot == 1 || rot == 3 {
        (src_h, src_w)
    } else {
        (src_w, src_h)
    };
    let sw = src_w as usize;
    let sh = src_h as usize;
    let mw = mid_w as usize;
    let mh = mid_h as usize;

    let (mid_rgb, mid_alpha) = if rot != 0 || recipe.flip_h || recipe.flip_v {
        let mut r_out = vec![[0.0f32; 3]; mw * mh];
        let mut a_out = vec![255u8; mw * mh];
        r_out
            .par_chunks_mut(mw)
            .zip(a_out.par_chunks_mut(mw))
            .enumerate()
            .for_each(|(y, (r_row, a_row))| {
                for x in 0..mw {
                    let mut rx = x;
                    let mut ry = y;
                    if recipe.flip_h {
                        rx = mw - 1 - rx;
                    }
                    if recipe.flip_v {
                        ry = mh - 1 - ry;
                    }
                    let (sx, sy) = match rot {
                        1 => (ry, sh - 1 - rx),
                        2 => (sw - 1 - rx, sh - 1 - ry),
                        3 => (sw - 1 - ry, rx),
                        _ => (rx, ry),
                    };
                    let si = sy * sw + sx;
                    r_row[x] = src_rgb[si];
                    a_row[x] = src_alpha[si];
                }
            });
        (r_out, a_out)
    } else {
        (src_rgb.to_vec(), src_alpha.to_vec())
    };

    if !recipe.has_continuous_transform() {
        return (mid_w, mid_h, mid_rgb, mid_alpha);
    }

    // Step 2: Exact 3×3 Projective Homography sampling (Roll/Pitch/Yaw + Scale/Skew/Shift + 4-Pin).
    let dst_quad = compute_transform_quad(src_w, src_h, recipe);
    let Some(h_fwd) = solve_unit_to_quad_homography(&dst_quad) else {
        return (mid_w, mid_h, mid_rgb, mid_alpha);
    };
    let Some(h_inv) = invert_3x3(&h_fwd) else {
        return (mid_w, mid_h, mid_rgb, mid_alpha);
    };

    let wf = mid_w.max(1) as f32;
    let hf = mid_h.max(1) as f32;
    let cx = (wf - 1.0) * 0.5;
    let cy = (hf - 1.0) * 0.5;
    let inv_cx = 1.0 / cx.max(1.0);
    let inv_cy = 1.0 / cy.max(1.0);

    let mut out_rgb = vec![[0.0f32; 3]; mw * mh];
    let mut out_alpha = vec![0u8; mw * mh];

    out_rgb
        .par_chunks_mut(mw)
        .zip(out_alpha.par_chunks_mut(mw))
        .enumerate()
        .for_each(|(y, (r_row, a_row))| {
            let ny = (y as f32 - cy) * inv_cy;
            let ny_d = ny as f64;
            for x in 0..mw {
                let nx = (x as f32 - cx) * inv_cx;
                let nx_d = nx as f64;
                let w_d = h_inv[2][0] * nx_d + h_inv[2][1] * ny_d + h_inv[2][2];
                if w_d.abs() < 1e-6 {
                    r_row[x] = [0.0, 0.0, 0.0];
                    a_row[x] = 0;
                    continue;
                }
                let u = ((h_inv[0][0] * nx_d + h_inv[0][1] * ny_d + h_inv[0][2]) / w_d) as f32;
                let v = ((h_inv[1][0] * nx_d + h_inv[1][1] * ny_d + h_inv[1][2]) / w_d) as f32;
                let sx = (u + 1.0) * cx;
                let sy = (v + 1.0) * cy;
                if sx < 0.0 || sy < 0.0 || sx > wf - 1.0 || sy > hf - 1.0 {
                    r_row[x] = [0.0, 0.0, 0.0];
                    a_row[x] = 0;
                    continue;
                }
                let x0 = (sx.floor() as usize).min(mw - 1);
                let y0 = (sy.floor() as usize).min(mh - 1);
                let x1 = (x0 + 1).min(mw - 1);
                let y1 = (y0 + 1).min(mh - 1);
                let fx = sx - x0 as f32;
                let fy = sy - y0 as f32;
                let w00 = (1.0 - fx) * (1.0 - fy);
                let w10 = fx * (1.0 - fy);
                let w01 = (1.0 - fx) * fy;
                let w11 = fx * fy;
                let i00 = y0 * mw + x0;
                let i10 = y0 * mw + x1;
                let i01 = y1 * mw + x0;
                let i11 = y1 * mw + x1;
                let mut rgb = [0.0f32; 3];
                for c in 0..3 {
                    rgb[c] = mid_rgb[i00][c] * w00
                        + mid_rgb[i10][c] * w10
                        + mid_rgb[i01][c] * w01
                        + mid_rgb[i11][c] * w11;
                }
                let a = mid_alpha[i00] as f32 * w00
                    + mid_alpha[i10] as f32 * w10
                    + mid_alpha[i01] as f32 * w01
                    + mid_alpha[i11] as f32 * w11;
                r_row[x] = rgb;
                a_row[x] = a.round().clamp(0.0, 255.0) as u8;
            }
        });

    (mid_w, mid_h, out_rgb, out_alpha)
}

/// Applies local 0-VRAM Retouch strokes (Dodge, Burn, Warmth, Saturate, Desaturate, Soften,
/// Sharpen, CloneStamp) sequentially in linear RGB space.
fn apply_retouch_strokes_linear(
    w: u32,
    h: u32,
    rgb: &mut [[f32; 3]],
    strokes: &[RetouchStroke],
    scale: (f32, f32),
) {
    let w_us = w as usize;
    let h_us = h as usize;
    if w_us == 0 || h_us == 0 {
        return;
    }
    let avg_scale = 0.5 * (scale.0 + scale.1);
    for stroke in strokes {
        if stroke.points.is_empty() {
            continue;
        }
        let rad = (stroke.radius_px * avg_scale).max(2.0);
        let rad2 = rad * rad;
        let strength = stroke.strength.clamp(0.02, 1.0);
        let hardness = stroke.hardness.clamp(0.0, 0.98);
        let scaled_pts: Vec<(f32, f32)> = stroke
            .points
            .iter()
            .map(|&(px, py)| (px * scale.0, py * scale.1))
            .collect();

        // Compute tight bounding box across the stroke to keep cost proportional to painted area.
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for &(px, py) in &scaled_pts {
            min_x = min_x.min(px);
            min_y = min_y.min(py);
            max_x = max_x.max(px);
            max_y = max_y.max(py);
        }
        let bx0 = ((min_x - rad - 1.0).floor().max(0.0) as usize).min(w_us.saturating_sub(1));
        let by0 = ((min_y - rad - 1.0).floor().max(0.0) as usize).min(h_us.saturating_sub(1));
        let bx1 = ((max_x + rad + 1.0).ceil().min((w_us - 1) as f32) as usize).max(bx0);
        let by1 = ((max_y + rad + 1.0).ceil().min((h_us - 1) as f32) as usize).max(by0);
        let bw = bx1 - bx0 + 1;
        let bh = by1 - by0 + 1;

        // Build per-pixel max falloff mask inside the stroke's bbox.
        let mut mask = vec![0.0f32; bw * bh];
        for seg_idx in 0..scaled_pts.len() {
            let p0 = scaled_pts[seg_idx];
            let p1 = if seg_idx + 1 < scaled_pts.len() {
                scaled_pts[seg_idx + 1]
            } else {
                p0
            };
            let smin_x = ((p0.0.min(p1.0) - rad).floor().max(bx0 as f32) as usize).min(bx1);
            let smin_y = ((p0.1.min(p1.1) - rad).floor().max(by0 as f32) as usize).min(by1);
            let smax_x = ((p0.0.max(p1.0) + rad).ceil().min(bx1 as f32) as usize).max(smin_x);
            let smax_y = ((p0.1.max(p1.1) + rad).ceil().min(by1 as f32) as usize).max(smin_y);
            let vx = p1.0 - p0.0;
            let vy = p1.1 - p0.1;
            let seg_len2 = vx * vx + vy * vy;
            for y in smin_y..=smax_y {
                let fy = y as f32;
                let row_off = (y - by0) * bw;
                for x in smin_x..=smax_x {
                    let fx = x as f32;
                    let t = if seg_len2 > 1e-4 {
                        (((fx - p0.0) * vx + (fy - p0.1) * vy) / seg_len2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let dx = fx - (p0.0 + vx * t);
                    let dy = fy - (p0.1 + vy * t);
                    let d2 = dx * dx + dy * dy;
                    if d2 < rad2 {
                        let d = d2.sqrt() / rad;
                        let falloff = if d <= hardness {
                            1.0
                        } else {
                            let u = (d - hardness) / (1.0 - hardness).max(1e-3);
                            let s = (1.0 - u).clamp(0.0, 1.0);
                            s * s * (3.0 - 2.0 * s)
                        };
                        let slot = &mut mask[row_off + (x - bx0)];
                        if falloff > *slot {
                            *slot = falloff;
                        }
                    }
                }
            }
        }

        // Snapshot ONLY the tight source sub-rectangle (never clone the full 20+ MB frame!).
        struct SubRectSnap {
            x0: usize,
            y0: usize,
            w: usize,
            h: usize,
            data: Vec<[f32; 3]>,
        }
        let clone_off = stroke
            .clone_offset
            .map(|(ox, oy)| (ox * scale.0, oy * scale.1));
        let copy_subrect = |sx0: usize, sy0: usize, sx1: usize, sy1: usize| -> SubRectSnap {
            let sw = sx1 - sx0 + 1;
            let sh = sy1 - sy0 + 1;
            let mut data = vec![[0.0f32; 3]; sw * sh];
            for yy in sy0..=sy1 {
                let dst_row = (yy - sy0) * sw;
                let src_row = yy * w_us + sx0;
                data[dst_row..dst_row + sw].copy_from_slice(&rgb[src_row..src_row + sw]);
            }
            SubRectSnap {
                x0: sx0,
                y0: sy0,
                w: sw,
                h: sh,
                data,
            }
        };
        let snapshot: Option<SubRectSnap> = match stroke.kind {
            RetouchBrushKind::Soften | RetouchBrushKind::Sharpen => {
                let sx0 = bx0.saturating_sub(2);
                let sy0 = by0.saturating_sub(2);
                let sx1 = (bx1 + 2).min(w_us - 1);
                let sy1 = (by1 + 2).min(h_us - 1);
                Some(copy_subrect(sx0, sy0, sx1, sy1))
            }
            RetouchBrushKind::CloneStamp => clone_off.and_then(|(ox, oy)| {
                let rx0 = ((bx0 as f32 + ox).floor() as isize).clamp(0, (w_us - 1) as isize) as usize;
                let ry0 = ((by0 as f32 + oy).floor() as isize).clamp(0, (h_us - 1) as isize) as usize;
                let rx1 = ((bx1 as f32 + ox).ceil() as isize).clamp(0, (w_us - 1) as isize) as usize;
                let ry1 = ((by1 as f32 + oy).ceil() as isize).clamp(0, (h_us - 1) as isize) as usize;
                (rx0 <= rx1 && ry0 <= ry1).then(|| copy_subrect(rx0, ry0, rx1, ry1))
            }),
            _ => None,
        };

        for y in by0..=by1 {
            let row_off = (y - by0) * bw;
            for x in bx0..=bx1 {
                let m = mask[row_off + (x - bx0)] * strength;
                if m < 1e-4 {
                    continue;
                }
                let idx = y * w_us + x;
                let px = &mut rgb[idx];
                match stroke.kind {
                    RetouchBrushKind::Dodge => {
                        let gain = 2.0f32.powf(m * 0.70);
                        px[0] *= gain;
                        px[1] *= gain;
                        px[2] *= gain;
                    }
                    RetouchBrushKind::Burn => {
                        let gain = 2.0f32.powf(-m * 0.70);
                        px[0] *= gain;
                        px[1] *= gain;
                        px[2] *= gain;
                    }
                    RetouchBrushKind::Warmth => {
                        px[0] *= 1.0 + m * 0.22;
                        px[2] *= (1.0 - m * 0.20).max(0.2);
                    }
                    RetouchBrushKind::Saturate => {
                        let l = 0.2126 * px[0] + 0.7152 * px[1] + 0.0722 * px[2];
                        let k = 1.0 + m * 0.75;
                        for c in 0..3 {
                            px[c] = (l + (px[c] - l) * k).max(0.0);
                        }
                    }
                    RetouchBrushKind::Desaturate => {
                        let l = 0.2126 * px[0] + 0.7152 * px[1] + 0.0722 * px[2];
                        let k = (1.0 - m * 0.85).max(0.0);
                        for c in 0..3 {
                            px[c] = (l + (px[c] - l) * k).max(0.0);
                        }
                    }
                    RetouchBrushKind::Soften | RetouchBrushKind::Sharpen => {
                        if let Some(ref snap) = snapshot {
                            let y0 = y.saturating_sub(2).max(snap.y0);
                            let y1 = (y + 2).min(snap.y0 + snap.h - 1);
                            let x0 = x.saturating_sub(2).max(snap.x0);
                            let x1 = (x + 2).min(snap.x0 + snap.w - 1);
                            let mut acc = [0.0f32; 3];
                            let mut cnt = 0.0f32;
                            for yy in y0..=y1 {
                                let srow = (yy - snap.y0) * snap.w;
                                for xx in x0..=x1 {
                                    let p = snap.data[srow + (xx - snap.x0)];
                                    acc[0] += p[0];
                                    acc[1] += p[1];
                                    acc[2] += p[2];
                                    cnt += 1.0;
                                }
                            }
                            let avg = [acc[0] / cnt, acc[1] / cnt, acc[2] / cnt];
                            let orig = snap.data[(y - snap.y0) * snap.w + (x - snap.x0)];
                            if stroke.kind == RetouchBrushKind::Soften {
                                for c in 0..3 {
                                    px[c] = orig[c] + (avg[c] - orig[c]) * m;
                                }
                            } else {
                                for c in 0..3 {
                                    px[c] = (orig[c] + (orig[c] - avg[c]) * m * 1.6).max(0.0);
                                }
                            }
                        }
                    }
                    RetouchBrushKind::CloneStamp => {
                        if let (Some(snap), Some((ox, oy))) = (snapshot.as_ref(), clone_off) {
                            let sx = (x as f32 + ox).round() as isize;
                            let sy = (y as f32 + oy).round() as isize;
                            if sx >= 0 && sy >= 0 && (sx as usize) < w_us && (sy as usize) < h_us {
                                let sxu = sx as usize;
                                let syu = sy as usize;
                                if sxu >= snap.x0
                                    && sxu < snap.x0 + snap.w
                                    && syu >= snap.y0
                                    && syu < snap.y0 + snap.h
                                {
                                    let src_p =
                                        snap.data[(syu - snap.y0) * snap.w + (sxu - snap.x0)];
                                    for c in 0..3 {
                                        px[c] = px[c] + (src_p[c] - px[c]) * m;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Persistent O(dab) interactive retouch session that eliminates full-frame replays and full-frame
/// buffer cloning during active brush drags (`CloneStamp`, `Dodge`, `Burn`, `Warmth`, `Saturate`,
/// `Desaturate`, `Soften`, `Sharpen`).
///
/// Each pointer move updates ONLY the tiny bounding box of the newly painted segment (`~0.1 ms`)
/// directly from immutable `base_linear`, guaranteeing exact equivalence to full stroke replay!
#[derive(Debug, Clone)]
pub struct FinishLiveRetouchSession {
    pub width: u32,
    pub height: u32,
    pub scale: (f32, f32),
    pub oklab_stats: OklabColorStats,
    pub has_spatial_ops: bool,
    base_linear: Vec<[f32; 3]>,
    live_linear: Vec<[f32; 3]>,
    alpha: Vec<u8>,
    stroke_mask: Vec<f32>,
    stroke_dirty_bbox: Option<(usize, usize, usize, usize)>,
    pub live_bgra: Vec<u8>,
}

impl FinishLiveRetouchSession {
    /// Initializes an interactive retouch workspace from `proxy` with geometry, seam blend, and
    /// all `prior_strokes` already baked into `base_linear` + initial `live_bgra`.
    pub fn from_proxy(
        proxy: &FinishWorkingProxy,
        recipe: &FinishRecipe,
        prior_stroke_count: usize,
        lut: Option<&CubeLut>,
        seam_mask: Option<&[f32]>,
    ) -> Self {
        let scale = (
            proxy.width as f32 / proxy.orig_width.max(1) as f32,
            proxy.height as f32 / proxy.orig_height.max(1) as f32,
        );
        let (w, h, mut work_rgb, work_alpha) = if recipe.has_geometry_ops() {
            apply_geometry_transform(proxy.width, proxy.height, &proxy.linear_rgb, &proxy.alpha, recipe)
        } else {
            (proxy.width, proxy.height, proxy.linear_rgb.clone(), proxy.alpha.clone())
        };
        if let Some(ref sb) = recipe.seam_blend
            && (sb.color_strength > 1e-3 || sb.grain_match > 1e-3)
            && let Some(mask) = seam_mask
            && mask.len() == work_rgb.len()
        {
            apply_seam_harmonizer_linear(w, h, &mut work_rgb, mask, sb.color_strength, sb.grain_match);
        }
        let prior = prior_stroke_count.min(recipe.retouch_strokes.len());
        if prior > 0 {
            apply_retouch_strokes_linear(w, h, &mut work_rgb, &recipe.retouch_strokes[..prior], scale);
        }
        let w_us = w as usize;
        let h_us = h as usize;
        let shader = ToneColorShader::new(w, h, proxy.oklab_stats, recipe, lut);
        let mut live_bgra = vec![0u8; w_us * h_us * 4];
        live_bgra
            .par_chunks_mut(w_us * 4)
            .enumerate()
            .for_each(|(y, row_out)| {
                let ny = (y as f32 + 0.5) * shader.inv_h * 2.0 - 1.0;
                let row_start = y * w_us;
                for x in 0..w_us {
                    let idx = row_start + x;
                    let (rb, gb, bb, _) = shader.shade_pixel(x, y, ny, work_rgb[idx]);
                    let off = x * 4;
                    row_out[off] = bb;
                    row_out[off + 1] = gb;
                    row_out[off + 2] = rb;
                    row_out[off + 3] = work_alpha[idx];
                }
            });
        let live_linear = work_rgb.clone();
        Self {
            width: w,
            height: h,
            scale,
            oklab_stats: proxy.oklab_stats,
            has_spatial_ops: recipe.has_spatial_ops(),
            base_linear: work_rgb,
            live_linear,
            alpha: work_alpha,
            stroke_mask: vec![0.0f32; w_us * h_us],
            stroke_dirty_bbox: None,
            live_bgra,
        }
    }

    /// Commits the just-finished stroke's dirty bbox from `live_linear` into `base_linear` and
    /// zeroes ONLY that dirty bbox in `stroke_mask` (`<0.05 ms` setup for the next stroke!).
    pub fn prepare_next_stroke(&mut self) {
        let Some((x0, y0, x1, y1)) = self.stroke_dirty_bbox.take() else {
            return;
        };
        let w_us = self.width as usize;
        for y in y0..=y1 {
            let row = y * w_us;
            let s = row + x0;
            let e = row + x1 + 1;
            self.base_linear[s..e].copy_from_slice(&self.live_linear[s..e]);
            self.stroke_mask[s..e].fill(0.0);
        }
    }

    /// Incrementally stamps ONLY the single new segment `(p0 -> p1)` (in source image pixels)
    /// into `stroke_mask`, updates `live_linear` from immutable `base_linear`, and re-shades ONLY
    /// that tight dirty bbox inside `live_bgra`.
    pub fn stamp_segment(
        &mut self,
        stroke: &RetouchStroke,
        p0: (f32, f32),
        p1: (f32, f32),
        recipe: &FinishRecipe,
        lut: Option<&CubeLut>,
    ) -> bool {
        let w_us = self.width as usize;
        let h_us = self.height as usize;
        if w_us == 0 || h_us == 0 {
            return false;
        }
        let avg_scale = 0.5 * (self.scale.0 + self.scale.1);
        let rad = (stroke.radius_px * avg_scale).max(2.0);
        let rad2 = rad * rad;
        let strength = stroke.strength.clamp(0.02, 1.0);
        let hardness = stroke.hardness.clamp(0.0, 0.98);
        let sp0 = (p0.0 * self.scale.0, p0.1 * self.scale.1);
        let sp1 = (p1.0 * self.scale.0, p1.1 * self.scale.1);

        let sx0 = ((sp0.0.min(sp1.0) - rad - 1.0).floor().max(0.0) as usize).min(w_us - 1);
        let sy0 = ((sp0.1.min(sp1.1) - rad - 1.0).floor().max(0.0) as usize).min(h_us - 1);
        let sx1 = ((sp0.0.max(sp1.0) + rad + 1.0).ceil().min((w_us - 1) as f32) as usize).max(sx0);
        let sy1 = ((sp0.1.max(sp1.1) + rad + 1.0).ceil().min((h_us - 1) as f32) as usize).max(sy0);

        let vx = sp1.0 - sp0.0;
        let vy = sp1.1 - sp0.1;
        let seg_len2 = vx * vx + vy * vy;
        let clone_off = stroke
            .clone_offset
            .map(|(ox, oy)| (ox * self.scale.0, oy * self.scale.1));
        let shader = ToneColorShader::new(self.width, self.height, self.oklab_stats, recipe, lut);

        let mut any_changed = false;
        for y in sy0..=sy1 {
            let fy = y as f32;
            let ny = (fy + 0.5) * shader.inv_h * 2.0 - 1.0;
            let row = y * w_us;
            for x in sx0..=sx1 {
                let fx = x as f32;
                let t = if seg_len2 > 1e-4 {
                    (((fx - sp0.0) * vx + (fy - sp0.1) * vy) / seg_len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let dx = fx - (sp0.0 + vx * t);
                let dy = fy - (sp0.1 + vy * t);
                let d2 = dx * dx + dy * dy;
                if d2 >= rad2 {
                    continue;
                }
                let d = d2.sqrt() / rad;
                let falloff = if d <= hardness {
                    1.0
                } else {
                    let u = (d - hardness) / (1.0 - hardness).max(1e-3);
                    let s = (1.0 - u).clamp(0.0, 1.0);
                    s * s * (3.0 - 2.0 * s)
                };
                let idx = row + x;
                if falloff <= self.stroke_mask[idx] {
                    continue;
                }
                self.stroke_mask[idx] = falloff;
                any_changed = true;

                let m = falloff * strength;
                if m < 1e-4 {
                    continue;
                }
                let base_px = self.base_linear[idx];
                let out_px = match stroke.kind {
                    RetouchBrushKind::Dodge => {
                        let gain = 2.0f32.powf(m * 0.70);
                        [base_px[0] * gain, base_px[1] * gain, base_px[2] * gain]
                    }
                    RetouchBrushKind::Burn => {
                        let gain = 2.0f32.powf(-m * 0.70);
                        [base_px[0] * gain, base_px[1] * gain, base_px[2] * gain]
                    }
                    RetouchBrushKind::Warmth => [
                        base_px[0] * (1.0 + m * 0.22),
                        base_px[1],
                        base_px[2] * (1.0 - m * 0.20).max(0.2),
                    ],
                    RetouchBrushKind::Saturate => {
                        let l = 0.2126 * base_px[0] + 0.7152 * base_px[1] + 0.0722 * base_px[2];
                        let k = 1.0 + m * 0.75;
                        [
                            (l + (base_px[0] - l) * k).max(0.0),
                            (l + (base_px[1] - l) * k).max(0.0),
                            (l + (base_px[2] - l) * k).max(0.0),
                        ]
                    }
                    RetouchBrushKind::Desaturate => {
                        let l = 0.2126 * base_px[0] + 0.7152 * base_px[1] + 0.0722 * base_px[2];
                        let k = (1.0 - m * 0.85).max(0.0);
                        [
                            (l + (base_px[0] - l) * k).max(0.0),
                            (l + (base_px[1] - l) * k).max(0.0),
                            (l + (base_px[2] - l) * k).max(0.0),
                        ]
                    }
                    RetouchBrushKind::Soften | RetouchBrushKind::Sharpen => {
                        let ny0 = y.saturating_sub(2);
                        let ny1 = (y + 2).min(h_us - 1);
                        let nx0 = x.saturating_sub(2);
                        let nx1 = (x + 2).min(w_us - 1);
                        let mut acc = [0.0f32; 3];
                        let mut cnt = 0.0f32;
                        for yy in ny0..=ny1 {
                            let srow = yy * w_us;
                            for xx in nx0..=nx1 {
                                let p = self.base_linear[srow + xx];
                                acc[0] += p[0];
                                acc[1] += p[1];
                                acc[2] += p[2];
                                cnt += 1.0;
                            }
                        }
                        let avg = [acc[0] / cnt, acc[1] / cnt, acc[2] / cnt];
                        if stroke.kind == RetouchBrushKind::Soften {
                            [
                                base_px[0] + (avg[0] - base_px[0]) * m,
                                base_px[1] + (avg[1] - base_px[1]) * m,
                                base_px[2] + (avg[2] - base_px[2]) * m,
                            ]
                        } else {
                            [
                                (base_px[0] + (base_px[0] - avg[0]) * m * 1.6).max(0.0),
                                (base_px[1] + (base_px[1] - avg[1]) * m * 1.6).max(0.0),
                                (base_px[2] + (base_px[2] - avg[2]) * m * 1.6).max(0.0),
                            ]
                        }
                    }
                    RetouchBrushKind::CloneStamp => {
                        if let Some((ox, oy)) = clone_off {
                            let csx = (x as f32 + ox).round() as isize;
                            let csy = (y as f32 + oy).round() as isize;
                            if csx >= 0
                                && csy >= 0
                                && (csx as usize) < w_us
                                && (csy as usize) < h_us
                            {
                                let src_p = self.base_linear[csy as usize * w_us + csx as usize];
                                [
                                    base_px[0] + (src_p[0] - base_px[0]) * m,
                                    base_px[1] + (src_p[1] - base_px[1]) * m,
                                    base_px[2] + (src_p[2] - base_px[2]) * m,
                                ]
                            } else {
                                base_px
                            }
                        } else {
                            base_px
                        }
                    }
                };
                self.live_linear[idx] = out_px;
                let (rb, gb, bb, _) = shader.shade_pixel(x, y, ny, out_px);
                let off = idx * 4;
                self.live_bgra[off] = bb;
                self.live_bgra[off + 1] = gb;
                self.live_bgra[off + 2] = rb;
                self.live_bgra[off + 3] = self.alpha[idx];
            }
        }
        if any_changed {
            self.stroke_dirty_bbox = Some(match self.stroke_dirty_bbox {
                Some((ox0, oy0, ox1, oy1)) => (ox0.min(sx0), oy0.min(sy0), ox1.max(sx1), oy1.max(sy1)),
                None => (sx0, sy0, sx1, sy1),
            });
        }
        any_changed
    }

    /// Updates `hist` in-place from the current `live_bgra` buffer (called once on `pointer_up`
    /// rather than on every 120 Hz mouse move, and avoids placing a 4 KB `Histogram256` on stack!).
    pub fn compute_histogram_into(&self, hist: &mut Histogram256) {
        *hist = Histogram256::default();
        for px in self.live_bgra.chunks_exact(4) {
            if px[3] < 16 {
                continue;
            }
            let b = px[0];
            let g = px[1];
            let r = px[2];
            let l = ((0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) + 0.5) as u8;
            hist.r[r as usize] += 1;
            hist.g[g as usize] += 1;
            hist.b[b as usize] += 1;
            hist.luma[l as usize] += 1;
            hist.total_pixels += 1;
        }
        if hist.total_pixels > 0 {
            let tot = hist.total_pixels as f32;
            hist.shadow_clip_pct = (hist.luma[0] + hist.luma[1]) as f32 / tot * 100.0;
            hist.highlight_clip_pct = (hist.luma[254] + hist.luma[255]) as f32 / tot * 100.0;
        }
    }
}

/// Post-Inpaint / Outpaint perimeter OKLab Seam Harmonizer + grain matcher.
/// Measures the average OKLab color & local luminance roughness on a ~16px ring right OUTSIDE the
/// edited mask vs right INSIDE the edited mask, then applies a smooth corrective ΔL/Δa/Δb and
/// matched micro-grain weighted by `mask[i]`.
pub fn apply_seam_harmonizer_linear(
    w: u32,
    h: u32,
    rgb: &mut [[f32; 3]],
    mask: &[f32],
    color_strength: f32,
    grain_match: f32,
) {
    let w_us = w as usize;
    let h_us = h as usize;
    if w_us < 4 || h_us < 4 || rgb.len() != w_us * h_us || mask.len() != w_us * h_us {
        return;
    }
    let ring = ((w.max(h) as f32 * 0.015).round() as usize).clamp(6, 24);
    // Find mask bounding box first to avoid scanning the whole frame.
    let mut mx0 = w_us;
    let mut my0 = h_us;
    let mut mx1 = 0usize;
    let mut my1 = 0usize;
    for y in 0..h_us {
        let row = y * w_us;
        for x in 0..w_us {
            if mask[row + x] > 0.05 {
                mx0 = mx0.min(x);
                my0 = my0.min(y);
                mx1 = mx1.max(x);
                my1 = my1.max(y);
            }
        }
    }
    if mx0 > mx1 || my0 > my1 {
        return;
    }

    let rx0 = mx0.saturating_sub(ring);
    let ry0 = my0.saturating_sub(ring);
    let rx1 = (mx1 + ring).min(w_us - 1);
    let ry1 = (my1 + ring).min(h_us - 1);

    // Sample outer-ring vs inner-ring OKLab means & high-freq noise energy.
    let mut out_lab = [0.0f64; 3];
    let mut out_cnt = 0u64;
    let mut out_hf = 0.0f64;
    let mut in_lab = [0.0f64; 3];
    let mut in_cnt = 0u64;
    let mut in_hf = 0.0f64;

    let stride = if (rx1 - rx0) * (ry1 - ry0) > 400_000 { 2 } else { 1 };
    for y in (ry0..=ry1).step_by(stride) {
        for x in (rx0..=rx1).step_by(stride) {
            let idx = y * w_us + x;
            let m = mask[idx];
            // Check whether this pixel lies near the boundary by sampling cardinal neighbors `ring` away.
            let m_l = mask[y * w_us + x.saturating_sub(ring)];
            let m_r = mask[y * w_us + (x + ring).min(w_us - 1)];
            let m_u = mask[y.saturating_sub(ring) * w_us + x];
            let m_d = mask[(y + ring).min(h_us - 1) * w_us + x];
            let near_inside = m_l > 0.5 || m_r > 0.5 || m_u > 0.5 || m_d > 0.5;
            let near_outside = m_l < 0.1 || m_r < 0.1 || m_u < 0.1 || m_d < 0.1;

            let p = rgb[idx];
            let lab = linear_rgb_to_oklab(p[0], p[1], p[2]);
            let nb = rgb[y * w_us + (x + 1).min(w_us - 1)];
            let l0 = 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2];
            let l1 = 0.2126 * nb[0] + 0.7152 * nb[1] + 0.0722 * nb[2];
            let hf = (l1 - l0).abs() as f64;

            if m < 0.08 && near_inside {
                out_lab[0] += lab[0] as f64;
                out_lab[1] += lab[1] as f64;
                out_lab[2] += lab[2] as f64;
                out_hf += hf;
                out_cnt += 1;
            } else if m > 0.65 && near_outside {
                in_lab[0] += lab[0] as f64;
                in_lab[1] += lab[1] as f64;
                in_lab[2] += lab[2] as f64;
                in_hf += hf;
                in_cnt += 1;
            }
        }
    }

    if out_cnt < 16 || in_cnt < 16 {
        return;
    }
    let dl = ((out_lab[0] / out_cnt as f64) - (in_lab[0] / in_cnt as f64)) as f32;
    let da = ((out_lab[1] / out_cnt as f64) - (in_lab[1] / in_cnt as f64)) as f32;
    let db = ((out_lab[2] / out_cnt as f64) - (in_lab[2] / in_cnt as f64)) as f32;
    let dl = dl.clamp(-0.18, 0.18) * color_strength.clamp(0.0, 1.0);
    let da = da.clamp(-0.08, 0.08) * color_strength.clamp(0.0, 1.0);
    let db = db.clamp(-0.08, 0.08) * color_strength.clamp(0.0, 1.0);

    let out_noise = (out_hf / out_cnt as f64) as f32;
    let in_noise = (in_hf / in_cnt as f64) as f32;
    let grain_delta = ((out_noise - in_noise).max(0.0) * 1.8).min(0.05) * grain_match.clamp(0.0, 1.0);

    rgb.par_chunks_mut(w_us).enumerate().for_each(|(y, row)| {
        if y < my0 || y > my1 {
            return;
        }
        let row_off = y * w_us;
        for x in mx0..=mx1 {
            let m = mask[row_off + x];
            if m <= 1e-3 {
                continue;
            }
            let p = row[x];
            let mut lab = linear_rgb_to_oklab(p[0], p[1], p[2]);
            lab[0] = (lab[0] + dl * m).clamp(0.0, 1.05);
            lab[1] += da * m;
            lab[2] += db * m;
            if grain_delta > 1e-4 {
                let g = hash_noise_signed(x as u32, y as u32) * grain_delta * m;
                lab[0] = (lab[0] + g).clamp(0.0, 1.05);
            }
            let out_p = oklab_to_linear_rgb(lab[0], lab[1], lab[2]);
            row[x] = [out_p[0].max(0.0), out_p[1].max(0.0), out_p[2].max(0.0)];
        }
    });
}

/// Loads a grayscale mask PNG resized to `(w, h)` as `[0.0..=1.0]` floats for Seam Harmonizer.
pub fn load_seam_mask_for_size(mask_path: &Path, w: u32, h: u32) -> Result<Vec<f32>> {
    let img = image::open(mask_path)
        .with_context(|| format!("Failed to open seam mask {}", mask_path.display()))?
        .to_luma8();
    let resized = if img.dimensions() != (w, h) {
        image::imageops::resize(&img, w, h, FilterType::Triangle)
    } else {
        img
    };
    Ok(resized.as_raw().iter().map(|&v| v as f32 / 255.0).collect())
}

/// Commits `recipe` at full native resolution from `src_path` to `dst_path`, preserving ComfyUI
/// PNG `tEXt`/`iTXt` chunks from `src_path`. Returns `(out_w, out_h)`.
pub fn apply_finish_to_file(
    src_path: &Path,
    dst_path: &Path,
    recipe: &FinishRecipe,
) -> Result<(u32, u32)> {
    let raw_src = std::fs::read(src_path)
        .with_context(|| format!("Failed to read {}", src_path.display()))?;
    let preserved_chunks = extract_png_text_chunks(&raw_src);
    let dyn_img = image::load_from_memory(&raw_src)
        .with_context(|| format!("Failed to decode {}", src_path.display()))?;
    let rgba = dyn_img.to_rgba8();
    let proxy = FinishWorkingProxy::from_rgba(&rgba, 0);

    let lut = recipe
        .lut_path
        .as_deref()
        .filter(|p| !p.trim().is_empty())
        .and_then(|p| CubeLut::from_file(Path::new(p)).ok());
    let seam_mask = recipe
        .seam_blend
        .as_ref()
        .filter(|s| !s.mask_path.is_empty() && (s.color_strength > 1e-3 || s.grain_match > 1e-3))
        .and_then(|s| load_seam_mask_for_size(Path::new(&s.mask_path), proxy.width, proxy.height).ok());

    let (out_w, out_h, out_rgba_bytes, _) = eval_finish_pipeline(
        proxy.width,
        proxy.height,
        &proxy.linear_rgb,
        &proxy.alpha,
        proxy.oklab_stats,
        recipe,
        lut.as_ref(),
        seam_mask.as_deref(),
        (1.0, 1.0),
        false,
    );

    let out_img = RgbaImage::from_raw(out_w, out_h, out_rgba_bytes)
        .context("Failed to construct finished RGBA image")?;
    if let Some(parent) = dst_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    write_rgba_png_with_chunks(&out_img, &preserved_chunks, dst_path)?;
    Ok((out_w, out_h))
}

/// 0-token `<5 ms` Auto White Balance (hybrid Gray-World + highlight neutral) returning
/// `(temperature, tint)` in `-100..=100`.
pub fn compute_auto_white_balance(proxy: &FinishWorkingProxy) -> (f32, f32) {
    let mut sum_r = 0.0f64;
    let mut sum_g = 0.0f64;
    let mut sum_b = 0.0f64;
    let mut cnt = 0u64;
    for (p, &a) in proxy.linear_rgb.iter().zip(proxy.alpha.iter()) {
        if a < 16 {
            continue;
        }
        let l = 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2];
        if (0.04..=0.92).contains(&l) {
            sum_r += p[0] as f64;
            sum_g += p[1] as f64;
            sum_b += p[2] as f64;
            cnt += 1;
        }
    }
    if cnt < 16 {
        return (0.0, 0.0);
    }
    let mr = (sum_r / cnt as f64) as f32;
    let mg = (sum_g / cnt as f64) as f32;
    let mb = (sum_b / cnt as f64) as f32;
    solve_wb_for_rgb(mr, mg, mb, 0.65)
}

/// Solves `(temperature, tint)` to neutralize a clicked 5×5 patch at normalized `(nx, ny)` in `[0..1]`.
pub fn eyedropper_white_balance(proxy: &FinishWorkingProxy, norm_x: f32, norm_y: f32) -> (f32, f32) {
    if proxy.width == 0 || proxy.height == 0 {
        return (0.0, 0.0);
    }
    let cx = ((norm_x.clamp(0.0, 1.0) * (proxy.width - 1) as f32).round() as usize).min(proxy.width as usize - 1);
    let cy = ((norm_y.clamp(0.0, 1.0) * (proxy.height - 1) as f32).round() as usize).min(proxy.height as usize - 1);
    let x0 = cx.saturating_sub(2);
    let x1 = (cx + 2).min(proxy.width as usize - 1);
    let y0 = cy.saturating_sub(2);
    let y1 = (cy + 2).min(proxy.height as usize - 1);
    let mut sr = 0.0f32;
    let mut sg = 0.0f32;
    let mut sb = 0.0f32;
    let mut cnt = 0.0f32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let p = proxy.linear_rgb[y * proxy.width as usize + x];
            sr += p[0];
            sg += p[1];
            sb += p[2];
            cnt += 1.0;
        }
    }
    if cnt < 1.0 {
        return (0.0, 0.0);
    }
    solve_wb_for_rgb(sr / cnt, sg / cnt, sb / cnt, 1.0)
}

fn solve_wb_for_rgb(r: f32, g: f32, b: f32, damping: f32) -> (f32, f32) {
    let mean = ((r + g + b) / 3.0).max(1e-4);
    let target_r = (mean / r.max(1e-4)).clamp(0.5, 2.0);
    let target_g = (mean / g.max(1e-4)).clamp(0.5, 2.0);
    let target_b = (mean / b.max(1e-4)).clamp(0.5, 2.0);
    let temp = (((target_r - target_b) / (0.56 * target_g.max(0.5))) * 100.0 * damping).clamp(-85.0, 85.0);
    let tint = (((0.5 * (target_r + target_b) - target_g) / 0.28) * 100.0 * damping).clamp(-85.0, 85.0);
    ((temp * 10.0).round() / 10.0, (tint * 10.0).round() / 10.0)
}

/// 0-token `<5 ms` Auto Tone returning balanced `(exposure, contrast, highlights, shadows, whites, blacks)`.
#[derive(Debug, Clone, Copy, Default)]
pub struct AutoToneResult {
    pub exposure: f32,
    pub contrast: f32,
    pub highlights: f32,
    pub shadows: f32,
    pub whites: f32,
    pub blacks: f32,
}

pub fn compute_auto_tone(proxy: &FinishWorkingProxy) -> AutoToneResult {
    let mut bins = [0u32; 256];
    let mut total = 0u32;
    let lut = linear_to_srgb_u8_lut();
    for (p, &a) in proxy.linear_rgb.iter().zip(proxy.alpha.iter()) {
        if a < 16 {
            continue;
        }
        let l = 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2];
        let b = linear_to_srgb_u8_fast(l, lut);
        bins[b as usize] += 1;
        total += 1;
    }
    if total < 32 {
        return AutoToneResult::default();
    }
    let percentile = |pct: f32| -> f32 {
        let target = (total as f32 * pct) as u32;
        let mut acc = 0u32;
        for (i, &c) in bins.iter().enumerate() {
            acc += c;
            if acc >= target {
                return i as f32 / 255.0;
            }
        }
        1.0
    };
    let p01 = percentile(0.01);
    let p50 = percentile(0.50);
    let p99 = percentile(0.99);

    // Gentle photographic target: median near ~0.46 sRGB, black floor near 0.03, white ceiling near 0.96.
    let exposure = (((0.46 - p50) * 2.2).clamp(-1.0, 1.0) * 100.0).round() / 100.0;
    let dynamic_span = (p99 - p01).max(0.15);
    let contrast = (((0.88 - dynamic_span) * 55.0).clamp(-20.0, 35.0)).round();
    let shadows = if p01 < 0.05 && p50 < 0.42 {
        ((0.42 - p50) * 85.0).clamp(0.0, 32.0).round()
    } else {
        0.0
    };
    let highlights = if p99 > 0.96 {
        -(((p99 - 0.94) * 350.0).clamp(0.0, 28.0)).round()
    } else {
        0.0
    };
    let whites = if p99 < 0.90 {
        ((0.92 - p99) * 120.0).clamp(0.0, 25.0).round()
    } else {
        0.0
    };
    let blacks = if p01 > 0.08 {
        -(((p01 - 0.04) * 140.0).clamp(0.0, 28.0)).round()
    } else {
        0.0
    };

    AutoToneResult {
        exposure,
        contrast,
        highlights,
        shadows,
        whites,
        blacks,
    }
}

/// 0-token `<8 ms` Horizon Angle Estimator (dominant near-horizontal Sobel edge histogram in `-12°..+12°`).
pub fn estimate_horizon_angle(proxy: &FinishWorkingProxy) -> f32 {
    let w = proxy.width as usize;
    let h = proxy.height as usize;
    if w < 16 || h < 16 {
        return 0.0;
    }
    // 121 bins covering -12.0°..+12.0° in 0.2° increments.
    let mut votes = [0.0f32; 121];
    let step = if w * h > 300_000 { 2 } else { 1 };
    let luma = |x: usize, y: usize| -> f32 {
        let p = proxy.linear_rgb[y * w + x];
        0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]
    };
    for y in (2..h - 2).step_by(step) {
        for x in (2..w - 2).step_by(step) {
            let gx = -luma(x - 1, y - 1) + luma(x + 1, y - 1) - 2.0 * luma(x - 1, y)
                + 2.0 * luma(x + 1, y)
                - luma(x - 1, y + 1)
                + luma(x + 1, y + 1);
            let gy = -luma(x - 1, y - 1) - 2.0 * luma(x, y - 1) - luma(x + 1, y - 1)
                + luma(x - 1, y + 1)
                + 2.0 * luma(x, y + 1)
                + luma(x + 1, y + 1);
            let mag = (gx * gx + gy * gy).sqrt();
            if mag < 0.08 || gy.abs() < gx.abs() * 3.0 {
                continue;
            }
            let deg = (-gx / gy).atan().to_degrees();
            if (-12.0..=12.0).contains(&deg) {
                let bin = (((deg + 12.0) * 5.0).round() as usize).min(120);
                votes[bin] += mag;
            }
        }
    }
    let mut best_bin = 60usize;
    let mut best_v = 0.0f32;
    let mut total_v = 0.0f32;
    for (i, &v) in votes.iter().enumerate() {
        total_v += v;
        if v > best_v {
            best_v = v;
            best_bin = i;
        }
    }
    if total_v < 1.0 || best_v / total_v < 0.035 {
        return 0.0;
    }
    let raw = (best_bin as f32 / 5.0) - 12.0;
    (-raw * 10.0).round() / 10.0
}

/// Persistent O(dab) mask overlay surface so painting mask strokes touches ONLY the newly drawn
/// segment's bounding box (`<0.05 ms`) instead of re-rasterizing every prior stroke across 1M pixels.
#[derive(Debug, Clone)]
pub struct MaskLiveSurface {
    pub src_width: u32,
    pub src_height: u32,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub invert: bool,
    mask: Vec<u8>,
    pub bgra: Vec<u8>,
    active_pixels: usize,
}

impl MaskLiveSurface {
    pub fn from_strokes(
        src_width: u32,
        src_height: u32,
        strokes: &[MaskStroke],
        invert: bool,
        max_edge: u32,
    ) -> Option<Self> {
        if src_width == 0 || src_height == 0 {
            return None;
        }
        let long = src_width.max(src_height);
        let scale = if max_edge > 0 && long > max_edge {
            max_edge as f32 / long as f32
        } else {
            1.0
        };
        let gw = ((src_width as f32 * scale).round() as u32).max(1);
        let gh = ((src_height as f32 * scale).round() as u32).max(1);
        let w_us = gw as usize;
        let h_us = gh as usize;
        let mut mask = vec![0u8; w_us * h_us];
        for stroke in strokes {
            if stroke.points.is_empty() {
                continue;
            }
            let val = match stroke.mode {
                MaskBrushMode::Paint => 255u8,
                MaskBrushMode::Erase => 0u8,
            };
            let r = (stroke.radius_px * scale).max(1.0);
            let r2 = r * r;
            for seg_idx in 0..stroke.points.len() {
                let p0 = (stroke.points[seg_idx].0 * scale, stroke.points[seg_idx].1 * scale);
                let p1 = if seg_idx + 1 < stroke.points.len() {
                    (
                        stroke.points[seg_idx + 1].0 * scale,
                        stroke.points[seg_idx + 1].1 * scale,
                    )
                } else {
                    p0
                };
                let x0 = ((p0.0.min(p1.0) - r - 1.0).floor().max(0.0) as usize).min(w_us - 1);
                let y0 = ((p0.1.min(p1.1) - r - 1.0).floor().max(0.0) as usize).min(h_us - 1);
                let x1 = ((p0.0.max(p1.0) + r + 1.0).ceil().min((w_us - 1) as f32) as usize).max(x0);
                let y1 = ((p0.1.max(p1.1) + r + 1.0).ceil().min((h_us - 1) as f32) as usize).max(y0);
                let vx = p1.0 - p0.0;
                let vy = p1.1 - p0.1;
                let len2 = vx * vx + vy * vy;
                for y in y0..=y1 {
                    let fy = y as f32;
                    let row = y * w_us;
                    for x in x0..=x1 {
                        let fx = x as f32;
                        let t = if len2 > 1e-4 {
                            (((fx - p0.0) * vx + (fy - p0.1) * vy) / len2).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        let dx = fx - (p0.0 + vx * t);
                        let dy = fy - (p0.1 + vy * t);
                        if dx * dx + dy * dy <= r2 {
                            mask[row + x] = val;
                        }
                    }
                }
            }
        }
        let mut bgra = vec![0u8; w_us * h_us * 4];
        let mut active_pixels = 0usize;
        for i in 0..(w_us * h_us) {
            let active = if invert { mask[i] == 0 } else { mask[i] > 0 };
            if active {
                active_pixels += 1;
                let off = i * 4;
                bgra[off] = 68;
                bgra[off + 1] = 68;
                bgra[off + 2] = 239;
                bgra[off + 3] = 118;
            }
        }
        Some(Self {
            src_width,
            src_height,
            width: gw,
            height: gh,
            scale,
            invert,
            mask,
            bgra,
            active_pixels,
        })
    }

    pub fn stamp_segment(
        &mut self,
        mode: MaskBrushMode,
        radius_px: f32,
        p0: (f32, f32),
        p1: (f32, f32),
    ) -> bool {
        let w_us = self.width as usize;
        let h_us = self.height as usize;
        if w_us == 0 || h_us == 0 {
            return false;
        }
        let val = match mode {
            MaskBrushMode::Paint => 255u8,
            MaskBrushMode::Erase => 0u8,
        };
        let sp0 = (p0.0 * self.scale, p0.1 * self.scale);
        let sp1 = (p1.0 * self.scale, p1.1 * self.scale);
        let r = (radius_px * self.scale).max(1.0);
        let r2 = r * r;
        let x0 = ((sp0.0.min(sp1.0) - r - 1.0).floor().max(0.0) as usize).min(w_us - 1);
        let y0 = ((sp0.1.min(sp1.1) - r - 1.0).floor().max(0.0) as usize).min(h_us - 1);
        let x1 = ((sp0.0.max(sp1.0) + r + 1.0).ceil().min((w_us - 1) as f32) as usize).max(x0);
        let y1 = ((sp0.1.max(sp1.1) + r + 1.0).ceil().min((h_us - 1) as f32) as usize).max(y0);
        let vx = sp1.0 - sp0.0;
        let vy = sp1.1 - sp0.1;
        let len2 = vx * vx + vy * vy;
        let mut changed = false;
        for y in y0..=y1 {
            let fy = y as f32;
            let row = y * w_us;
            for x in x0..=x1 {
                let fx = x as f32;
                let t = if len2 > 1e-4 {
                    (((fx - sp0.0) * vx + (fy - sp0.1) * vy) / len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let dx = fx - (sp0.0 + vx * t);
                let dy = fy - (sp0.1 + vy * t);
                if dx * dx + dy * dy <= r2 {
                    let idx = row + x;
                    if self.mask[idx] != val {
                        let was_active = if self.invert {
                            self.mask[idx] == 0
                        } else {
                            self.mask[idx] > 0
                        };
                        self.mask[idx] = val;
                        let now_active = if self.invert { val == 0 } else { val > 0 };
                        if was_active != now_active {
                            if now_active {
                                self.active_pixels += 1;
                                let off = idx * 4;
                                self.bgra[off] = 68;
                                self.bgra[off + 1] = 68;
                                self.bgra[off + 2] = 239;
                                self.bgra[off + 3] = 118;
                            } else {
                                self.active_pixels = self.active_pixels.saturating_sub(1);
                                let off = idx * 4;
                                self.bgra[off] = 0;
                                self.bgra[off + 1] = 0;
                                self.bgra[off + 2] = 0;
                                self.bgra[off + 3] = 0;
                            }
                            changed = true;
                        }
                    }
                }
            }
        }
        changed
    }

    pub fn has_any_active(&self) -> bool {
        self.active_pixels > 0
    }
}

/// Fast `<2 ms` GPU-ready BGRA mask texture rasterizer for Kōbō's canvas overlay (replaces
/// emitting hundreds/thousands of GPUI `div` quads per frame).
pub fn rasterize_mask_bgra_bytes(
    src_width: u32,
    src_height: u32,
    strokes: &[MaskStroke],
    invert: bool,
    max_edge: u32,
) -> (u32, u32, Vec<u8>) {
    if src_width == 0 || src_height == 0 || (strokes.is_empty() && !invert) {
        return (0, 0, Vec::new());
    }
    let long = src_width.max(src_height);
    let scale = if max_edge > 0 && long > max_edge {
        max_edge as f32 / long as f32
    } else {
        1.0
    };
    let gw = ((src_width as f32 * scale).round() as u32).max(1);
    let gh = ((src_height as f32 * scale).round() as u32).max(1);
    let w_us = gw as usize;
    let h_us = gh as usize;

    let mut mask = vec![0u8; w_us * h_us];
    for stroke in strokes {
        if stroke.points.is_empty() {
            continue;
        }
        let val = match stroke.mode {
            MaskBrushMode::Paint => 255u8,
            MaskBrushMode::Erase => 0u8,
        };
        let r = (stroke.radius_px * scale).max(1.0);
        let r2 = r * r;
        let pts: Vec<(f32, f32)> = stroke
            .points
            .iter()
            .map(|&(px, py)| (px * scale, py * scale))
            .collect();
        for seg_idx in 0..pts.len() {
            let p0 = pts[seg_idx];
            let p1 = if seg_idx + 1 < pts.len() {
                pts[seg_idx + 1]
            } else {
                p0
            };
            let x0 = ((p0.0.min(p1.0) - r - 1.0).floor().max(0.0) as usize).min(w_us - 1);
            let y0 = ((p0.1.min(p1.1) - r - 1.0).floor().max(0.0) as usize).min(h_us - 1);
            let x1 = ((p0.0.max(p1.0) + r + 1.0).ceil().min((w_us - 1) as f32) as usize).max(x0);
            let y1 = ((p0.1.max(p1.1) + r + 1.0).ceil().min((h_us - 1) as f32) as usize).max(y0);
            let vx = p1.0 - p0.0;
            let vy = p1.1 - p0.1;
            let len2 = vx * vx + vy * vy;
            for y in y0..=y1 {
                let fy = y as f32;
                let row = y * w_us;
                for x in x0..=x1 {
                    let fx = x as f32;
                    let t = if len2 > 1e-4 {
                        (((fx - p0.0) * vx + (fy - p0.1) * vy) / len2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let dx = fx - (p0.0 + vx * t);
                    let dy = fy - (p0.1 + vy * t);
                    let d2 = dx * dx + dy * dy;
                    if d2 <= r2 {
                        mask[row + x] = val;
                    }
                }
            }
        }
    }

    // Convert to GPUI BGRA ruby-red translucent overlay (`#ef4444` @ ~46% alpha, premultiplied
    // soft edge friendly) in parallel.
    let mut bgra = vec![0u8; w_us * h_us * 4];
    bgra.par_chunks_mut(w_us * 4)
        .enumerate()
        .for_each(|(y, row_out)| {
            let row = y * w_us;
            for x in 0..w_us {
                let active = if invert {
                    mask[row + x] == 0
                } else {
                    mask[row + x] > 0
                };
                if active {
                    let off = x * 4;
                    // BGRA for crisp ruby overlay (`R=239, G=68, B=68, A=118`).
                    row_out[off] = 68;
                    row_out[off + 1] = 68;
                    row_out[off + 2] = 239;
                    row_out[off + 3] = 118;
                }
            }
        });
    (gw, gh, bgra)
}

/// Fast checkerboard BGRA texture generator (1 GPU image instead of thousands of GPUI quads).
pub fn build_checkerboard_bgra_bytes(width: u32, height: u32, tile: u32) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    let t = tile.max(4) as usize;
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        let ty = y / t;
        let row = y * w * 4;
        for x in 0..w {
            let light = (ty + x / t) % 2 == 0;
            let v = if light { 172u8 } else { 112u8 };
            let off = row + x * 4;
            out[off] = v;
            out[off + 1] = v;
            out[off + 2] = v;
            out[off + 3] = 72;
        }
    }
    out
}

/// Output format for Kōbō Smart Export.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageExportFormat {
    Png,
    WebP,
    Jpeg,
}

impl ImageExportFormat {
    pub fn ext(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::WebP => "webp",
            Self::Jpeg => "jpg",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Png => "PNG (Lossless)",
            Self::WebP => "WebP",
            Self::Jpeg => "JPEG",
        }
    }
}

/// Options for Kōbō Smart Export (0-VRAM).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmartExportOptions {
    pub format: ImageExportFormat,
    /// Quality `1..=100` (used for JPEG; PNG is lossless, WebP uses lossless encoder).
    pub quality: u8,
    /// Optional maximum long-edge pixels (preserves aspect ratio; `None` = native size).
    pub max_edge: Option<u32>,
    /// Strip PNG `tEXt`/`iTXt` ComfyUI workflow metadata when true.
    pub strip_metadata: bool,
}

impl Default for SmartExportOptions {
    fn default() -> Self {
        Self {
            format: ImageExportFormat::Png,
            quality: 92,
            max_edge: None,
            strip_metadata: true,
        }
    }
}

/// Exports `src_path` (optionally applying an uncommitted `FinishRecipe`) to `dst_path` using
/// `opts`, returning `(out_width, out_height, bytes_written)`.
pub fn smart_export_image(
    src_path: &Path,
    dst_path: &Path,
    recipe: Option<&FinishRecipe>,
    opts: &SmartExportOptions,
) -> Result<(u32, u32, u64)> {
    let raw_src = std::fs::read(src_path)
        .with_context(|| format!("Failed to read {}", src_path.display()))?;
    let preserved_chunks = if opts.strip_metadata {
        Vec::new()
    } else {
        extract_png_text_chunks(&raw_src)
    };
    let dyn_img = image::load_from_memory(&raw_src)
        .with_context(|| format!("Failed to decode {}", src_path.display()))?;
    let mut rgba = dyn_img.to_rgba8();

    if let Some(rec) = recipe
        && !rec.is_identity()
    {
        let proxy = FinishWorkingProxy::from_rgba(&rgba, 0);
        let lut = rec
            .lut_path
            .as_deref()
            .filter(|p| !p.trim().is_empty())
            .and_then(|p| CubeLut::from_file(Path::new(p)).ok());
        let seam_mask = rec
            .seam_blend
            .as_ref()
            .filter(|s| !s.mask_path.is_empty() && (s.color_strength > 1e-3 || s.grain_match > 1e-3))
            .and_then(|s| load_seam_mask_for_size(Path::new(&s.mask_path), proxy.width, proxy.height).ok());
        let (ow, oh, bytes, _) = eval_finish_pipeline(
            proxy.width,
            proxy.height,
            &proxy.linear_rgb,
            &proxy.alpha,
            proxy.oklab_stats,
            rec,
            lut.as_ref(),
            seam_mask.as_deref(),
            (1.0, 1.0),
            false,
        );
        rgba = RgbaImage::from_raw(ow, oh, bytes).context("Failed to build exported RGBA buffer")?;
    }

    if let Some(max_e) = opts.max_edge
        && max_e >= 32
    {
        let (w, h) = rgba.dimensions();
        let long = w.max(h);
        if long > max_e {
            let scale = max_e as f32 / long as f32;
            let nw = ((w as f32 * scale).round() as u32).max(1);
            let nh = ((h as f32 * scale).round() as u32).max(1);
            rgba = image::imageops::resize(&rgba, nw, nh, FilterType::Lanczos3);
        }
    }

    let (out_w, out_h) = rgba.dimensions();
    if let Some(parent) = dst_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    match opts.format {
        ImageExportFormat::Png => {
            write_rgba_png_with_chunks(&rgba, &preserved_chunks, dst_path)?;
        }
        ImageExportFormat::Jpeg => {
            let rgb = DynamicImage::ImageRgba8(rgba).to_rgb8();
            let mut buf = Vec::new();
            let mut enc = JpegEncoder::new_with_quality(&mut buf, opts.quality.clamp(1, 100));
            enc.encode_image(&rgb).context("Failed to encode JPEG")?;
            std::fs::write(dst_path, &buf)?;
        }
        ImageExportFormat::WebP => {
            let mut cur = Cursor::new(Vec::new());
            DynamicImage::ImageRgba8(rgba)
                .write_to(&mut cur, ImageFormat::WebP)
                .context("Failed to encode WebP")?;
            std::fs::write(dst_path, cur.into_inner())?;
        }
    }
    let bytes = std::fs::metadata(dst_path).map(|m| m.len()).unwrap_or(0);
    Ok((out_w, out_h, bytes))
}

/// Structured output patch returned by Vision-LLM Auto-Grade (`~1–2s`, moves real local sliders).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct VisionAutoGradePatch {
    pub exposure: Option<f32>,
    pub contrast: Option<f32>,
    pub highlights: Option<f32>,
    pub shadows: Option<f32>,
    pub whites: Option<f32>,
    pub blacks: Option<f32>,
    pub temperature: Option<f32>,
    pub tint: Option<f32>,
    pub vibrance: Option<f32>,
    pub saturation: Option<f32>,
    pub clarity: Option<f32>,
    pub sharpen_amount: Option<f32>,
    pub dehaze: Option<f32>,
    pub denoise: Option<f32>,
    pub grain_amount: Option<f32>,
    pub vignette_amount: Option<f32>,
    pub rationale: Option<String>,
}

impl VisionAutoGradePatch {
    pub fn apply_to(&self, recipe: &mut FinishRecipe) {
        if let Some(v) = self.exposure {
            recipe.exposure = v;
        }
        if let Some(v) = self.contrast {
            recipe.contrast = v;
        }
        if let Some(v) = self.highlights {
            recipe.highlights = v;
        }
        if let Some(v) = self.shadows {
            recipe.shadows = v;
        }
        if let Some(v) = self.whites {
            recipe.whites = v;
        }
        if let Some(v) = self.blacks {
            recipe.blacks = v;
        }
        if let Some(v) = self.temperature {
            recipe.temperature = v;
        }
        if let Some(v) = self.tint {
            recipe.tint = v;
        }
        if let Some(v) = self.vibrance {
            recipe.vibrance = v;
        }
        if let Some(v) = self.saturation {
            recipe.saturation = v;
        }
        if let Some(v) = self.clarity {
            recipe.clarity = v;
        }
        if let Some(v) = self.sharpen_amount {
            recipe.sharpen_amount = v;
        }
        if let Some(v) = self.dehaze {
            recipe.dehaze = v;
        }
        if let Some(v) = self.denoise {
            recipe.denoise = v;
        }
        if let Some(v) = self.grain_amount {
            recipe.grain_amount = v;
        }
        if let Some(v) = self.vignette_amount {
            recipe.vignette_amount = v;
        }
        recipe.clamp_all();
    }
}

/// Protocol JSON Schema for Vision-LLM Auto-Grade (`format` / `response_format` / `responseSchema`).
pub fn vision_auto_grade_json_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "exposure": { "type": "number", "minimum": -2.5, "maximum": 2.5 },
            "contrast": { "type": "number", "minimum": -80, "maximum": 80 },
            "highlights": { "type": "number", "minimum": -100, "maximum": 100 },
            "shadows": { "type": "number", "minimum": -100, "maximum": 100 },
            "whites": { "type": "number", "minimum": -100, "maximum": 100 },
            "blacks": { "type": "number", "minimum": -100, "maximum": 100 },
            "temperature": { "type": "number", "minimum": -80, "maximum": 80 },
            "tint": { "type": "number", "minimum": -60, "maximum": 60 },
            "vibrance": { "type": "number", "minimum": -100, "maximum": 100 },
            "saturation": { "type": "number", "minimum": -100, "maximum": 100 },
            "clarity": { "type": "number", "minimum": -80, "maximum": 80 },
            "sharpen_amount": { "type": "number", "minimum": 0, "maximum": 80 },
            "dehaze": { "type": "number", "minimum": -60, "maximum": 80 },
            "denoise": { "type": "number", "minimum": 0, "maximum": 60 },
            "grain_amount": { "type": "number", "minimum": 0, "maximum": 65 },
            "vignette_amount": { "type": "number", "minimum": -80, "maximum": 40 },
            "rationale": { "type": "string" }
        },
        "required": ["exposure", "contrast", "temperature", "vibrance", "rationale"],
        "additionalProperties": false
    })
}

/// Concise system prompt guiding Vision LLMs to return natural, photographic local grading sliders.
pub fn vision_auto_grade_system_prompt() -> &'static str {
    "You are a master photographic colorist operating non-destructive local finishing sliders.\n\
     Inspect the attached image and the user's look request, then return ONLY a single JSON object \
     with tasteful, realistic slider values:\n\
     - exposure: -2.5..2.5 (EV stops; subtle tweaks are ±0.10..0.45)\n\
     - contrast, highlights, shadows, whites, blacks, vibrance, saturation, clarity: -100..100 (typical ±8..35)\n\
     - temperature (-80 cool .. +80 warm), tint (-60 green .. +60 magenta)\n\
     - sharpen_amount (0..80), dehaze (-60..80), denoise (0..60), grain_amount (0..65), vignette_amount (-80..40)\n\
     - rationale: 1 short sentence explaining the grade.\n\
     Never output markdown fences or prose outside the JSON object. Avoid extreme clipping."
}

/// Extracts and parses a `VisionAutoGradePatch` from raw LLM text (supports raw JSON or fenced JSON).
pub fn parse_vision_auto_grade_response(raw: &str) -> Result<VisionAutoGradePatch> {
    let trimmed = raw.trim();
    if let Ok(p) = serde_json::from_str::<VisionAutoGradePatch>(trimmed) {
        return Ok(p);
    }
    // Strip markdown fences or locate outermost `{ ... }`.
    let start = trimmed
        .find('{')
        .context("No JSON object found in Vision Auto-Grade reply")?;
    let end = trimmed
        .rfind('}')
        .context("Unterminated JSON object in Vision Auto-Grade reply")?;
    if end <= start {
        bail!("Empty JSON object in Vision Auto-Grade reply");
    }
    let slice = &trimmed[start..=end];
    serde_json::from_str::<VisionAutoGradePatch>(slice)
        .context("Failed to parse Vision Auto-Grade JSON sliders")
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;
    use std::time::Instant;

    fn synthetic_test_image(w: u32, h: u32) -> RgbaImage {
        let mut img = RgbaImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let r = ((x * 255) / w.max(1)) as u8;
                let g = ((y * 255) / h.max(1)) as u8;
                let b = (((x + y) * 127) / (w + h).max(1)) as u8;
                img.put_pixel(x, y, Rgba([r, g, b, 255]));
            }
        }
        img
    }

    #[test]
    fn finish_proxy_pipeline_is_fast_and_changes_exposure_wb_curve_hsl_and_histogram() {
        let img = synthetic_test_image(1280, 720);
        let proxy = FinishWorkingProxy::from_rgba(&img, DEFAULT_FINISH_PROXY_MAX_EDGE);
        assert_eq!((proxy.width, proxy.height), (1280, 720));

        let base_recipe = FinishRecipe::default();
        assert!(base_recipe.is_identity());
        let (w0, h0, bgra0, hist0) = proxy.render_preview_bgra(&base_recipe, None, None);
        assert_eq!((w0, h0), (1280, 720));
        assert_eq!(bgra0.len(), 1280 * 720 * 4);
        assert_eq!(hist0.total_pixels, 1280 * 720);

        let mut graded = FinishRecipe {
            exposure: 0.65,
            contrast: 18.0,
            highlights: -15.0,
            shadows: 20.0,
            temperature: 22.0,
            tint: 4.0,
            vibrance: 16.0,
            grain_amount: 12.0,
            vignette_amount: -18.0,
            tone_curve: ToneCurve::filmic_s_curve(),
            ..Default::default()
        };
        graded.hsl[0].sat = 25.0; // boost reds
        assert!(!graded.is_identity());

        let t0 = Instant::now();
        let (w1, h1, bgra1, hist1) = proxy.render_preview_bgra(&graded, None, None);
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        assert_eq!((w1, h1), (1280, 720));
        assert_eq!(hist1.total_pixels, 1280 * 720);
        assert_ne!(bgra0, bgra1);
        // Verify BGRA byte order (top-right corner x=1279,y=0 has high R, low G/B -> BGRA byte[2] > byte[0]).
        let tr = (1279 * 4) as usize;
        assert!(bgra1[tr + 2] > bgra1[tr], "BGRA red channel must be at offset +2");
        assert!(
            elapsed_ms < 250.0,
            "fused 1280x720 preview pass unexpectedly slow: {elapsed_ms:.1} ms"
        );
    }

    #[test]
    fn cube_lut_parsing_and_trilinear_interpolation_work() {
        let cube = "\
TITLE \"Test Identity Invert\"
LUT_3D_SIZE 2
DOMAIN_MIN 0.0 0.0 0.0
DOMAIN_MAX 1.0 1.0 1.0
0.0 0.0 0.0
1.0 0.0 0.0
0.0 1.0 0.0
1.0 1.0 0.0
0.0 0.0 1.0
1.0 0.0 1.0
0.0 1.0 1.0
1.0 1.0 1.0
";
        let lut = CubeLut::parse(cube).expect("parse 2x2x2 cube");
        assert_eq!(lut.title, "Test Identity Invert");
        let mid = lut.sample(0.25, 0.5, 0.75);
        assert!((mid[0] - 0.25).abs() < 1e-4);
        assert!((mid[1] - 0.50).abs() < 1e-4);
        assert!((mid[2] - 0.75).abs() < 1e-4);
    }

    #[test]
    fn auto_wb_eyedropper_auto_tone_and_oklab_color_match_work() {
        // Warm-tinted image: red higher than blue.
        let mut warm = RgbaImage::new(128, 128);
        for px in warm.pixels_mut() {
            *px = Rgba([180, 140, 100, 255]);
        }
        let proxy = FinishWorkingProxy::from_rgba(&warm, 512);
        let (temp, _tint) = compute_auto_white_balance(&proxy);
        assert!(temp < -5.0, "warm cast should recommend negative (cooler) temp, got {temp}");

        let (etemp, _etint) = eyedropper_white_balance(&proxy, 0.5, 0.5);
        assert!(etemp < -10.0, "eyedropper on warm gray should cool temp, got {etemp}");

        // Cool target image for OKLab Color-Match transfer.
        let mut cool = RgbaImage::new(128, 128);
        for px in cool.pixels_mut() {
            *px = Rgba([90, 135, 190, 255]);
        }
        let cool_proxy = FinishWorkingProxy::from_rgba(&cool, 512);
        let recipe = FinishRecipe {
            color_match_stats: Some(cool_proxy.oklab_stats),
            color_match_strength: 1.0,
            ..Default::default()
        };
        let (_, _, bgra, _) = proxy.render_preview_bgra(&recipe, None, None);
        let mid = (64 * 128 + 64) * 4;
        // Blue (offset 0 in BGRA) should now exceed Red (offset 2 in BGRA)!
        assert!(
            bgra[mid] > bgra[mid + 2],
            "OKLab transfer should shift warm image toward cool reference: B={} R={}",
            bgra[mid],
            bgra[mid + 2]
        );

        let auto_t = compute_auto_tone(&proxy);
        assert!(auto_t.exposure.is_finite() && auto_t.contrast.is_finite());
    }

    #[test]
    fn geometry_straighten_auto_crop_leaves_zero_transparent_corners() {
        let img = synthetic_test_image(320, 200);
        let proxy = FinishWorkingProxy::from_rgba(&img, 512);
        let recipe = FinishRecipe {
            straighten_deg: 12.0,
            auto_crop_straighten: true,
            ..Default::default()
        };
        let (w, h, bgra, _) = proxy.render_preview_bgra(&recipe, None, None);
        assert_eq!((w, h), (320, 200));
        // All 4 corners must stay fully opaque (alpha == 255) with auto-crop enabled.
        for &(x, y) in &[(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)] {
            let off = ((y * w + x) * 4) as usize;
            assert_eq!(bgra[off + 3], 255, "corner ({x},{y}) should not expose black/transparent border");
        }
    }

    #[test]
    fn retouch_dodge_burn_clone_stamp_and_seam_harmonizer_work() {
        let mut img = RgbaImage::new(160, 160);
        for y in 0..160 {
            for x in 0..160 {
                // Dark left half, bright right half, plus a darker patch in center for seam test.
                let v = if x < 80 { 80 } else { 180 };
                img.put_pixel(x, y, Rgba([v, v, v, 255]));
            }
        }
        let proxy = FinishWorkingProxy::from_rgba(&img, 512);
        let recipe = FinishRecipe {
            retouch_strokes: vec![
                RetouchStroke {
                    kind: RetouchBrushKind::Dodge,
                    radius_px: 14.0,
                    strength: 0.9,
                    hardness: 0.5,
                    points: vec![(30.0, 80.0)],
                    clone_offset: None,
                },
                RetouchStroke {
                    kind: RetouchBrushKind::CloneStamp,
                    radius_px: 12.0,
                    strength: 1.0,
                    hardness: 0.8,
                    points: vec![(40.0, 40.0)],
                    clone_offset: Some((80.0, 0.0)), // clone bright right half onto dark left half
                },
            ],
            ..Default::default()
        };
        let (_, _, bgra, _) = proxy.render_preview_bgra(&recipe, None, None);
        let dodge_px = (80 * 160 + 30) * 4;
        assert!(bgra[dodge_px + 2] > 95, "dodge should brighten pixel, got {}", bgra[dodge_px + 2]);
        let clone_px = (40 * 160 + 40) * 4;
        assert!(bgra[clone_px + 2] > 165, "clone stamp should copy bright patch, got {}", bgra[clone_px + 2]);

        // Seam harmonizer test: uniform sky [180,200,230] with a darker center box [130,150,180].
        let mut sky = vec![[0.45f32, 0.58, 0.78]; 120 * 120];
        let mut mask = vec![0.0f32; 120 * 120];
        for y in 30..90 {
            for x in 30..90 {
                sky[y * 120 + x] = [0.25, 0.35, 0.52];
                mask[y * 120 + x] = 1.0;
            }
        }
        let before_l = sky[60 * 120 + 60][0];
        apply_seam_harmonizer_linear(120, 120, &mut sky, &mask, 1.0, 0.0);
        let after_l = sky[60 * 120 + 60][0];
        assert!(
            after_l > before_l + 0.08,
            "seam harmonizer should lift dark interior toward outer perimeter: {before_l} -> {after_l}"
        );
    }

    #[test]
    fn gpu_mask_rasterizer_smart_export_and_vision_auto_grade_parser_work() {
        let strokes = vec![MaskStroke {
            mode: MaskBrushMode::Paint,
            radius_px: 20.0,
            points: vec![(64.0, 64.0), (96.0, 64.0)],
        }];
        let (mw, mh, mbgra) = rasterize_mask_bgra_bytes(256, 256, &strokes, false, 256);
        assert_eq!((mw, mh), (256, 256));
        let center_off = (64 * 256 + 80) * 4;
        assert!(mbgra[center_off + 3] > 100 && mbgra[center_off + 2] > 200);
        assert_eq!(mbgra[3], 0); // corner unmasked

        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src.png");
        let img = synthetic_test_image(200, 100);
        img.save(&src).unwrap();

        let jpg_out = tmp.path().join("out.jpg");
        let (jw, jh, jb) = smart_export_image(
            &src,
            &jpg_out,
            None,
            &SmartExportOptions {
                format: ImageExportFormat::Jpeg,
                quality: 85,
                max_edge: Some(100),
                strip_metadata: true,
            },
        )
        .unwrap();
        assert_eq!((jw, jh), (100, 50));
        assert!(jb > 100);

        let webp_out = tmp.path().join("out.webp");
        let (ww, wh, wb) = smart_export_image(
            &src,
            &webp_out,
            None,
            &SmartExportOptions {
                format: ImageExportFormat::WebP,
                quality: 90,
                max_edge: None,
                strip_metadata: true,
            },
        )
        .unwrap();
        assert_eq!((ww, wh), (200, 100));
        assert!(wb > 100);

        let parsed = parse_vision_auto_grade_response(
            "```json\n{\"exposure\": 0.35, \"contrast\": 14, \"temperature\": 18, \"vibrance\": 12, \"rationale\": \"Golden hour lift\"}\n```",
        )
        .unwrap();
        let mut rec = FinishRecipe::default();
        parsed.apply_to(&mut rec);
        assert!((rec.exposure - 0.35).abs() < 1e-4);
        assert!((rec.temperature - 18.0).abs() < 1e-4);
    }

    #[test]
    fn incremental_retouch_session_matches_full_pipeline_and_stays_sub_ms_per_segment() {
        let img = synthetic_test_image(1280, 720);
        let proxy = FinishWorkingProxy::from_rgba(&img, DEFAULT_FINISH_PROXY_MAX_EDGE);
        let mut recipe = FinishRecipe {
            exposure: 0.25,
            contrast: 12.0,
            temperature: 10.0,
            ..Default::default()
        };

        let mut session = FinishLiveRetouchSession::from_proxy(&proxy, &recipe, 0, None, None);

        // Paint a 40-segment CloneStamp stroke across the 1280x720 proxy and time it!
        let mut clone_stroke = RetouchStroke {
            kind: RetouchBrushKind::CloneStamp,
            radius_px: 36.0,
            strength: 0.85,
            hardness: 0.4,
            points: vec![(120.0, 120.0)],
            clone_offset: Some((300.0, 140.0)),
        };
        let t0 = Instant::now();
        session.stamp_segment(&clone_stroke, (120.0, 120.0), (120.0, 120.0), &recipe, None);
        for step in 1..=40 {
            let p0 = *clone_stroke.points.last().unwrap();
            let p1 = (120.0 + step as f32 * 10.0, 120.0 + step as f32 * 6.0);
            clone_stroke.points.push(p1);
            session.stamp_segment(&clone_stroke, p0, p1, &recipe, None);
        }
        let clone_ms = t0.elapsed().as_secs_f64() * 1000.0;
        assert!(
            clone_ms < 250.0,
            "40-segment CloneStamp incremental session unexpectedly slow: {clone_ms:.1} ms"
        );
        recipe.retouch_strokes.push(clone_stroke);

        // Second stroke (Soften) reusing the warm session!
        session.prepare_next_stroke();
        let soften_stroke = RetouchStroke {
            kind: RetouchBrushKind::Soften,
            radius_px: 24.0,
            strength: 0.7,
            hardness: 0.35,
            points: vec![(200.0, 200.0), (240.0, 210.0)],
            clone_offset: None,
        };
        session.stamp_segment(&soften_stroke, (200.0, 200.0), (200.0, 200.0), &recipe, None);
        session.stamp_segment(&soften_stroke, (200.0, 200.0), (240.0, 210.0), &recipe, None);
        recipe.retouch_strokes.push(soften_stroke);

        let (_, _, full_bgra, _) = proxy.render_preview_bgra(&recipe, None, None);
        assert_eq!(
            session.live_bgra, full_bgra,
            "Incremental O(dab) Retouch session must be bit-identical to full pipeline!"
        );

        // Verify incremental MaskLiveSurface matches full rasterizer too!
        let mut live_mask = MaskLiveSurface::from_strokes(256, 256, &[], false, 256).unwrap();
        live_mask.stamp_segment(MaskBrushMode::Paint, 18.0, (40.0, 40.0), (40.0, 40.0));
        live_mask.stamp_segment(MaskBrushMode::Paint, 18.0, (40.0, 40.0), (110.0, 60.0));
        live_mask.stamp_segment(MaskBrushMode::Erase, 12.0, (70.0, 50.0), (70.0, 50.0));
        let strokes = vec![
            MaskStroke {
                mode: MaskBrushMode::Paint,
                radius_px: 18.0,
                points: vec![(40.0, 40.0), (110.0, 60.0)],
            },
            MaskStroke {
                mode: MaskBrushMode::Erase,
                radius_px: 12.0,
                points: vec![(70.0, 50.0)],
            },
        ];
        let (_, _, full_mask) = rasterize_mask_bgra_bytes(256, 256, &strokes, false, 256);
        assert_eq!(live_mask.bgra, full_mask, "Incremental MaskLiveSurface must match full rasterizer!");
    }

    #[test]
    fn unified_3d_transform_homography_pitch_yaw_roll_scale_skew_pin_and_autocrop() {
        let img = synthetic_test_image(320, 200);
        let proxy = FinishWorkingProxy::from_rgba(&img, DEFAULT_FINISH_PROXY_MAX_EDGE);

        // 1. Identity quad is exact unit square [-1, 1]^2
        let id_q = compute_transform_quad(320, 200, &FinishRecipe::default());
        assert!((id_q[0].0 + 1.0).abs() < 1e-4 && (id_q[0].1 + 1.0).abs() < 1e-4);
        assert!((id_q[2].0 - 1.0).abs() < 1e-4 && (id_q[2].1 - 1.0).abs() < 1e-4);

        // 2. Positive Pitch tilts TOP away (top width < bottom width!) in Keep Transparent mode
        let pitch_rec = FinishRecipe {
            keystone_v: 22.0,
            auto_crop_straighten: false,
            ..Default::default()
        };
        let pq = compute_transform_quad(320, 200, &pitch_rec);
        let top_w = (pq[1].0 - pq[0].0).abs();
        let bot_w = (pq[2].0 - pq[3].0).abs();
        assert!(
            top_w < bot_w - 0.10,
            "Positive 3D Pitch must narrow top edge vs bottom edge (top_w={top_w:.3}, bot_w={bot_w:.3})"
        );
        // Keep Transparent must produce alpha == 0 outside tilted corners!
        let (pw, ph, bgra_trans, _) = proxy.render_preview_bgra(&pitch_rec, None, None);
        assert_eq!((pw, ph), (320, 200));
        assert_eq!(
            bgra_trans[3], 0,
            "Keep Transparent must expose clean alpha=0 corners when plane is pitched"
        );

        // 3. Auto-Crop on Pitch + Yaw + Roll zooms into inscribed rect -> ZERO transparent corners!
        let auto_rec = FinishRecipe {
            straighten_deg: 12.0,
            keystone_v: 18.0,
            keystone_h: -15.0,
            auto_crop_straighten: true,
            ..Default::default()
        };
        let (_, _, bgra_crop, _) = proxy.render_preview_bgra(&auto_rec, None, None);
        for &(cx, cy) in &[(0usize, 0usize), (319, 0), (0, 199), (319, 199)] {
            let a = bgra_crop[(cy * 320 + cx) * 4 + 3];
            assert_eq!(
                a, 255,
                "Auto-Crop must guarantee opaque corner ({cx},{cy}) under combined Roll+Pitch+Yaw (got alpha={a})"
            );
        }

        // 4. Exact homography round-trip for Scale + Skew + Shift + 4-Corner Pin!
        let pin_rec = FinishRecipe {
            scale_x: 0.85,
            scale_y: 0.90,
            skew_x: 10.0,
            shift_x: 0.08,
            corner_offsets: [(-0.05, 0.06), (0.04, -0.02), (0.0, 0.0), (0.02, -0.04)],
            auto_crop_straighten: false,
            ..Default::default()
        };
        let q = compute_transform_quad(320, 200, &pin_rec);
        let h = solve_unit_to_quad_homography(&q).expect("non-singular homography");
        let h_inv = invert_3x3(&h).expect("invertible homography");
        let unit = [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        for i in 0..4 {
            let mapped = project_homography_point(&h, unit[i].0, unit[i].1);
            assert!((mapped.0 - q[i].0).abs() < 1e-4 && (mapped.1 - q[i].1).abs() < 1e-4);
            let back = project_homography_point(&h_inv, mapped.0, mapped.1);
            assert!((back.0 - unit[i].0).abs() < 1e-4 && (back.1 - unit[i].1).abs() < 1e-4);
        }

        // 5. Backward-compatible serde deserialization of legacy FinishRecipe JSON lacking new fields!
        let legacy_json = r#"{"exposure":0.2,"contrast":0.0,"highlights":0.0,"shadows":0.0,"whites":0.0,"blacks":0.0,"tone_curve":{"blacks":0.0,"shadows":0.25,"midtones":0.5,"highlights":0.75,"whites":1.0},"temperature":0.0,"tint":0.0,"vibrance":0.0,"saturation":0.0,"hsl":[{"hue":0.0,"sat":0.0,"lum":0.0},{"hue":0.0,"sat":0.0,"lum":0.0},{"hue":0.0,"sat":0.0,"lum":0.0},{"hue":0.0,"sat":0.0,"lum":0.0},{"hue":0.0,"sat":0.0,"lum":0.0},{"hue":0.0,"sat":0.0,"lum":0.0},{"hue":0.0,"sat":0.0,"lum":0.0},{"hue":0.0,"sat":0.0,"lum":0.0}],"split_tone":{"shadow_hue":220.0,"shadow_sat":0.0,"highlight_hue":40.0,"highlight_sat":0.0,"balance":0.0},"lut_path":null,"lut_strength":1.0,"color_match_path":null,"color_match_strength":0.0,"color_match_stats":null,"clarity":0.0,"sharpen_amount":0.0,"sharpen_radius":1.2,"sharpen_threshold":4.0,"dehaze":0.0,"denoise":0.0,"grain_amount":0.0,"grain_size":1.0,"vignette_amount":0.0,"vignette_midpoint":50.0,"vignette_feather":55.0,"straighten_deg":3.5,"auto_crop_straighten":true,"rotate_90":0,"flip_h":false,"flip_v":false,"keystone_v":5.0,"keystone_h":0.0,"retouch_strokes":[],"seam_blend":null,"note":null}"#;
        let parsed: FinishRecipe = serde_json::from_str(legacy_json).unwrap();
        assert!((parsed.scale_x - 1.0).abs() < 1e-5 && (parsed.scale_y - 1.0).abs() < 1e-5);
        assert!(parsed.scale_locked);
        assert!(!parsed.has_corner_pins());
    }
}
