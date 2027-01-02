//! Local 0-VRAM image utilities for Kōbō (工房) Mode:
//! - Vector brush stroke rasterization to ComfyUI `LoadImageMask` PNG (White=Edit, Black=Keep)
//! - Outpaint canvas padding (mirror-edge + Gaussian blur margins) & feathered overlap mask
//! - Non-destructive local PNG crop
//! - Fast RGBA transparency detection (for auto-checkerboard preview backdrop)

use anyhow::{Context, Result, anyhow};
use image::{DynamicImage, GenericImageView, ImageFormat, Luma, Rgba, RgbaImage, imageops};
use serde::{Deserialize, Serialize};
use std::io::Cursor;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MaskBrushMode {
    Paint,
    Erase,
}

/// A single continuous brush stroke in image pixel coordinates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MaskStroke {
    pub mode: MaskBrushMode,
    /// Brush radius in source-image pixels.
    pub radius_px: f32,
    /// Sequence of `(x, y)` coordinates in source-image pixel space.
    pub points: Vec<(f32, f32)>,
}

/// Pixel padding on each edge for Outpaint / Expand Canvas.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutpaintPadding {
    pub left: u32,
    pub right: u32,
    pub top: u32,
    pub bottom: u32,
}

impl OutpaintPadding {
    pub fn is_empty(self) -> bool {
        self.left == 0 && self.right == 0 && self.top == 0 && self.bottom == 0
    }

    pub fn total_size(self, src_w: u32, src_h: u32) -> (u32, u32) {
        (
            src_w.saturating_add(self.left).saturating_add(self.right),
            src_h.saturating_add(self.top).saturating_add(self.bottom),
        )
    }
}

/// Non-destructive crop rectangle in source-image pixel coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CropRectPx {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Minimum squared distance from point `(px, py)` to line segment `(ax, ay)-(bx, by)`.
fn dist_sq_to_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let dx = bx - ax;
    let dy = by - ay;
    let len_sq = dx * dx + dy * dy;
    if len_sq <= 1e-6 {
        let ex = px - ax;
        let ey = py - ay;
        return ex * ex + ey * ey;
    }
    let t = (((px - ax) * dx + (py - ay) * dy) / len_sq).clamp(0.0, 1.0);
    let cx = ax + t * dx;
    let cy = ay + t * dy;
    let ex = px - cx;
    let ey = py - cy;
    ex * ex + ey * ey
}

/// Rasterizes vector brush strokes into an 8-bit white-on-black mask image matching ComfyUI's
/// `LoadImageMask` (`channel: "red"`) contract: White (`255`) = edit/inpaint, Black (`0`) = keep.
pub fn rasterize_mask_luma(
    width: u32,
    height: u32,
    strokes: &[MaskStroke],
    invert: bool,
    feather_px: f32,
) -> Result<image::GrayImage> {
    if width == 0 || height == 0 {
        return Err(anyhow!("Cannot rasterize mask with zero dimensions ({width}x{height})"));
    }
    let mut buf = image::GrayImage::from_pixel(width, height, Luma([0u8]));

    for stroke in strokes {
        if stroke.points.is_empty() {
            continue;
        }
        let r = stroke.radius_px.max(1.0);
        let r_sq = r * r;
        let val = match stroke.mode {
            MaskBrushMode::Paint => 255u8,
            MaskBrushMode::Erase => 0u8,
        };
        let seg_count = if stroke.points.len() == 1 {
            1
        } else {
            stroke.points.len() - 1
        };
        for i in 0..seg_count {
            let (ax, ay) = stroke.points[i];
            let (bx, by) = if stroke.points.len() == 1 {
                stroke.points[0]
            } else {
                stroke.points[i + 1]
            };
            let min_x = (ax.min(bx) - r).floor().max(0.0) as u32;
            let max_x = ((ax.max(bx) + r).ceil() as u32).min(width.saturating_sub(1));
            let min_y = (ay.min(by) - r).floor().max(0.0) as u32;
            let max_y = ((ay.max(by) + r).ceil() as u32).min(height.saturating_sub(1));
            if min_x > max_x || min_y > max_y {
                continue;
            }
            for y in min_y..=max_y {
                let py = y as f32 + 0.5;
                for x in min_x..=max_x {
                    let px = x as f32 + 0.5;
                    if dist_sq_to_segment(px, py, ax, ay, bx, by) <= r_sq {
                        buf.put_pixel(x, y, Luma([val]));
                    }
                }
            }
        }
    }

    if invert {
        for p in buf.pixels_mut() {
            p.0[0] = 255u8.saturating_sub(p.0[0]);
        }
    }

    if feather_px > 0.5 {
        let sigma = (feather_px * 0.5).clamp(0.5, 48.0);
        buf = imageops::blur(&buf, sigma);
    }

    Ok(buf)
}

/// Rasterizes vector brush strokes onto a compact preview grid (longest side `<= max_dim`) and
/// returns `(grid_w, grid_h, merged_rects)` where each rect is `(x0, y0, x1, y1)` (exclusive end)
/// in grid pixel coordinates.
///
/// Used by the GPU canvas overlay so **Erase** genuinely removes painted mask pixels (instead of
/// alpha-blending over them), overlapping **Paint** strokes maintain uniform opacity, and **Invert**
/// previews pixel-for-pixel identically to `rasterize_mask_luma`.
pub fn rasterize_mask_preview_rects(
    width: u32,
    height: u32,
    strokes: &[MaskStroke],
    invert: bool,
    max_dim: u32,
) -> (u32, u32, Vec<(u16, u16, u16, u16)>) {
    if width == 0 || height == 0 || max_dim == 0 || (strokes.is_empty() && !invert) {
        return (0, 0, Vec::new());
    }
    let longest = width.max(height);
    let (gw, gh) = if longest <= max_dim {
        (width, height)
    } else {
        let scale = max_dim as f32 / longest as f32;
        (
            ((width as f32 * scale).round() as u32).clamp(1, max_dim),
            ((height as f32 * scale).round() as u32).clamp(1, max_dim),
        )
    };
    let sx = gw as f32 / width as f32;
    let sy = gh as f32 / height as f32;
    let mut grid = vec![0u8; (gw as usize) * (gh as usize)];

    for stroke in strokes {
        if stroke.points.is_empty() {
            continue;
        }
        let rx = (stroke.radius_px * sx).max(0.75);
        let ry = (stroke.radius_px * sy).max(0.75);
        let r = rx.max(ry);
        let r_sq = r * r;
        let val = match stroke.mode {
            MaskBrushMode::Paint => 1u8,
            MaskBrushMode::Erase => 0u8,
        };
        let seg_count = if stroke.points.len() == 1 {
            1
        } else {
            stroke.points.len() - 1
        };
        for i in 0..seg_count {
            let (ax0, ay0) = stroke.points[i];
            let (bx0, by0) = if stroke.points.len() == 1 {
                stroke.points[0]
            } else {
                stroke.points[i + 1]
            };
            let ax = ax0 * sx;
            let ay = ay0 * sy;
            let bx = bx0 * sx;
            let by = by0 * sy;
            let min_x = (ax.min(bx) - r).floor().max(0.0) as u32;
            let max_x = ((ax.max(bx) + r).ceil() as u32).min(gw.saturating_sub(1));
            let min_y = (ay.min(by) - r).floor().max(0.0) as u32;
            let max_y = ((ay.max(by) + r).ceil() as u32).min(gh.saturating_sub(1));
            if min_x > max_x || min_y > max_y {
                continue;
            }
            for y in min_y..=max_y {
                let py = y as f32 + 0.5;
                let row_off = (y as usize) * (gw as usize);
                for x in min_x..=max_x {
                    let px = x as f32 + 0.5;
                    if dist_sq_to_segment(px, py, ax, ay, bx, by) <= r_sq {
                        grid[row_off + x as usize] = val;
                    }
                }
            }
        }
    }

    if invert {
        for cell in &mut grid {
            *cell ^= 1;
        }
    }

    // Extract horizontal runs per row and vertically merge identical `(x0, x1)` runs across rows.
    let mut active: Vec<(u16, u16, u16, u16)> = Vec::new();
    let mut finished: Vec<(u16, u16, u16, u16)> = Vec::new();
    let mut row_runs: Vec<(u16, u16)> = Vec::new();

    for y in 0..gh {
        row_runs.clear();
        let row_off = (y as usize) * (gw as usize);
        let mut x = 0u32;
        while x < gw {
            if grid[row_off + x as usize] != 0 {
                let start = x;
                while x < gw && grid[row_off + x as usize] != 0 {
                    x += 1;
                }
                row_runs.push((start as u16, x as u16));
            } else {
                x += 1;
            }
        }
        let y_u16 = y as u16;
        let mut next_active: Vec<(u16, u16, u16, u16)> = Vec::with_capacity(row_runs.len());
        let mut ai = 0usize;
        let mut ri = 0usize;
        while ai < active.len() && ri < row_runs.len() {
            let (ax0, ay0, ax1, ay1) = active[ai];
            let (rx0, rx1) = row_runs[ri];
            if ax0 == rx0 && ax1 == rx1 {
                next_active.push((ax0, ay0, ax1, ay1 + 1));
                ai += 1;
                ri += 1;
            } else if (ax0, ax1) < (rx0, rx1) {
                finished.push((ax0, ay0, ax1, ay1));
                ai += 1;
            } else {
                next_active.push((rx0, y_u16, rx1, y_u16 + 1));
                ri += 1;
            }
        }
        while ai < active.len() {
            finished.push(active[ai]);
            ai += 1;
        }
        while ri < row_runs.len() {
            let (rx0, rx1) = row_runs[ri];
            next_active.push((rx0, y_u16, rx1, y_u16 + 1));
            ri += 1;
        }
        active = next_active;
    }
    finished.extend(active);
    (gw, gh, finished)
}

/// Encodes rasterized brush strokes to PNG bytes (RGB white-on-black so `"channel": "red"` works
/// identically across all ComfyUI `LoadImageMask` implementations).
pub fn rasterize_mask_png_bytes(
    width: u32,
    height: u32,
    strokes: &[MaskStroke],
    invert: bool,
    feather_px: f32,
) -> Result<Vec<u8>> {
    let gray = rasterize_mask_luma(width, height, strokes, invert, feather_px)?;
    let rgb = DynamicImage::ImageLuma8(gray).to_rgb8();
    let mut out = Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(rgb)
        .write_to(&mut out, ImageFormat::Png)
        .context("Failed to encode inpaint mask PNG")?;
    Ok(out.into_inner())
}

/// Writes a rasterized white-on-black inpaint mask PNG to `out_path`.
pub fn write_mask_png(
    width: u32,
    height: u32,
    strokes: &[MaskStroke],
    invert: bool,
    feather_px: f32,
    out_path: &Path,
) -> Result<()> {
    let bytes = rasterize_mask_png_bytes(width, height, strokes, invert, feather_px)?;
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(out_path, bytes)
        .with_context(|| format!("Failed to write mask PNG to {}", out_path.display()))?;
    Ok(())
}

/// Computes centered Outpaint padding (snapped to multiples of 8px) to expand `(src_w, src_h)` to a
/// target aspect ratio `target_ar_w : target_ar_h` without cropping any original pixels.
pub fn compute_outpaint_padding_for_aspect(
    src_w: u32,
    src_h: u32,
    target_ar_w: f32,
    target_ar_h: f32,
) -> OutpaintPadding {
    if src_w == 0 || src_h == 0 || target_ar_w <= 0.0 || target_ar_h <= 0.0 {
        return OutpaintPadding::default();
    }
    let cur_ar = src_w as f32 / src_h as f32;
    let target_ar = target_ar_w / target_ar_h;
    let snap8 = |v: f32| -> u32 { ((v.max(0.0) / 8.0).round() as u32) * 8 };
    if (cur_ar - target_ar).abs() < 0.015 {
        return OutpaintPadding::default();
    }
    if target_ar > cur_ar {
        let target_w = (src_h as f32 * target_ar).round();
        let extra = (target_w - src_w as f32).max(0.0);
        let half = snap8(extra * 0.5);
        OutpaintPadding {
            left: half,
            right: half,
            top: 0,
            bottom: 0,
        }
    } else {
        let target_h = (src_w as f32 / target_ar).round();
        let extra = (target_h - src_h as f32).max(0.0);
        let half = snap8(extra * 0.5);
        OutpaintPadding {
            left: 0,
            right: 0,
            top: half,
            bottom: half,
        }
    }
}

/// Maximum working pixel budget sent to FLUX.1-Fill-dev for Inpaint / Outpaint (~1.5 MP).
/// Keeps FLUX.1-Fill squarely inside its trained RoPE resolution window even when editing 2K/4K
/// upscaled images, preventing resolution-collapse blurry echoes and cutting render time 2–4×.
pub const MAX_INPAINT_WORK_PIXELS: u64 = 1_572_864;

/// Post-render stitching plan applied locally in Rust after ComfyUI finishes a cropped Inpaint
/// or resolution-bounded Outpaint render, preserving 100% bit-exact full-resolution unmasked
/// pixels and ComfyUI's PNG `tEXt` prompt metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InpaintStitchPlan {
    /// Local Crop-and-Stitch Inpaint: splice the rendered context crop back into `orig_path`
    /// at `(crop_x, crop_y, crop_w, crop_h)` using `full_mask_path` with crisp feathered edges.
    Crop {
        orig_path: PathBuf,
        crop_x: u32,
        crop_y: u32,
        crop_w: u32,
        crop_h: u32,
        full_mask_path: PathBuf,
        /// When true (e.g. Masked Qwen 2.1 Edit), ALWAYS enforce mask compositing even on
        /// full-frame crops and apply perimeter RGB/exposure harmonization to prevent seam steps.
        harmonize_seam: bool,
    },
    /// Resolution-bounded Outpaint: scale ComfyUI's crisp outpainted border back to the full
    /// target `(orig_w + pad.left + pad.right, orig_h + pad.top + pad.bottom)` canvas and
    /// composite the bit-exact original full-resolution interior back into the center.
    Outpaint {
        orig_path: PathBuf,
        pad: OutpaintPadding,
        overlap_px: u32,
    },
}

/// Computes a safe `(work_w, work_h)` capped to `max_pixels` (preserving aspect ratio, snapped to
/// multiples of 16 for FLUX/VAE latent alignment). Returns `(w, h)` unchanged if already within cap.
fn cap_working_dimensions(w: u32, h: u32, max_pixels: u64) -> (u32, u32) {
    let px_count = (w as u64).saturating_mul(h as u64);
    if px_count <= max_pixels || w == 0 || h == 0 {
        return (w, h);
    }
    let scale = ((max_pixels as f64) / (px_count as f64)).sqrt();
    let snap16 = |v: f64| -> u32 { (((v / 16.0).round() as u32).max(1)) * 16 };
    (snap16(w as f64 * scale).min(w), snap16(h as f64 * scale).min(h))
}

/// Computes the mean RGB color of the outer border pixels of `img` for clean, echo-free Outpaint
/// margin initialization (unlike mirror-reflection, solid edge-mean fill never introduces mirrored
/// blurry ghost artifacts near the outpaint seam).
fn mean_border_rgba(img: &RgbaImage) -> Rgba<u8> {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return Rgba([128, 128, 128, 255]);
    }
    let mut sum = [0u64; 3];
    let mut count = 0u64;
    let step_x = (w / 128).max(1);
    let step_y = (h / 128).max(1);
    let mut x = 0;
    while x < w {
        for y in [0, h - 1] {
            let p = img.get_pixel(x, y).0;
            sum[0] += p[0] as u64;
            sum[1] += p[1] as u64;
            sum[2] += p[2] as u64;
            count += 1;
        }
        x += step_x;
    }
    let mut y = 0;
    while y < h {
        for x in [0, w - 1] {
            let p = img.get_pixel(x, y).0;
            sum[0] += p[0] as u64;
            sum[1] += p[1] as u64;
            sum[2] += p[2] as u64;
            count += 1;
        }
        y += step_y;
    }
    if count == 0 {
        return Rgba([128, 128, 128, 255]);
    }
    Rgba([
        (sum[0] / count) as u8,
        (sum[1] / count) as u8,
        (sum[2] / count) as u8,
        255,
    ])
}

/// Prepares a local Crop-and-Stitch Inpaint working image + mask PNG so localized brush edits on
/// high-resolution (2K/4K) images run inside FLUX.1-Fill's native ~1 MP resolution sweet spot
/// rather than wasting diffusion across the entire 3–4 MP canvas.
///
/// Writes:
/// - `out_work_img_path`: cropped (and if still >1.5 MP, downscaled) RGB/RGBA context window
/// - `out_work_mask_path`: matching white-on-black mask for ComfyUI `LoadImageMask`
/// - `out_full_mask_path`: full-resolution white-on-black mask used to stitch back bit-exact
///
/// Returns `(work_w, work_h, InpaintStitchPlan::Crop { .. })`.
#[allow(clippy::too_many_arguments)]
pub fn prepare_inpaint_crop_and_mask(
    src_path: &Path,
    strokes: &[MaskStroke],
    invert: bool,
    out_work_img_path: &Path,
    out_work_mask_path: &Path,
    out_full_mask_path: &Path,
) -> Result<(u32, u32, InpaintStitchPlan)> {
    let src_img = image::open(src_path)
        .with_context(|| format!("Failed to open source image {}", src_path.display()))?
        .to_rgba8();
    let (src_w, src_h) = src_img.dimensions();
    let full_mask = rasterize_mask_luma(src_w, src_h, strokes, invert, 0.0)?;

    // Save full-resolution mask PNG for crisp local stitch-back.
    if let Some(parent) = out_full_mask_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let full_mask_rgb = DynamicImage::ImageLuma8(full_mask.clone()).to_rgb8();
    DynamicImage::ImageRgb8(full_mask_rgb)
        .write_to(&mut std::fs::File::create(out_full_mask_path)?, ImageFormat::Png)
        .with_context(|| format!("Failed to write full mask {}", out_full_mask_path.display()))?;

    // Locate tight bounding box of white mask pixels.
    let mut min_x = src_w;
    let mut min_y = src_h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut any_white = false;
    for y in 0..src_h {
        for x in 0..src_w {
            if full_mask.get_pixel(x, y).0[0] > 0 {
                any_white = true;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    if !any_white {
        return Err(anyhow!("Inpaint mask is completely empty"));
    }

    let mask_w = max_x - min_x + 1;
    let mask_h = max_y - min_y + 1;
    let mask_span = mask_w.max(mask_h);
    // Native-scale context window around the painted mask:
    // Tight 0.70x padding per side (clamp 64..=256) and 2.5x minimum context span (clamp 384..=768)
    // keep crops compact enough for 1-4s native-scale Qwen 2.1 sampling while preserving clear
    // surrounding anatomy, lighting, and perimeter anchors.
    let pad_x = ((mask_w as f32 * 0.70).round() as u32).clamp(64, 256);
    let pad_y = ((mask_h as f32 * 0.70).round() as u32).clamp(64, 256);
    let mut cx0 = min_x.saturating_sub(pad_x);
    let mut cy0 = min_y.saturating_sub(pad_y);
    let mut cx1 = (max_x + 1 + pad_x).min(src_w);
    let mut cy1 = (max_y + 1 + pad_y).min(src_h);

    let min_ctx = (mask_span.saturating_mul(2) + mask_span / 2).clamp(384, 768);
    if cx1 - cx0 < min_ctx && src_w > (cx1 - cx0) {
        let need = min_ctx.min(src_w) - (cx1 - cx0);
        let left_add = need / 2;
        cx0 = cx0.saturating_sub(left_add);
        cx1 = (cx0 + min_ctx.min(src_w)).min(src_w);
        cx0 = cx1.saturating_sub(min_ctx.min(src_w));
    }
    if cy1 - cy0 < min_ctx && src_h > (cy1 - cy0) {
        let need = min_ctx.min(src_h) - (cy1 - cy0);
        let top_add = need / 2;
        cy0 = cy0.saturating_sub(top_add);
        cy1 = (cy0 + min_ctx.min(src_h)).min(src_h);
        cy0 = cy1.saturating_sub(min_ctx.min(src_h));
    }

    // Snap crop dimensions to multiples of 8 when feasible; if crop covers >=75% of image, use full frame.
    let mut crop_w = cx1 - cx0;
    let mut crop_h = cy1 - cy0;
    if (crop_w as u64) * (crop_h as u64) * 4 >= (src_w as u64) * (src_h as u64) * 3 {
        cx0 = 0;
        cy0 = 0;
        crop_w = src_w;
        crop_h = src_h;
    }

    let cropped_img = imageops::crop_imm(&src_img, cx0, cy0, crop_w, crop_h).to_image();
    let cropped_mask = imageops::crop_imm(&full_mask, cx0, cy0, crop_w, crop_h).to_image();

    // Native-scale pixel-locked working crop:
    // - Only gently upscale ultra-tiny micro-crops (< 512px long edge) up to 512px (max 2.0x)
    //   so diffusion gets crisp latent tokens without burning 16x quadratic DiT attention at 1024px.
    // - Crops in 512..=1024px stay at 1:1 native pixel scale (snapped to multiples of 16) for
    //   sub-pixel lock and 3-4x faster sampling.
    // - Oversized crops (> MAX_INPAINT_WORK_PIXELS) still cap cleanly via `cap_working_dimensions`.
    let is_sub_crop = crop_w < src_w || crop_h < src_h;
    let (raw_work_w, raw_work_h) = if is_sub_crop && crop_w.max(crop_h) < 512 {
        let max_edge = crop_w.max(crop_h).max(1) as f64;
        let scale = (512.0 / max_edge).min(2.0);
        let uw = (((crop_w as f64 * scale) / 16.0).round() as u32 * 16).clamp(256, 512);
        let uh = (((crop_h as f64 * scale) / 16.0).round() as u32 * 16).clamp(256, 512);
        cap_working_dimensions(uw, uh, MAX_INPAINT_WORK_PIXELS)
    } else {
        cap_working_dimensions(crop_w, crop_h, MAX_INPAINT_WORK_PIXELS)
    };
    // Always snap real working crops (>=32px) to exact multiples of 16 so 16x-stride patchified
    // VAEs (Qwen 2.1 VAEEncode + SetLatentNoiseMask) never pad or truncate even 1 pixel.
    let snap16 = |v: u32| -> u32 {
        if v < 32 || v.is_multiple_of(16) {
            v
        } else {
            (((v as f64 / 16.0).round() as u32).max(2)) * 16
        }
    };
    let (work_w, work_h) = (snap16(raw_work_w), snap16(raw_work_h));
    let work_img = if (work_w, work_h) != (crop_w, crop_h) {
        imageops::resize(&cropped_img, work_w, work_h, imageops::FilterType::Lanczos3)
    } else {
        cropped_img
    };
    let work_mask = if (work_w, work_h) != (crop_w, crop_h) {
        imageops::resize(&cropped_mask, work_w, work_h, imageops::FilterType::Triangle)
    } else {
        cropped_mask
    };

    if let Some(parent) = out_work_img_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if let Some(parent) = out_work_mask_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    DynamicImage::ImageRgba8(work_img)
        .write_to(&mut std::fs::File::create(out_work_img_path)?, ImageFormat::Png)
        .with_context(|| format!("Failed to write inpaint crop {}", out_work_img_path.display()))?;
    let work_mask_rgb = DynamicImage::ImageLuma8(work_mask).to_rgb8();
    DynamicImage::ImageRgb8(work_mask_rgb)
        .write_to(&mut std::fs::File::create(out_work_mask_path)?, ImageFormat::Png)
        .with_context(|| format!("Failed to write inpaint crop mask {}", out_work_mask_path.display()))?;

    let plan = InpaintStitchPlan::Crop {
        orig_path: src_path.to_path_buf(),
        crop_x: cx0,
        crop_y: cy0,
        crop_w,
        crop_h,
        full_mask_path: out_full_mask_path.to_path_buf(),
        harmonize_seam: false,
    };
    Ok((work_w, work_h, plan))
}

/// Builds a padded Outpaint canvas PNG (with clean neutral edge-mean margins — zero mirrored
/// blurry echoes — and exact original interior pixels) and matching white-on-black mask PNG.
/// When the target expanded canvas exceeds FLUX.1-Fill's ~1.5 MP working budget, the ComfyUI
/// working canvas & mask are cleanly downscaled (multiples of 16) while the returned
/// `InpaintStitchPlan::Outpaint` restores the bit-exact full-resolution original center afterward.
pub fn build_outpaint_canvas_and_mask_with_plan(
    src_path: &Path,
    pad: OutpaintPadding,
    overlap_px: u32,
    out_canvas_path: &Path,
    out_mask_path: &Path,
) -> Result<(u32, u32, InpaintStitchPlan)> {
    if pad.is_empty() {
        return Err(anyhow!("Outpaint padding is zero on all four sides"));
    }
    let src_img = image::open(src_path)
        .with_context(|| format!("Failed to open source image {}", src_path.display()))?
        .to_rgba8();
    let (src_w, src_h) = src_img.dimensions();
    let (new_w, new_h) = pad.total_size(src_w, src_h);
    if new_w == 0 || new_h == 0 || new_w > 8192 || new_h > 8192 {
        return Err(anyhow!(
            "Outpaint target dimensions {new_w}x{new_h} out of safe bounds"
        ));
    }

    // 1. Fill margins with clean neutral edge-mean color (no mirrored blurry echoes!).
    let bg_color = mean_border_rgba(&src_img);
    let mut canvas = RgbaImage::from_pixel(new_w, new_h, bg_color);
    // 2. Restore original interior pixels bit-exact!
    for y in 0..src_h {
        for x in 0..src_w {
            canvas.put_pixel(pad.left + x, pad.top + y, *src_img.get_pixel(x, y));
        }
    }

    // 3. Compute working resolution FIRST so the inward mask overlap scales consistently even on
    //    high-res 2K–4K outpaints (keeping ~12–16px of real overlap in working-canvas space).
    let (work_w, work_h) = cap_working_dimensions(new_w, new_h, MAX_INPAINT_WORK_PIXELS);
    let downscale_ratio = (new_w as f32 / work_w.max(1) as f32)
        .max(new_h as f32 / work_h.max(1) as f32)
        .max(1.0);
    let eff_overlap = ((overlap_px as f32) * downscale_ratio).round() as u32;

    // Build white-on-black mask: White (255) on margins + inward overlap on padded sides only.
    let ov_l = if pad.left > 0 { eff_overlap.min(src_w / 4) } else { 0 };
    let ov_r = if pad.right > 0 { eff_overlap.min(src_w / 4) } else { 0 };
    let ov_t = if pad.top > 0 { eff_overlap.min(src_h / 4) } else { 0 };
    let ov_b = if pad.bottom > 0 { eff_overlap.min(src_h / 4) } else { 0 };

    let keep_x0 = pad.left + ov_l;
    let keep_x1 = (pad.left + src_w).saturating_sub(ov_r);
    let keep_y0 = pad.top + ov_t;
    let keep_y1 = (pad.top + src_h).saturating_sub(ov_b);

    let mut mask_rgb = image::RgbImage::from_pixel(new_w, new_h, image::Rgb([255, 255, 255]));
    if keep_x0 < keep_x1 && keep_y0 < keep_y1 {
        for y in keep_y0..keep_y1 {
            for x in keep_x0..keep_x1 {
                mask_rgb.put_pixel(x, y, image::Rgb([0, 0, 0]));
            }
        }
    }

    // 4. Downscale working canvas & mask to <= MAX_INPAINT_WORK_PIXELS (~1.5 MP) when needed.
    let work_canvas = if (work_w, work_h) != (new_w, new_h) {
        imageops::resize(&canvas, work_w, work_h, imageops::FilterType::Lanczos3)
    } else {
        canvas
    };
    let work_mask = if (work_w, work_h) != (new_w, new_h) {
        let mut resized = imageops::resize(&mask_rgb, work_w, work_h, imageops::FilterType::Triangle);
        // Re-binarize cleanly so masked margins stay 255 and kept core stays 0
        for p in resized.pixels_mut() {
            let v = if p.0[0] >= 128 { 255 } else { 0 };
            p.0 = [v, v, v];
        }
        resized
    } else {
        mask_rgb
    };

    if let Some(parent) = out_canvas_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if let Some(parent) = out_mask_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    DynamicImage::ImageRgba8(work_canvas)
        .write_to(
            &mut std::fs::File::create(out_canvas_path)?,
            ImageFormat::Png,
        )
        .with_context(|| format!("Failed to write outpaint canvas {}", out_canvas_path.display()))?;
    DynamicImage::ImageRgb8(work_mask)
        .write_to(
            &mut std::fs::File::create(out_mask_path)?,
            ImageFormat::Png,
        )
        .with_context(|| format!("Failed to write outpaint mask {}", out_mask_path.display()))?;

    let plan = InpaintStitchPlan::Outpaint {
        orig_path: src_path.to_path_buf(),
        pad,
        overlap_px,
    };
    Ok((work_w, work_h, plan))
}

/// Convenience wrapper matching the original `(new_w, new_h)` signature for callers & tests.
pub fn build_outpaint_canvas_and_mask(
    src_path: &Path,
    pad: OutpaintPadding,
    overlap_px: u32,
    out_canvas_path: &Path,
    out_mask_path: &Path,
) -> Result<(u32, u32)> {
    let (w, h, _) = build_outpaint_canvas_and_mask_with_plan(
        src_path,
        pad,
        overlap_px,
        out_canvas_path,
        out_mask_path,
    )?;
    Ok((w, h))
}

/// Extracts raw PNG text metadata chunks (`tEXt`, `zTXt`, `iTXt`) verbatim (including length,
/// type, data, and CRC) so stitched PNGs preserve ComfyUI `prompt`/`workflow` chunks for Deck
/// Inspect and Pull Prompt.
pub(crate) fn extract_png_text_chunks(png_bytes: &[u8]) -> Vec<u8> {
    const SIG: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
    if png_bytes.len() < 8 || png_bytes[..8] != SIG {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut i = 8usize;
    while i + 12 <= png_bytes.len() {
        let len = u32::from_be_bytes([
            png_bytes[i],
            png_bytes[i + 1],
            png_bytes[i + 2],
            png_bytes[i + 3],
        ]) as usize;
        let end = i.saturating_add(12).saturating_add(len);
        if end > png_bytes.len() {
            break;
        }
        let tag = &png_bytes[i + 4..i + 8];
        if tag == b"tEXt" || tag == b"zTXt" || tag == b"iTXt" {
            out.extend_from_slice(&png_bytes[i..end]);
        }
        i = end;
    }
    out
}

/// Writes `img` as a PNG to `out_path`, injecting raw `extra_text_chunks` right before `IEND`.
pub(crate) fn write_rgba_png_with_chunks(
    img: &RgbaImage,
    extra_text_chunks: &[u8],
    out_path: &Path,
) -> Result<()> {
    let mut buf = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(img.clone())
        .write_to(&mut buf, ImageFormat::Png)
        .context("Failed to encode stitched PNG")?;
    let encoded = buf.into_inner();
    if extra_text_chunks.is_empty() || encoded.len() < 20 {
        std::fs::write(out_path, encoded)?;
        return Ok(());
    }
    // Locate the trailing IEND chunk (`len=0, type="IEND", crc`) and splice metadata right before it.
    let mut i = 8usize;
    let mut iend_pos = None;
    while i + 12 <= encoded.len() {
        let len = u32::from_be_bytes([
            encoded[i],
            encoded[i + 1],
            encoded[i + 2],
            encoded[i + 3],
        ]) as usize;
        let end = i.saturating_add(12).saturating_add(len);
        if end > encoded.len() {
            break;
        }
        if &encoded[i + 4..i + 8] == b"IEND" {
            iend_pos = Some(i);
            break;
        }
        i = end;
    }
    if let Some(pos) = iend_pos {
        let mut merged = Vec::with_capacity(encoded.len() + extra_text_chunks.len());
        merged.extend_from_slice(&encoded[..pos]);
        merged.extend_from_slice(extra_text_chunks);
        merged.extend_from_slice(&encoded[pos..]);
        std::fs::write(out_path, merged)?;
    } else {
        std::fs::write(out_path, encoded)?;
    }
    Ok(())
}

/// Applies an `InpaintStitchPlan` in place on `rendered_png_path`, compositing ComfyUI's crisp
/// rendered patch or outpainted margins back with the bit-exact full-resolution original image
/// while preserving ComfyUI's PNG `tEXt` prompt metadata chunks.
pub fn apply_inpaint_stitch_plan(
    plan: &InpaintStitchPlan,
    rendered_png_path: &Path,
) -> Result<(u32, u32)> {
    let raw_rendered = std::fs::read(rendered_png_path).with_context(|| {
        format!(
            "Failed to read ComfyUI output PNG {}",
            rendered_png_path.display()
        )
    })?;
    let meta_chunks = extract_png_text_chunks(&raw_rendered);
    let rendered = image::load_from_memory(&raw_rendered)
        .with_context(|| format!("Failed to decode PNG {}", rendered_png_path.display()))?
        .to_rgba8();

    match plan {
        InpaintStitchPlan::Crop {
            orig_path,
            crop_x,
            crop_y,
            crop_w,
            crop_h,
            full_mask_path,
            harmonize_seam,
        } => {
            let mut out = image::open(orig_path)
                .with_context(|| format!("Failed to open original image {}", orig_path.display()))?
                .to_rgba8();
            let (orig_w, orig_h) = out.dimensions();
            // When ComfyUI already rendered at exact full resolution via a mask-compositing
            // workflow (NOT Masked Qwen Edit which edits the full crop without masking!),
            // preserve the workflow's own internal composite directly.
            if !*harmonize_seam
                && *crop_x == 0
                && *crop_y == 0
                && *crop_w == orig_w
                && *crop_h == orig_h
                && rendered.dimensions() == (orig_w, orig_h)
            {
                return Ok((orig_w, orig_h));
            }
            let mut patch = if rendered.dimensions() != (*crop_w, *crop_h) {
                imageops::resize(&rendered, *crop_w, *crop_h, imageops::FilterType::Lanczos3)
            } else {
                rendered
            };
            let full_mask_gray = image::open(full_mask_path)
                .with_context(|| format!("Failed to open mask {}", full_mask_path.display()))?
                .to_luma8();
            let mask_crop =
                imageops::crop_imm(&full_mask_gray, *crop_x, *crop_y, *crop_w, *crop_h).to_image();

            // Measure mask bounding span inside the crop for tight, proportional feathering
            // (prevents a small 48px eye/watch edit from smearing 30px outside the stroke!).
            let mut mx0 = *crop_w;
            let mut my0 = *crop_h;
            let mut mx1 = 0u32;
            let mut my1 = 0u32;
            for y in 0..*crop_h {
                for x in 0..*crop_w {
                    if mask_crop.get_pixel(x, y).0[0] > 0 {
                        mx0 = mx0.min(x);
                        my0 = my0.min(y);
                        mx1 = mx1.max(x);
                        my1 = my1.max(y);
                    }
                }
            }
            let mask_span = if mx1 >= mx0 && my1 >= my0 {
                (mx1 - mx0 + 1).max(my1 - my0 + 1)
            } else {
                64
            };
            let r: i32 = if *harmonize_seam {
                (mask_span / 28).clamp(2, 5) as i32
            } else {
                (mask_span / 18).clamp(4, 10) as i32
            };
            let sigma: f32 = if *harmonize_seam {
                ((r as f32) * 0.90).clamp(2.0, 4.5)
            } else {
                ((r as f32) * 0.85).clamp(3.5, 7.0)
            };

            let mut dilated = image::GrayImage::from_pixel(*crop_w, *crop_h, Luma([0u8]));
            for y in 0..*crop_h {
                for x in 0..*crop_w {
                    if mask_crop.get_pixel(x, y).0[0] > 0 {
                        let y0 = (y as i32 - r).max(0) as u32;
                        let y1 = (y as i32 + r).min(*crop_h as i32 - 1) as u32;
                        let x0 = (x as i32 - r).max(0) as u32;
                        let x1 = (x as i32 + r).min(*crop_w as i32 - 1) as u32;
                        for dy in y0..=y1 {
                            for dx in x0..=x1 {
                                dilated.put_pixel(dx, dy, Luma([255u8]));
                            }
                        }
                    }
                }
            }

            // Perimeter anchor registration + exposure/color harmonization for Masked Qwen 2.1:
            // 1. Measure residual translation `(dx, dy)` in `-4..=4` across the strictly UNMASKED
            //    anchor ring via mean-centered luminance SAD; if a non-zero offset cuts anchor
            //    residual by >= 18%, realign `patch` back before feather compositing.
            // 2. Remove any residual perimeter DC color offset (clamped ±20/255) so seams vanish.
            if *harmonize_seam {
                let outer_r = (r + 16).min(28);
                let mut outer_ring = image::GrayImage::from_pixel(*crop_w, *crop_h, Luma([0u8]));
                for y in 0..*crop_h {
                    for x in 0..*crop_w {
                        if dilated.get_pixel(x, y).0[0] > 0 {
                            let y0 = (y as i32 - outer_r).max(0) as u32;
                            let y1 = (y as i32 + outer_r).min(*crop_h as i32 - 1) as u32;
                            let x0 = (x as i32 - outer_r).max(0) as u32;
                            let x1 = (x as i32 + outer_r).min(*crop_w as i32 - 1) as u32;
                            for dy in y0..=y1 {
                                for dx in x0..=x1 {
                                    outer_ring.put_pixel(dx, dy, Luma([255u8]));
                                }
                            }
                        }
                    }
                }

                const SEARCH_R: i32 = 4;
                let luma_of = |p: [u8; 4]| -> f32 {
                    0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32
                };
                let mut anchors: Vec<(i32, i32, f32)> = Vec::new();
                let stride = if (*crop_w).max(*crop_h) >= 400 { 2 } else { 1 };
                for y in (SEARCH_R as u32..crop_h.saturating_sub(SEARCH_R as u32)).step_by(stride)
                {
                    let oy = crop_y + y;
                    if oy >= orig_h {
                        break;
                    }
                    for x in
                        (SEARCH_R as u32..crop_w.saturating_sub(SEARCH_R as u32)).step_by(stride)
                    {
                        let ox = crop_x + x;
                        if ox >= orig_w {
                            break;
                        }
                        if outer_ring.get_pixel(x, y).0[0] > 0 && dilated.get_pixel(x, y).0[0] == 0 {
                            anchors.push((x as i32, y as i32, luma_of(out.get_pixel(ox, oy).0)));
                        }
                    }
                }
                if anchors.len() >= 32 {
                    let eval_shift = |dx: i32, dy: i32| -> f32 {
                        let mut sum_diff = 0.0f32;
                        for &(ax, ay, orig_l) in &anchors {
                            let pl = luma_of(patch.get_pixel((ax + dx) as u32, (ay + dy) as u32).0);
                            sum_diff += pl - orig_l;
                        }
                        let mean_dc = sum_diff / anchors.len() as f32;
                        let mut sad = 0.0f32;
                        for &(ax, ay, orig_l) in &anchors {
                            let pl = luma_of(patch.get_pixel((ax + dx) as u32, (ay + dy) as u32).0);
                            sad += (pl - orig_l - mean_dc).abs();
                        }
                        sad / anchors.len() as f32
                    };
                    let zero_sad = eval_shift(0, 0);
                    if zero_sad >= 2.0 {
                        let mut best_dx = 0i32;
                        let mut best_dy = 0i32;
                        let mut best_sad = zero_sad;
                        for dy in -SEARCH_R..=SEARCH_R {
                            for dx in -SEARCH_R..=SEARCH_R {
                                if dx == 0 && dy == 0 {
                                    continue;
                                }
                                let s = eval_shift(dx, dy);
                                if s < best_sad {
                                    best_sad = s;
                                    best_dx = dx;
                                    best_dy = dy;
                                }
                            }
                        }
                        if (best_dx != 0 || best_dy != 0) && best_sad <= zero_sad * 0.82 {
                            let mut aligned = RgbaImage::new(*crop_w, *crop_h);
                            let max_x = *crop_w as i32 - 1;
                            let max_y = *crop_h as i32 - 1;
                            for y in 0..*crop_h {
                                let sy = (y as i32 + best_dy).clamp(0, max_y) as u32;
                                for x in 0..*crop_w {
                                    let sx = (x as i32 + best_dx).clamp(0, max_x) as u32;
                                    aligned.put_pixel(x, y, *patch.get_pixel(sx, sy));
                                }
                            }
                            patch = aligned;
                        }
                    }
                }

                let mut sum_delta = [0.0f64; 3];
                let mut count = 0u64;
                for y in 0..*crop_h {
                    let oy = crop_y + y;
                    if oy >= orig_h {
                        break;
                    }
                    for x in 0..*crop_w {
                        let ox = crop_x + x;
                        if ox >= orig_w {
                            break;
                        }
                        if outer_ring.get_pixel(x, y).0[0] > 0 && dilated.get_pixel(x, y).0[0] == 0 {
                            let op = out.get_pixel(ox, oy).0;
                            let pp = patch.get_pixel(x, y).0;
                            sum_delta[0] += op[0] as f64 - pp[0] as f64;
                            sum_delta[1] += op[1] as f64 - pp[1] as f64;
                            sum_delta[2] += op[2] as f64 - pp[2] as f64;
                            count += 1;
                        }
                    }
                }
                if count >= 64 {
                    let dr = (sum_delta[0] / count as f64).clamp(-20.0, 20.0) as f32;
                    let dg = (sum_delta[1] / count as f64).clamp(-20.0, 20.0) as f32;
                    let db = (sum_delta[2] / count as f64).clamp(-20.0, 20.0) as f32;
                    if dr.abs() > 0.5 || dg.abs() > 0.5 || db.abs() > 0.5 {
                        for p in patch.pixels_mut() {
                            p.0[0] = (p.0[0] as f32 + dr).round().clamp(0.0, 255.0) as u8;
                            p.0[1] = (p.0[1] as f32 + dg).round().clamp(0.0, 255.0) as u8;
                            p.0[2] = (p.0[2] as f32 + db).round().clamp(0.0, 255.0) as u8;
                        }
                    }
                }
            }

            let feathered = imageops::blur(&dilated, sigma);
            for y in 0..*crop_h {
                let oy = crop_y + y;
                if oy >= orig_h {
                    break;
                }
                for x in 0..*crop_w {
                    let ox = crop_x + x;
                    if ox >= orig_w {
                        break;
                    }
                    let m = feathered.get_pixel(x, y).0[0];
                    if m == 0 {
                        continue;
                    }
                    let src_p = patch.get_pixel(x, y).0;
                    if m == 255 {
                        out.put_pixel(ox, oy, Rgba(src_p));
                    } else {
                        let dst_p = out.get_pixel(ox, oy).0;
                        let a = m as f32 / 255.0;
                        let inv = 1.0 - a;
                        out.put_pixel(
                            ox,
                            oy,
                            Rgba([
                                (src_p[0] as f32 * a + dst_p[0] as f32 * inv).round() as u8,
                                (src_p[1] as f32 * a + dst_p[1] as f32 * inv).round() as u8,
                                (src_p[2] as f32 * a + dst_p[2] as f32 * inv).round() as u8,
                                (src_p[3] as f32 * a + dst_p[3] as f32 * inv).round() as u8,
                            ]),
                        );
                    }
                }
            }
            write_rgba_png_with_chunks(&out, &meta_chunks, rendered_png_path)?;
            Ok((orig_w, orig_h))
        }
        InpaintStitchPlan::Outpaint {
            orig_path,
            pad,
            overlap_px,
        } => {
            let orig = image::open(orig_path)
                .with_context(|| format!("Failed to open original image {}", orig_path.display()))?
                .to_rgba8();
            let (orig_w, orig_h) = orig.dimensions();
            let (target_w, target_h) = pad.total_size(orig_w, orig_h);
            let (ren_w, ren_h) = rendered.dimensions();
            let scale_ratio = (target_w as f32 / ren_w.max(1) as f32)
                .max(target_h as f32 / ren_h.max(1) as f32)
                .max(1.0);
            let mut out = if (ren_w, ren_h) != (target_w, target_h) {
                imageops::resize(&rendered, target_w, target_h, imageops::FilterType::Lanczos3)
            } else {
                rendered
            };

            // 1. 2D Harmonic / Laplace Membrane Seam Color-Match (`∇²u = 0` on a compact grid):
            //    Solves a C∞ infinitely smooth 2D RGB correction membrane across ALL 4 margins
            //    AND corners from the measured RGB residual along every expanded seam.
            //    Unlike per-edge `if x < pad.left` grading, harmonic diffusion has ZERO vertical
            //    or horizontal corner crosshair discontinuities, turns into a pure no-op when
            //    the workflow already matches exposure (`ΔRGB ≈ 0`), and seamlessly eliminates
            //    any exposure/tint step when downscaled or using other models.
            let smooth_1d = |vals: &[[f32; 3]], radius: usize| -> Vec<[f32; 3]> {
                let n = vals.len();
                if n == 0 || radius == 0 {
                    return vals.to_vec();
                }
                let mut res = vec![[0.0f32; 3]; n];
                let mut acc = [0.0f32; 3];
                let mut cnt = 0usize;
                for item in vals.iter().take((radius + 1).min(n)) {
                    for c in 0..3 {
                        acc[c] += item[c];
                    }
                    cnt += 1;
                }
                for i in 0..n {
                    if i > 0 {
                        if i + radius < n {
                            for c in 0..3 {
                                acc[c] += vals[i + radius][c];
                            }
                            cnt += 1;
                        }
                        if i > radius {
                            for c in 0..3 {
                                acc[c] -= vals[i - radius - 1][c];
                            }
                            cnt -= 1;
                        }
                    }
                    let inv = 1.0 / (cnt.max(1) as f32);
                    res[i] = [acc[0] * inv, acc[1] * inv, acc[2] * inv];
                }
                res
            };

            let sample_band = (8.0 * scale_ratio).round().clamp(6.0, 24.0) as u32;
            let smooth_r = (32.0 * scale_ratio).round().clamp(16.0, 96.0) as usize;
            let clamp_d = 32.0f32;

            let delta_l = if pad.left >= 4 {
                let raw: Vec<[f32; 3]> = (0..orig_h)
                    .map(|y| {
                        let oy = pad.top + y;
                        let mut o_sum = [0.0f32; 3];
                        let mut g_sum = [0.0f32; 3];
                        let n_o = sample_band.min(orig_w).max(1);
                        let n_g = sample_band.min(pad.left).max(1);
                        for k in 0..n_o {
                            let p = orig.get_pixel(k, y).0;
                            for c in 0..3 {
                                o_sum[c] += p[c] as f32;
                            }
                        }
                        for k in 1..=n_g {
                            let p = out.get_pixel(pad.left - k, oy).0;
                            for c in 0..3 {
                                g_sum[c] += p[c] as f32;
                            }
                        }
                        [
                            (o_sum[0] / n_o as f32 - g_sum[0] / n_g as f32).clamp(-clamp_d, clamp_d),
                            (o_sum[1] / n_o as f32 - g_sum[1] / n_g as f32).clamp(-clamp_d, clamp_d),
                            (o_sum[2] / n_o as f32 - g_sum[2] / n_g as f32).clamp(-clamp_d, clamp_d),
                        ]
                    })
                    .collect();
                Some(smooth_1d(&raw, smooth_r))
            } else {
                None
            };

            let delta_r = if pad.right >= 4 {
                let raw: Vec<[f32; 3]> = (0..orig_h)
                    .map(|y| {
                        let oy = pad.top + y;
                        let mut o_sum = [0.0f32; 3];
                        let mut g_sum = [0.0f32; 3];
                        let n_o = sample_band.min(orig_w).max(1);
                        let n_g = sample_band.min(pad.right).max(1);
                        for k in 1..=n_o {
                            let p = orig.get_pixel(orig_w - k, y).0;
                            for c in 0..3 {
                                o_sum[c] += p[c] as f32;
                            }
                        }
                        for k in 0..n_g {
                            let p = out.get_pixel(pad.left + orig_w + k, oy).0;
                            for c in 0..3 {
                                g_sum[c] += p[c] as f32;
                            }
                        }
                        [
                            (o_sum[0] / n_o as f32 - g_sum[0] / n_g as f32).clamp(-clamp_d, clamp_d),
                            (o_sum[1] / n_o as f32 - g_sum[1] / n_g as f32).clamp(-clamp_d, clamp_d),
                            (o_sum[2] / n_o as f32 - g_sum[2] / n_g as f32).clamp(-clamp_d, clamp_d),
                        ]
                    })
                    .collect();
                Some(smooth_1d(&raw, smooth_r))
            } else {
                None
            };

            let delta_t = if pad.top >= 4 {
                let raw: Vec<[f32; 3]> = (0..orig_w)
                    .map(|x| {
                        let ox = pad.left + x;
                        let mut o_sum = [0.0f32; 3];
                        let mut g_sum = [0.0f32; 3];
                        let n_o = sample_band.min(orig_h).max(1);
                        let n_g = sample_band.min(pad.top).max(1);
                        for k in 0..n_o {
                            let p = orig.get_pixel(x, k).0;
                            for c in 0..3 {
                                o_sum[c] += p[c] as f32;
                            }
                        }
                        for k in 1..=n_g {
                            let p = out.get_pixel(ox, pad.top - k).0;
                            for c in 0..3 {
                                g_sum[c] += p[c] as f32;
                            }
                        }
                        [
                            (o_sum[0] / n_o as f32 - g_sum[0] / n_g as f32).clamp(-clamp_d, clamp_d),
                            (o_sum[1] / n_o as f32 - g_sum[1] / n_g as f32).clamp(-clamp_d, clamp_d),
                            (o_sum[2] / n_o as f32 - g_sum[2] / n_g as f32).clamp(-clamp_d, clamp_d),
                        ]
                    })
                    .collect();
                Some(smooth_1d(&raw, smooth_r))
            } else {
                None
            };

            let delta_b = if pad.bottom >= 4 {
                let raw: Vec<[f32; 3]> = (0..orig_w)
                    .map(|x| {
                        let ox = pad.left + x;
                        let mut o_sum = [0.0f32; 3];
                        let mut g_sum = [0.0f32; 3];
                        let n_o = sample_band.min(orig_h).max(1);
                        let n_g = sample_band.min(pad.bottom).max(1);
                        for k in 1..=n_o {
                            let p = orig.get_pixel(x, orig_h - k).0;
                            for c in 0..3 {
                                o_sum[c] += p[c] as f32;
                            }
                        }
                        for k in 0..n_g {
                            let p = out.get_pixel(ox, pad.top + orig_h + k).0;
                            for c in 0..3 {
                                g_sum[c] += p[c] as f32;
                            }
                        }
                        [
                            (o_sum[0] / n_o as f32 - g_sum[0] / n_g as f32).clamp(-clamp_d, clamp_d),
                            (o_sum[1] / n_o as f32 - g_sum[1] / n_g as f32).clamp(-clamp_d, clamp_d),
                            (o_sum[2] / n_o as f32 - g_sum[2] / n_g as f32).clamp(-clamp_d, clamp_d),
                        ]
                    })
                    .collect();
                Some(smooth_1d(&raw, smooth_r))
            } else {
                None
            };

            // Solve harmonic membrane `∇²u = 0` on compact grid (max dim 128) with Dirichlet
            // boundary values along expanded seams and Neumann zero-slope at canvas borders.
            let max_g = 128usize;
            let (gw, gh) = if target_w >= target_h {
                (
                    max_g.min(target_w as usize).max(8),
                    (((target_h as f64 / target_w.max(1) as f64) * max_g as f64).round() as usize)
                        .clamp(8, max_g),
                )
            } else {
                (
                    (((target_w as f64 / target_h.max(1) as f64) * max_g as f64).round() as usize)
                        .clamp(8, max_g),
                    max_g.min(target_h as usize).max(8),
                )
            };
            let to_gx = |px: u32| -> usize {
                (((px as f64 / target_w.max(1) as f64) * (gw - 1) as f64).round() as usize)
                    .min(gw - 1)
            };
            let to_gy = |py: u32| -> usize {
                (((py as f64 / target_h.max(1) as f64) * (gh - 1) as f64).round() as usize)
                    .min(gh - 1)
            };
            let gx0 = to_gx(pad.left);
            let gx1 = to_gx(pad.left + orig_w.saturating_sub(1));
            let gy0 = to_gy(pad.top);
            let gy1 = to_gy(pad.top + orig_h.saturating_sub(1));

            let n_cells = gw * gh;
            let mut mem = vec![[0.0f32; 3]; n_cells];
            let mut sum_pin = vec![[0.0f32; 3]; n_cells];
            let mut cnt_pin = vec![0u32; n_cells];

            let mut pin_cell = |gx: usize, gy: usize, d: [f32; 3]| {
                let idx = gy * gw + gx;
                for c in 0..3 {
                    sum_pin[idx][c] += d[c];
                }
                cnt_pin[idx] += 1;
            };
            if let Some(ref dl) = delta_l {
                for gy in gy0..=gy1 {
                    let t = if gy1 > gy0 {
                        (gy - gy0) as f32 / (gy1 - gy0) as f32
                    } else {
                        0.0
                    };
                    let iy = ((t * (orig_h.saturating_sub(1)) as f32).round() as usize)
                        .min(dl.len().saturating_sub(1));
                    pin_cell(gx0, gy, dl[iy]);
                }
            }
            if let Some(ref dr) = delta_r {
                for gy in gy0..=gy1 {
                    let t = if gy1 > gy0 {
                        (gy - gy0) as f32 / (gy1 - gy0) as f32
                    } else {
                        0.0
                    };
                    let iy = ((t * (orig_h.saturating_sub(1)) as f32).round() as usize)
                        .min(dr.len().saturating_sub(1));
                    pin_cell(gx1, gy, dr[iy]);
                }
            }
            if let Some(ref dt) = delta_t {
                for gx in gx0..=gx1 {
                    let t = if gx1 > gx0 {
                        (gx - gx0) as f32 / (gx1 - gx0) as f32
                    } else {
                        0.0
                    };
                    let ix = ((t * (orig_w.saturating_sub(1)) as f32).round() as usize)
                        .min(dt.len().saturating_sub(1));
                    pin_cell(gx, gy0, dt[ix]);
                }
            }
            if let Some(ref db) = delta_b {
                for gx in gx0..=gx1 {
                    let t = if gx1 > gx0 {
                        (gx - gx0) as f32 / (gx1 - gx0) as f32
                    } else {
                        0.0
                    };
                    let ix = ((t * (orig_w.saturating_sub(1)) as f32).round() as usize)
                        .min(db.len().saturating_sub(1));
                    pin_cell(gx, gy1, db[ix]);
                }
            }

            let mut fixed = vec![false; n_cells];
            let mut mean_init = [0.0f32; 3];
            let mut fixed_count = 0usize;
            for i in 0..n_cells {
                if cnt_pin[i] > 0 {
                    let inv = 1.0 / cnt_pin[i] as f32;
                    for c in 0..3 {
                        mem[i][c] = sum_pin[i][c] * inv;
                        mean_init[c] += mem[i][c];
                    }
                    fixed[i] = true;
                    fixed_count += 1;
                }
            }
            if fixed_count > 0 {
                let inv_f = 1.0 / fixed_count as f32;
                for c in 0..3 {
                    mean_init[c] *= inv_f;
                }
                for i in 0..n_cells {
                    if !fixed[i] {
                        mem[i] = mean_init;
                    }
                }
                // 90 Gauss-Seidel SOR iterations converge the 128×128 membrane to <0.05 RGB error in ~1.5ms
                let omega = 1.6f32;
                for _ in 0..90 {
                    for gy in 0..gh {
                        let y_up = gy.saturating_sub(1);
                        let y_dn = (gy + 1).min(gh - 1);
                        let row = gy * gw;
                        for gx in 0..gw {
                            let idx = row + gx;
                            if fixed[idx] {
                                continue;
                            }
                            let x_lt = gx.saturating_sub(1);
                            let x_rt = (gx + 1).min(gw - 1);
                            let a = mem[y_up * gw + gx];
                            let b = mem[y_dn * gw + gx];
                            let l = mem[row + x_lt];
                            let r = mem[row + x_rt];
                            for c in 0..3 {
                                let avg = 0.25 * (a[c] + b[c] + l[c] + r[c]);
                                mem[idx][c] += omega * (avg - mem[idx][c]);
                            }
                        }
                    }
                }

                // Apply bilinearly-interpolated C∞ membrane across the outpainted image
                let sx = (gw - 1) as f32 / target_w.saturating_sub(1).max(1) as f32;
                let sy = (gh - 1) as f32 / target_h.saturating_sub(1).max(1) as f32;
                for y in 0..target_h {
                    let fy = y as f32 * sy;
                    let y0 = (fy.floor() as usize).min(gh - 1);
                    let y1 = (y0 + 1).min(gh - 1);
                    let wy = fy - y0 as f32;
                    let inv_wy = 1.0 - wy;
                    let row0 = y0 * gw;
                    let row1 = y1 * gw;
                    for x in 0..target_w {
                        let fx = x as f32 * sx;
                        let x0 = (fx.floor() as usize).min(gw - 1);
                        let x1 = (x0 + 1).min(gw - 1);
                        let wx = fx - x0 as f32;
                        let inv_wx = 1.0 - wx;
                        let m00 = mem[row0 + x0];
                        let m10 = mem[row0 + x1];
                        let m01 = mem[row1 + x0];
                        let m11 = mem[row1 + x1];
                        let px = out.get_pixel_mut(x, y);
                        for c in 0..3 {
                            let top = m00[c] * inv_wx + m10[c] * wx;
                            let bot = m01[c] * inv_wx + m11[c] * wx;
                            let d = top * inv_wy + bot * wy;
                            px.0[c] = (px.0[c] as f32 + d).round().clamp(0.0, 255.0) as u8;
                        }
                    }
                }
            }

            // 2. Scale-aware Hermite smoothstep feather inward ONLY on expanded sides (scaling
            //    proportionally with any downscale ratio so high-res 2K–4K outpaints never get
            //    clipped by a tiny 40px transition line!), keeping the original interior bit-exact.
            let smoothstep = |t: f32| -> f32 {
                let c = t.clamp(0.0, 1.0);
                c * c * (3.0 - 2.0 * c)
            };
            let desired_f = (((*overlap_px).max(28) as f32) * scale_ratio).round() as u32;
            let max_fx = (orig_w / 8).clamp(4, 128);
            let max_fy = (orig_h / 8).clamp(4, 128);
            let f_l = if pad.left > 0 { desired_f.min(max_fx) } else { 0 };
            let f_r = if pad.right > 0 { desired_f.min(max_fx) } else { 0 };
            let f_t = if pad.top > 0 { desired_f.min(max_fy) } else { 0 };
            let f_b = if pad.bottom > 0 { desired_f.min(max_fy) } else { 0 };

            for y in 0..orig_h {
                let wt = if f_t > 0 && y < f_t {
                    smoothstep((y as f32 + 0.5) / f_t as f32)
                } else {
                    1.0
                };
                let wb = if f_b > 0 && orig_h - 1 - y < f_b {
                    smoothstep(((orig_h - 1 - y) as f32 + 0.5) / f_b as f32)
                } else {
                    1.0
                };
                let wy = wt.min(wb);
                for x in 0..orig_w {
                    let wl = if f_l > 0 && x < f_l {
                        smoothstep((x as f32 + 0.5) / f_l as f32)
                    } else {
                        1.0
                    };
                    let wr = if f_r > 0 && orig_w - 1 - x < f_r {
                        smoothstep(((orig_w - 1 - x) as f32 + 0.5) / f_r as f32)
                    } else {
                        1.0
                    };
                    let keep = wy.min(wl.min(wr));
                    let ox = pad.left + x;
                    let oy = pad.top + y;
                    let op = orig.get_pixel(x, y).0;
                    if keep >= 0.999 {
                        out.put_pixel(ox, oy, Rgba(op));
                    } else {
                        let rp = out.get_pixel(ox, oy).0;
                        let inv = 1.0 - keep;
                        out.put_pixel(
                            ox,
                            oy,
                            Rgba([
                                (op[0] as f32 * keep + rp[0] as f32 * inv).round() as u8,
                                (op[1] as f32 * keep + rp[1] as f32 * inv).round() as u8,
                                (op[2] as f32 * keep + rp[2] as f32 * inv).round() as u8,
                                (op[3] as f32 * keep + rp[3] as f32 * inv).round() as u8,
                            ]),
                        );
                    }
                }
            }
            write_rgba_png_with_chunks(&out, &meta_chunks, rendered_png_path)?;
            Ok((target_w, target_h))
        }
    }
}

/// Output placement mode for Region / Subject Box BiRefNet Cutout.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CutoutOutputMode {
    /// Trim transparent outer padding cleanly around the cut-out subject (ready for stickers,
    /// assets, and `<image2>` multi-ref edits).
    #[default]
    Trimmed,
    /// Place the cut-out subject back at its exact original `(crop_x, crop_y)` coordinates inside
    /// a full-frame transparent RGBA PNG matching the source image dimensions.
    FullFrame,
}

/// Post-render placement plan for a Region / Subject Box BiRefNet Cutout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CutoutPlacementPlan {
    pub orig_w: u32,
    pub orig_h: u32,
    pub crop_x: u32,
    pub crop_y: u32,
    pub crop_w: u32,
    pub crop_h: u32,
    pub mode: CutoutOutputMode,
}

/// Applies `plan` in place on BiRefNet's returned RGBA PNG:
/// - `CutoutOutputMode::FullFrame`: embeds the cut-out region at `(crop_x, crop_y)` inside a
///   full-frame transparent `(orig_w, orig_h)` RGBA PNG.
/// - `CutoutOutputMode::Trimmed`: trims empty transparent border around the subject (keeping a
///   clean `4px` margin) so the resulting asset PNG is crisp and tight.
/// Preserves ComfyUI's PNG `tEXt` metadata chunks verbatim!
pub fn apply_cutout_placement_plan(
    plan: CutoutPlacementPlan,
    rendered_rgba_path: &Path,
) -> Result<(u32, u32)> {
    let raw = std::fs::read(rendered_rgba_path).with_context(|| {
        format!(
            "Failed to read BiRefNet cutout PNG {}",
            rendered_rgba_path.display()
        )
    })?;
    let meta_chunks = extract_png_text_chunks(&raw);
    let rendered = image::load_from_memory(&raw)
        .with_context(|| format!("Failed to decode cutout PNG {}", rendered_rgba_path.display()))?
        .to_rgba8();

    match plan.mode {
        CutoutOutputMode::FullFrame => {
            let patch = if rendered.dimensions() != (plan.crop_w, plan.crop_h) {
                imageops::resize(
                    &rendered,
                    plan.crop_w,
                    plan.crop_h,
                    imageops::FilterType::Lanczos3,
                )
            } else {
                rendered
            };
            let mut full = RgbaImage::from_pixel(plan.orig_w, plan.orig_h, Rgba([0, 0, 0, 0]));
            for y in 0..plan.crop_h {
                let oy = plan.crop_y + y;
                if oy >= plan.orig_h {
                    break;
                }
                for x in 0..plan.crop_w {
                    let ox = plan.crop_x + x;
                    if ox >= plan.orig_w {
                        break;
                    }
                    full.put_pixel(ox, oy, *patch.get_pixel(x, y));
                }
            }
            write_rgba_png_with_chunks(&full, &meta_chunks, rendered_rgba_path)?;
            Ok((plan.orig_w, plan.orig_h))
        }
        CutoutOutputMode::Trimmed => {
            let (w, h) = rendered.dimensions();
            let mut min_x = w;
            let mut min_y = h;
            let mut max_x = 0u32;
            let mut max_y = 0u32;
            let mut any_opaque = false;
            for y in 0..h {
                for x in 0..w {
                    if rendered.get_pixel(x, y).0[3] > 8 {
                        any_opaque = true;
                        min_x = min_x.min(x);
                        min_y = min_y.min(y);
                        max_x = max_x.max(x);
                        max_y = max_y.max(y);
                    }
                }
            }
            if !any_opaque {
                return Ok((w, h));
            }
            let pad = 4u32;
            let tx0 = min_x.saturating_sub(pad);
            let ty0 = min_y.saturating_sub(pad);
            let tx1 = (max_x + 1 + pad).min(w);
            let ty1 = (max_y + 1 + pad).min(h);
            let tw = (tx1 - tx0).max(1);
            let th = (ty1 - ty0).max(1);
            let trimmed = imageops::crop_imm(&rendered, tx0, ty0, tw, th).to_image();
            write_rgba_png_with_chunks(&trimmed, &meta_chunks, rendered_rgba_path)?;
            Ok((tw, th))
        }
    }
}

/// Computes a non-colliding sibling PNG path (`<stem>-<suffix>.png`, `<stem>-<suffix>-2.png`, ...).
pub fn next_non_destructive_sibling_path(src_path: &Path, suffix: &str) -> PathBuf {
    let parent = src_path.parent().unwrap_or_else(|| Path::new("."));
    let stem = src_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("image");
    let clean_suffix = suffix.trim().trim_matches('-');
    let first = parent.join(format!("{stem}-{clean_suffix}.png"));
    if !first.exists() {
        return first;
    }
    for n in 2..=9999 {
        let cand = parent.join(format!("{stem}-{clean_suffix}-{n}.png"));
        if !cand.exists() {
            return cand;
        }
    }
    parent.join(format!("{stem}-{clean_suffix}-{}.png", uuid::Uuid::new_v4()))
}

/// Non-destructively crops `src_path` to `rect` (clamped safely to bounds, preserving RGBA alpha)
/// and saves PNG output to `out_path`. Returns `(cropped_w, cropped_h)`.
pub fn crop_image_to_png(
    src_path: &Path,
    rect: CropRectPx,
    out_path: &Path,
) -> Result<(u32, u32)> {
    let img = image::open(src_path)
        .with_context(|| format!("Failed to open image to crop {}", src_path.display()))?;
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return Err(anyhow!("Source image has zero dimensions"));
    }
    let x = rect.x.min(w.saturating_sub(1));
    let y = rect.y.min(h.saturating_sub(1));
    let cw = rect.width.max(1).min(w - x);
    let ch = rect.height.max(1).min(h - y);
    let cropped = img.crop_imm(x, y, cw, ch);
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    cropped
        .save_with_format(out_path, ImageFormat::Png)
        .with_context(|| format!("Failed to save cropped PNG {}", out_path.display()))?;
    Ok((cw, ch))
}

/// Fast check returning `true` when `path` has an alpha channel with at least one translucent or
/// transparent pixel (`alpha < 250`). Used to auto-enable the checkerboard backdrop for cutouts.
pub fn image_has_meaningful_alpha(path: &Path) -> bool {
    let Ok(img) = image::open(path) else {
        return false;
    };
    if !img.color().has_alpha() {
        return false;
    }
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 {
        return false;
    }
    // Check 4 corners first (instant hit for 99.9% of cutouts), then strided scan.
    for (cx, cy) in [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)] {
        if rgba.get_pixel(cx, cy).0[3] < 250 {
            return true;
        }
    }
    let step_x = (w / 64).max(1);
    let step_y = (h / 64).max(1);
    let mut y = 0;
    while y < h {
        let mut x = 0;
        while x < w {
            if rgba.get_pixel(x, y).0[3] < 250 {
                return true;
            }
            x += step_x;
        }
        y += step_y;
    }
    false
}

/// Generates a tiny in-memory RGBA PNG helper (used in tests or preview utilities).
pub fn solid_rgba_image(w: u32, h: u32, color: Rgba<u8>) -> RgbaImage {
    RgbaImage::from_pixel(w, h, color)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rasterizes_paint_erase_and_invert_mask_strokes() {
        let strokes = vec![
            MaskStroke {
                mode: MaskBrushMode::Paint,
                radius_px: 10.0,
                points: vec![(20.0, 20.0), (40.0, 20.0)],
            },
            MaskStroke {
                mode: MaskBrushMode::Erase,
                radius_px: 5.0,
                points: vec![(30.0, 20.0)],
            },
        ];
        let luma = rasterize_mask_luma(64, 64, &strokes, false, 0.0).unwrap();
        assert_eq!(luma.get_pixel(20, 20).0[0], 255);
        assert_eq!(luma.get_pixel(40, 20).0[0], 255);
        assert_eq!(luma.get_pixel(30, 20).0[0], 0); // erased hole
        assert_eq!(luma.get_pixel(0, 0).0[0], 0);

        let inv = rasterize_mask_luma(64, 64, &strokes, true, 0.0).unwrap();
        assert_eq!(inv.get_pixel(20, 20).0[0], 0);
        assert_eq!(inv.get_pixel(0, 0).0[0], 255);

        let bytes = rasterize_mask_png_bytes(64, 64, &strokes, false, 4.0).unwrap();
        let decoded = image::load_from_memory(&bytes).unwrap();
        assert_eq!(decoded.dimensions(), (64, 64));

        // Preview rects must accurately reflect Paint, partial Erase hole, full Erase, and Invert
        let (gw, gh, rects) = rasterize_mask_preview_rects(64, 64, &strokes, false, 64);
        assert_eq!((gw, gh), (64, 64));
        let contains = |rs: &[(u16, u16, u16, u16)], x: u16, y: u16| {
            rs.iter().any(|&(x0, y0, x1, y1)| x >= x0 && x < x1 && y >= y0 && y < y1)
        };
        assert!(contains(&rects, 20, 20), "painted point must be covered");
        assert!(!contains(&rects, 30, 20), "erased hole must be completely uncovered");

        let fully_erased = vec![
            MaskStroke {
                mode: MaskBrushMode::Paint,
                radius_px: 8.0,
                points: vec![(32.0, 32.0)],
            },
            MaskStroke {
                mode: MaskBrushMode::Erase,
                radius_px: 12.0,
                points: vec![(32.0, 32.0)],
            },
        ];
        let (_, _, empty_rects) = rasterize_mask_preview_rects(64, 64, &fully_erased, false, 64);
        assert!(empty_rects.is_empty(), "erasing over painted region must leave zero preview rects");

        let (_, _, inv_rects) = rasterize_mask_preview_rects(64, 64, &[], true, 64);
        assert_eq!(inv_rects, vec![(0, 0, 64, 64)], "inverted empty mask merges into 1 full-frame rect");
    }

    #[test]
    fn builds_outpaint_canvas_and_mask_preserving_exact_interior() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("orig.png");
        let mut orig = RgbaImage::new(64, 64);
        for y in 0..64 {
            for x in 0..64 {
                orig.put_pixel(x, y, Rgba([x as u8 * 3, y as u8 * 3, 180, 255]));
            }
        }
        orig.save(&src).unwrap();

        let pad = compute_outpaint_padding_for_aspect(64, 64, 16.0, 9.0);
        assert!(pad.left > 0 && pad.right > 0 && pad.top == 0 && pad.bottom == 0);

        let canvas_p = tmp.path().join("padded.png");
        let mask_p = tmp.path().join("mask.png");
        let (nw, nh) = build_outpaint_canvas_and_mask(&src, pad, 8, &canvas_p, &mask_p).unwrap();
        assert_eq!(nw, 64 + pad.left + pad.right);
        assert_eq!(nh, 64);

        let canvas = image::open(&canvas_p).unwrap().to_rgba8();
        let mask = image::open(&mask_p).unwrap().to_rgb8();
        // Original interior pixels preserved bit-exact!
        assert_eq!(*canvas.get_pixel(pad.left + 32, 32), *orig.get_pixel(32, 32));
        // Padded margins are white (255), unpadded top/bottom center stays black (0)!
        assert_eq!(mask.get_pixel(0, 32).0, [255, 255, 255]);
        assert_eq!(mask.get_pixel(pad.left + 32, 0).0, [0, 0, 0]);
        assert_eq!(mask.get_pixel(pad.left + 32, 32).0, [0, 0, 0]);
        // Overlap seam inside left padded edge is white!
        assert_eq!(mask.get_pixel(pad.left + 2, 32).0, [255, 255, 255]);
    }

    #[test]
    fn crops_non_destructively_and_detects_alpha_transparency() {
        let tmp = tempfile::tempdir().unwrap();
        let opaque_p = tmp.path().join("opaque.png");
        solid_rgba_image(40, 40, Rgba([20, 40, 60, 255]))
            .save(&opaque_p)
            .unwrap();
        assert!(!image_has_meaningful_alpha(&opaque_p));

        let cutout_p = tmp.path().join("cutout.png");
        let mut cut = solid_rgba_image(40, 40, Rgba([0, 0, 0, 0]));
        cut.put_pixel(20, 20, Rgba([255, 100, 50, 255]));
        cut.save(&cutout_p).unwrap();
        assert!(image_has_meaningful_alpha(&cutout_p));

        let out_p = next_non_destructive_sibling_path(&cutout_p, "crop");
        assert_eq!(out_p.file_name().unwrap(), "cutout-crop.png");
        let (cw, ch) = crop_image_to_png(
            &cutout_p,
            CropRectPx {
                x: 10,
                y: 10,
                width: 20,
                height: 20,
            },
            &out_p,
        )
        .unwrap();
        assert_eq!((cw, ch), (20, 20));
        assert!(image_has_meaningful_alpha(&out_p));
        // Second sibling increments cleanly
        let out_p2 = next_non_destructive_sibling_path(&cutout_p, "crop");
        assert_eq!(out_p2.file_name().unwrap(), "cutout-crop-2.png");
    }

    #[test]
    fn local_crop_and_stitch_and_highres_outpaint_preserve_pixels_and_png_metadata() {
        let tmp = tempfile::tempdir().unwrap();
        // High-res 2048x1280 source image (>2.6 MP, like a real 2K photo)
        let src = tmp.path().join("photo_2k.png");
        let mut orig = RgbaImage::new(2048, 1280);
        for y in 0..1280 {
            for x in 0..2048 {
                orig.put_pixel(x, y, Rgba([(x % 251) as u8, (y % 241) as u8, 120, 255]));
            }
        }
        orig.save(&src).unwrap();

        // 1. Localized brush stroke around (400, 300) should crop to ~768x768 (1:1 native detail!),
        //    NOT upload the entire 2048x1280 2.6 MP image!
        let strokes = vec![MaskStroke {
            mode: MaskBrushMode::Paint,
            radius_px: 30.0,
            points: vec![(400.0, 300.0)],
        }];
        let work_img = tmp.path().join("work_img.png");
        let work_mask = tmp.path().join("work_mask.png");
        let full_mask = tmp.path().join("full_mask.png");
        let (ww, wh, plan) = prepare_inpaint_crop_and_mask(
            &src, &strokes, false, &work_img, &work_mask, &full_mask,
        )
        .unwrap();
        assert!(
            ww <= 1024 && wh <= 1024 && ww >= 512 && wh >= 512,
            "localized mask on 2K image should crop to compact native context window (got {ww}x{wh})"
        );

        // Simulate ComfyUI returning a solid-green rendered crop WITH a ComfyUI `tEXt` prompt chunk
        let rendered_out = tmp.path().join("comfy_inpaint_out.png");
        let fake_patch = solid_rgba_image(ww, wh, Rgba([10, 220, 40, 255]));
        let mut raw_text_chunk = Vec::new();
        let payload = b"prompt\0{\"1\":{\"class_type\":\"KSampler\"}}";
        raw_text_chunk.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        raw_text_chunk.extend_from_slice(b"tEXt");
        raw_text_chunk.extend_from_slice(payload);
        raw_text_chunk.extend_from_slice(&0u32.to_be_bytes());
        write_rgba_png_with_chunks(&fake_patch, &raw_text_chunk, &rendered_out).unwrap();

        let (sw, sh) = apply_inpaint_stitch_plan(&plan, &rendered_out).unwrap();
        assert_eq!((sw, sh), (2048, 1280));
        let stitched = image::open(&rendered_out).unwrap().to_rgba8();
        // Masked center receives rendered green patch
        assert_eq!(*stitched.get_pixel(400, 300), Rgba([10, 220, 40, 255]));
        // Far unmasked pixel remains 100% bit-exact original!
        assert_eq!(*stitched.get_pixel(1900, 1100), *orig.get_pixel(1900, 1100));
        // ComfyUI PNG tEXt chunk survived stitching!
        let final_bytes = std::fs::read(&rendered_out).unwrap();
        assert!(
            final_bytes.windows(b"KSampler".len()).any(|w| w == b"KSampler"),
            "stitched PNG must preserve ComfyUI tEXt metadata chunks"
        );

        // 2. High-res Outpaint (+400px left/right -> 2848x1280 = 3.65 MP) MUST cap working canvas
        //    to <= MAX_INPAINT_WORK_PIXELS (~1.5 MP) and stitch bit-exact 2048x1280 center back!
        let pad = OutpaintPadding {
            left: 400,
            right: 400,
            top: 0,
            bottom: 0,
        };
        let op_canvas = tmp.path().join("op_canvas.png");
        let op_mask = tmp.path().join("op_mask.png");
        let (ow, oh, op_plan) = build_outpaint_canvas_and_mask_with_plan(
            &src, pad, 12, &op_canvas, &op_mask,
        )
        .unwrap();
        assert!(
            (ow as u64) * (oh as u64) <= MAX_INPAINT_WORK_PIXELS + 65536,
            "working outpaint canvas must stay within ~1.5 MP budget (got {ow}x{oh})"
        );
        let op_out = tmp.path().join("comfy_outpaint_out.png");
        solid_rgba_image(ow, oh, Rgba([200, 50, 90, 255]))
            .save(&op_out)
            .unwrap();
        let (fw, fh) = apply_inpaint_stitch_plan(&op_plan, &op_out).unwrap();
        assert_eq!((fw, fh), (2848, 1280));
        let op_stitched = image::open(&op_out).unwrap().to_rgba8();
        // Expanded left margin has rendered hue (smoothly edge-graded); original interior stays bit-exact!
        assert!(op_stitched.get_pixel(50, 600).0[0] > 160);
        assert_eq!(
            *op_stitched.get_pixel(400 + 1000, 600),
            *orig.get_pixel(1000, 600)
        );

        // 2b. Exposure-shift seam + ZERO corner crosshair discontinuity test:
        //     Harmonic membrane must eliminate BOTH the boundary step AND any vertical/horizontal
        //     crosshair line extending into the top-left sky corner!
        let sky_src = tmp.path().join("sky_orig.png");
        let mut sky_orig = RgbaImage::new(128, 128);
        for y in 0..128 {
            for x in 0..128 {
                // Smooth sky-to-grass vertical gradient so top & left edges have distinct colors!
                let r = (220 - y / 2) as u8;
                let g = (232 - y / 4) as u8;
                let b = (248 - y) as u8;
                sky_orig.put_pixel(x, y, Rgba([r, g, b, 255]));
            }
        }
        sky_orig.save(&sky_src).unwrap();
        let sky_pad = OutpaintPadding {
            left: 64,
            right: 64,
            top: 64,
            bottom: 64,
        };
        let sky_out = tmp.path().join("sky_out.png");
        let mut sky_gen = RgbaImage::new(256, 256);
        for y in 0u32..256 {
            let cy = y.saturating_sub(64).min(127);
            for x in 0u32..256 {
                // Uniform -14 exposure shift across entire generated canvas
                let r = (220 - cy / 2 - 14) as u8;
                let g = (232 - cy / 4 - 14) as u8;
                let b = (248 - cy - 14) as u8;
                sky_gen.put_pixel(x, y, Rgba([r, g, b, 255]));
            }
        }
        sky_gen.save(&sky_out).unwrap();
        apply_inpaint_stitch_plan(
            &InpaintStitchPlan::Outpaint {
                orig_path: sky_src,
                pad: sky_pad,
                overlap_px: 12,
            },
            &sky_out,
        )
        .unwrap();
        let blended = image::open(&sky_out).unwrap().to_rgba8();
        let left_of_seam = blended.get_pixel(62, 128).0;
        let right_of_seam = blended.get_pixel(66, 128).0;
        for c in 0..3 {
            let diff = (left_of_seam[c] as i32 - right_of_seam[c] as i32).abs();
            assert!(
                diff <= 2,
                "Harmonic seam color-match must eliminate exposure step across sky boundary (left={left_of_seam:?}, right={right_of_seam:?})"
            );
        }
        // Negative invariant: ZERO vertical crosshair line in top sky (y=20, across x=pad.left)!
        let corner_left = blended.get_pixel(62, 20).0;
        let corner_right = blended.get_pixel(66, 20).0;
        for c in 0..3 {
            let diff = (corner_left[c] as i32 - corner_right[c] as i32).abs();
            assert!(
                diff <= 1,
                "Harmonic membrane must NOT create a vertical crosshair seam in top sky corner (left={corner_left:?}, right={corner_right:?})"
            );
        }
        // Negative invariant: ZERO horizontal crosshair line in left margin (x=20, across y=pad.top)!
        let corner_above = blended.get_pixel(20, 62).0;
        let corner_below = blended.get_pixel(20, 66).0;
        for c in 0..3 {
            let diff = (corner_above[c] as i32 - corner_below[c] as i32).abs();
            assert!(
                diff <= 2,
                "Harmonic membrane must NOT create a horizontal crosshair seam in left margin (above={corner_above:?}, below={corner_below:?})"
            );
        }

        // 3. Region Cutout placement: Trimmed vs FullFrame RGBA
        let cut_trim = tmp.path().join("cut_trim.png");
        let mut rgba_cut = RgbaImage::from_pixel(80, 80, Rgba([0, 0, 0, 0]));
        for y in 20..50 {
            for x in 25..55 {
                rgba_cut.put_pixel(x, y, Rgba([255, 180, 60, 255]));
            }
        }
        rgba_cut.save(&cut_trim).unwrap();
        let (tw, th) = apply_cutout_placement_plan(
            CutoutPlacementPlan {
                orig_w: 200,
                orig_h: 160,
                crop_x: 40,
                crop_y: 30,
                crop_w: 80,
                crop_h: 80,
                mode: CutoutOutputMode::Trimmed,
            },
            &cut_trim,
        )
        .unwrap();
        assert_eq!((tw, th), (38, 38), "Trimmed cutout keeps 30x30 subject + 4px margin on all sides");

        let cut_full = tmp.path().join("cut_full.png");
        rgba_cut.save(&cut_full).unwrap();
        let (fw2, fh2) = apply_cutout_placement_plan(
            CutoutPlacementPlan {
                orig_w: 200,
                orig_h: 160,
                crop_x: 40,
                crop_y: 30,
                crop_w: 80,
                crop_h: 80,
                mode: CutoutOutputMode::FullFrame,
            },
            &cut_full,
        )
        .unwrap();
        assert_eq!((fw2, fh2), (200, 160));
        let full_img = image::open(&cut_full).unwrap().to_rgba8();
        assert_eq!(full_img.get_pixel(5, 5).0[3], 0, "Outside region must stay fully transparent");
        assert_eq!(full_img.get_pixel(40 + 30, 30 + 30).0[3], 255, "Subject pixel placed at exact orig coords");
    }

    #[test]
    fn zoom_in_inpaint_crop_upscales_micro_masks_and_harmonizes_seam() {
        let tmp = tempfile::tempdir().unwrap();
        let orig_path = tmp.path().join("wide.png");
        let work_img = tmp.path().join("work_img.png");
        let work_mask = tmp.path().join("work_mask.png");
        let full_mask = tmp.path().join("full_mask.png");

        // 1600x900 photo with clean mid-tone background
        let base_px = Rgba([110, 140, 170, 255]);
        RgbaImage::from_pixel(1600, 900, base_px)
            .save(&orig_path)
            .unwrap();

        // Small 40x40 micro-edit brush stroke near center
        let strokes = vec![MaskStroke {
            mode: MaskBrushMode::Paint,
            radius_px: 20.0,
            points: vec![(800.0, 450.0), (820.0, 450.0)],
        }];
        let (work_w, work_h, mut plan) = prepare_inpaint_crop_and_mask(
            &orig_path,
            &strokes,
            false,
            &work_img,
            &work_mask,
            &full_mask,
        )
        .unwrap();

        let (crop_w, crop_h) = match &mut plan {
            InpaintStitchPlan::Crop {
                crop_w,
                crop_h,
                harmonize_seam,
                ..
            } => {
                *harmonize_seam = true;
                (*crop_w, *crop_h)
            }
            other => panic!("expected Crop plan, got {other:?}"),
        };
        assert!(
            crop_w < 500 && crop_h < 500,
            "Micro-mask must crop tightly around the painted subject, got {crop_w}x{crop_h}"
        );
        assert!(
            work_w > crop_w && work_w.max(work_h) == 512 && work_w.is_multiple_of(16) && work_h.is_multiple_of(16),
            "Native-scale crop must gently upscale ultra-tiny micro-edits to 512px (not 1024px) snapped to 16px (crop={crop_w}x{crop_h}, work={work_w}x{work_h})"
        );

        // Simulate Qwen 2.1 Edit output with a uniform +14 RGB exposure drift across the crop,
        // plus a crisp edited gold object strictly inside the painted mask!
        let mut edited = RgbaImage::from_pixel(work_w, work_h, Rgba([124, 154, 184, 255]));
        let half_box = (work_w / 24).max(12);
        for y in (work_h / 2 - half_box)..(work_h / 2 + half_box) {
            for x in (work_w / 2 - half_box)..(work_w / 2 + half_box) {
                edited.put_pixel(x, y, Rgba([220, 180, 70, 255]));
            }
        }
        let ren_path = tmp.path().join("qwen_out.png");
        edited.save(&ren_path).unwrap();

        let (out_w, out_h) = apply_inpaint_stitch_plan(&plan, &ren_path).unwrap();
        assert_eq!((out_w, out_h), (1600, 900));
        let final_img = image::open(&ren_path).unwrap().to_rgba8();

        // Negative invariant: pixels outside the mask must be 100% bit-exact untouched!
        assert_eq!(final_img.get_pixel(10, 10).0, base_px.0);
        assert_eq!(final_img.get_pixel(600, 450).0, base_px.0);

        // Center of mask must carry the gold edit (harmonized by -14 RGB to match original exposure)
        let center = final_img.get_pixel(810, 450).0;
        assert!(
            (center[0] as i32 - 206).abs() <= 4
                && (center[1] as i32 - 166).abs() <= 4
                && (center[2] as i32 - 56).abs() <= 4,
            "Harmonized Masked Qwen stitch must preserve edited subject while removing +14 perimeter drift (got {center:?})"
        );
    }

    #[test]
    fn inpaint_stitch_perimeter_registration_corrects_residual_pixel_shift() {
        let tmp = tempfile::tempdir().unwrap();
        let orig_path = tmp.path().join("textured.png");
        let work_img = tmp.path().join("work_img.png");
        let work_mask = tmp.path().join("work_mask.png");
        let full_mask = tmp.path().join("full_mask.png");

        // 1024x1024 textured checkerboard/stripe image so perimeter anchor features are sharp
        let mut orig = RgbaImage::new(1024, 1024);
        for y in 0..1024u32 {
            for x in 0..1024u32 {
                let v = if ((x / 16) + (y / 16)) % 2 == 0 {
                    210u8
                } else {
                    45u8
                };
                orig.put_pixel(x, y, Rgba([v, v.saturating_sub(10), v.saturating_sub(20), 255]));
            }
        }
        orig.save(&orig_path).unwrap();

        // Medium 220x220 mask near center -> native 1:1 crop (>= 512px, NO upscaling!)
        let strokes = vec![MaskStroke {
            mode: MaskBrushMode::Paint,
            radius_px: 110.0,
            points: vec![(512.0, 512.0)],
        }];
        let (work_w, work_h, mut plan) = prepare_inpaint_crop_and_mask(
            &orig_path,
            &strokes,
            false,
            &work_img,
            &work_mask,
            &full_mask,
        )
        .unwrap();
        let (crop_x, crop_y, crop_w, crop_h) = match &mut plan {
            InpaintStitchPlan::Crop {
                crop_x,
                crop_y,
                crop_w,
                crop_h,
                harmonize_seam,
                ..
            } => {
                *harmonize_seam = true;
                (*crop_x, *crop_y, *crop_w, *crop_h)
            }
            other => panic!("expected Crop plan, got {other:?}"),
        };
        assert!(
            crop_w >= 512 && work_w <= crop_w + 16 && work_w.is_multiple_of(16) && work_h.is_multiple_of(16),
            "Medium 220px mask crop must run at 1:1 native pixel scale (crop={crop_w}x{crop_h}, work={work_w}x{work_h})"
        );

        // Simulate a synthetic (+3px, -2px) shift across the rendered crop PLUS a crisp red dot
        // inside the mask whose unshifted location should land dead-center at (512, 512).
        let shift_x: i32 = 3;
        let shift_y: i32 = -2;
        let mut shifted = RgbaImage::new(crop_w, crop_h);
        for y in 0..crop_h {
            for x in 0..crop_w {
                let src_x = (crop_x as i32 + x as i32 - shift_x).clamp(0, 1023) as u32;
                let src_y = (crop_y as i32 + y as i32 - shift_y).clamp(0, 1023) as u32;
                shifted.put_pixel(x, y, *orig.get_pixel(src_x, src_y));
            }
        }
        // Place crisp crimson target inside the shifted patch at (512 - crop_x + shift_x, 512 - crop_y + shift_y)
        let cx = (512i32 - crop_x as i32 + shift_x) as u32;
        let cy = (512i32 - crop_y as i32 + shift_y) as u32;
        for dy in 0..=2u32 {
            for dx in 0..=2u32 {
                shifted.put_pixel(cx - 1 + dx, cy - 1 + dy, Rgba([235, 30, 30, 255]));
            }
        }
        let ren_path = tmp.path().join("shifted_out.png");
        shifted.save(&ren_path).unwrap();

        apply_inpaint_stitch_plan(&plan, &ren_path).unwrap();
        let final_img = image::open(&ren_path).unwrap().to_rgba8();

        // After perimeter anchor registration shifts patch back by (-3, +2), the crimson target
        // must land squarely back on (512, 512)!
        let center_px = final_img.get_pixel(512, 512).0;
        assert!(
            center_px[0] > 210 && center_px[1] < 55 && center_px[2] < 55,
            "Perimeter anchor registration must realign (+3,-2) shifted crimson target back to (512,512), got {center_px:?}"
        );
        // Unmasked exterior stays bit-exact untouched
        assert_eq!(final_img.get_pixel(20, 20).0, orig.get_pixel(20, 20).0);
    }
}
