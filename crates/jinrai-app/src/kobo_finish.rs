//! Kōbō (工房) Phase 1.6A controller:
//! - Cached `Arc<RenderImage>` GPU textures & Two-Tier 0-VRAM Local Finishing (`60–120 fps` preview + async full-res commit)
//! - 0-VRAM Retouch Brushes (`Dodge/Burn`, `Warmth/Sat`, `Soften/Sharpen`, `Clone Stamp`)
//! - AI Bridges: Vision-LLM Auto-Grade (Protocol JSON Schema), `<15 ms` OKLab Color-Match, Auto WB/Tone/Horizon/Eyedropper, & Post-Inpaint/Outpaint Seam Harmonizer
//! - Split-Wipe Before/After, 100% Pixel Loupe & Image Export (PNG / WebP / JPEG)
//! - Unified 3-Mode Workspace Switcher (`Chat | Shosai | Kōbō`) & Keep-Warm VRAM Manager

use crate::*;
use std::path::Path;

/// Converts raw GPUI-order BGRA bytes `(w, h, bgra)` into a zero-copy GPU `Arc<RenderImage>`.
pub(crate) fn bgra_to_render_image(
    width: u32,
    height: u32,
    bgra: Vec<u8>,
) -> Option<Arc<gpui_kit::gpui::RenderImage>> {
    if width == 0 || height == 0 || bgra.len() != (width as usize) * (height as usize) * 4 {
        return None;
    }
    let img = image::RgbaImage::from_raw(width, height, bgra)?;
    let frame = image::Frame::new(img);
    Some(Arc::new(gpui_kit::gpui::RenderImage::new(
        smallvec::smallvec![frame],
    )))
}

/// Returns `+1.0` for scroll-up (increase), `-1.0` for scroll-down (decrease), or `None` for
/// negligible trackpad jitter. Used by tight-focus wheelable Kōbō numeric settings.
pub(crate) fn kobo_wheel_step_dir(ev: &ScrollEvent, window: &Window) -> Option<f32> {
    let dy: f32 = match ev.delta {
        gpui_kit::gpui::ScrollDelta::Lines(pt) => pt.y,
        gpui_kit::gpui::ScrollDelta::Pixels(pt) => {
            let py: f32 = pt.y.into();
            if py.abs() < 1.5 {
                return None;
            }
            py / f32::from(window.line_height()).max(12.0)
        }
    };
    if dy.abs() < 0.01 {
        None
    } else if dy > 0.0 {
        Some(1.0)
    } else {
        Some(-1.0)
    }
}

impl JinraiApp {
    /// Replaces `self.kobo.finish_preview_image`, immediately releasing any prior GPU texture from
    /// GPUI's sprite atlas via `cx.drop_image` so brushing/scrubbing never leaks VRAM.
    pub(crate) fn set_kobo_finish_preview_image(
        &mut self,
        next: Option<Arc<gpui_kit::gpui::RenderImage>>,
        cx: &mut Context<Self>,
    ) {
        if let Some(old) = std::mem::replace(&mut self.kobo.finish_preview_image, next) {
            cx.drop_image(old, None);
        }
    }

    /// Replaces `self.kobo.mask_preview_image`, immediately releasing any prior GPU texture from
    /// GPUI's sprite atlas via `cx.drop_image`.
    pub(crate) fn set_kobo_mask_preview_image(
        &mut self,
        next: Option<Arc<gpui_kit::gpui::RenderImage>>,
        cx: &mut Context<Self>,
    ) {
        if let Some(old) = std::mem::replace(&mut self.kobo.mask_preview_image, next) {
            cx.drop_image(old, None);
        }
    }

    /// Applies an updated value for an active Finish/Retouch/Seam/Export slider drag or wheel step.
    pub(crate) fn kobo_apply_slider_value(
        &mut self,
        kind: &KoboSliderDragKind,
        val: f32,
        cx: &mut Context<Self>,
    ) {
        match kind {
            KoboSliderDragKind::Recipe(setter) => {
                setter(&mut self.kobo.finish_recipe, val);
                self.kobo.finish_recipe.clamp_all();
                self.kobo_recompute_finish_preview(cx);
            }
            KoboSliderDragKind::RetouchRadius => {
                self.kobo.retouch_radius_px = val.clamp(6.0, 220.0);
                cx.notify();
            }
            KoboSliderDragKind::RetouchStrength => {
                self.kobo.retouch_strength = val.clamp(0.05, 1.0);
                cx.notify();
            }
            KoboSliderDragKind::RetouchHardness => {
                self.kobo.retouch_hardness = val.clamp(0.0, 0.98);
                cx.notify();
            }
            KoboSliderDragKind::SeamColor { mask_path } => {
                let prev_grain = self
                    .kobo
                    .finish_recipe
                    .seam_blend
                    .as_ref()
                    .map(|s| s.grain_match)
                    .unwrap_or(0.35);
                self.kobo.finish_recipe.seam_blend = Some(SeamBlendSpec {
                    mask_path: mask_path.clone(),
                    color_strength: val.clamp(0.0, 1.0),
                    grain_match: prev_grain,
                });
                self.kobo_recompute_finish_preview(cx);
            }
            KoboSliderDragKind::SeamGrain { mask_path } => {
                let prev_color = self
                    .kobo
                    .finish_recipe
                    .seam_blend
                    .as_ref()
                    .map(|s| s.color_strength)
                    .unwrap_or(0.75);
                self.kobo.finish_recipe.seam_blend = Some(SeamBlendSpec {
                    mask_path: mask_path.clone(),
                    color_strength: prev_color,
                    grain_match: val.clamp(0.0, 1.0),
                });
                self.kobo_recompute_finish_preview(cx);
            }
            KoboSliderDragKind::ExportQuality => {
                self.kobo.export_opts.quality = val.round().clamp(40.0, 100.0) as u8;
                cx.notify();
            }
            KoboSliderDragKind::DenoiseStrength => {
                let snapped = (val.clamp(0.15, 1.0) * 100.0).round() / 100.0;
                self.config.comfyui.denoise = Some(snapped);
                self.persist_active_comfy_workflow_profile();
                cx.notify();
            }
        }
    }

    /// Updates the active slider during continuous mouse drag along its track.
    pub(crate) fn kobo_slider_drag_move(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(drag) = self.kobo.active_slider_drag.clone() else {
            return;
        };
        let bw: f32 = drag.bounds.size.width.into();
        if bw <= 4.0 {
            return;
        }
        let lx: f32 = (pos.x - drag.bounds.origin.x).into();
        let t = (lx / bw).clamp(0.0, 1.0);
        let raw = drag.min + t * (drag.max - drag.min);
        let snapped = ((raw / drag.step).round() * drag.step).clamp(drag.min, drag.max);
        self.kobo_apply_slider_value(&drag.kind, snapped, cx);
    }

    pub(crate) fn kobo_slider_drag_end(&mut self) {
        self.kobo.active_slider_drag = None;
    }
    // -------------------------------------------------------------------------
    // Unified 3-Mode Workspace Switcher (Chat | Shosai | Kōbō — Equal Peers!)
    // -------------------------------------------------------------------------

    /// Clean 1-click transition between ANY pair of `Chat`, `Shosai (書斎)`, and `Kōbō (工房)`
    /// (including direct `Shosai ↔ Kōbō`), preserving state, flushing Kōbō warm VRAM on exit,
    /// persisting `workspace_layout_mode` in SQLite, and focusing the destination workspace.
    pub(crate) fn switch_workspace_mode(
        &mut self,
        target: WorkspaceLayoutMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = self.current_workspace_layout_mode();
        if current == target {
            return;
        }
        // Dismiss transient popovers before switching workspace mode.
        self.overlays.active_picker = None;
        self.kobo.sliders_popover_open = false;
        self.kobo.export_popover_open = false;
        self.kobo.vision_reader_open = false;
        self.layout.maximized_pane = None;

        // Clean exit from current mode.
        match current {
            WorkspaceLayoutMode::Shosai => {
                self.ai_drawer.open = false;
                if self.workspace.zen_redline.is_some() {
                    self.finish_zen_redline(window, cx);
                }
                if self.layout.zen_auto_opened_doc && self.workspace.editing_file.is_some() {
                    self.save_ws_file_from_prompt(true, false, window, cx);
                }
                self.layout.zen_mode = false;
                self.layout.zen_auto_opened_doc = false;
            }
            WorkspaceLayoutMode::Kobo => {
                self.layout.kobo_mode = false;
                if let Some(prev) = self.kobo.pre_kobo_bar_mode.take() {
                    self.layout.model_bar_mode = prev;
                    self.apply_active_comfy_workflow_profile();
                }
                // Leaving Kōbō releases any warm ComfyUI VRAM cleanly in the background.
                self.kobo_flush_warm_vram_if_needed("leaving Kōbō", cx);
            }
            WorkspaceLayoutMode::Chat => {}
        }

        // Clean entry into target mode.
        match target {
            WorkspaceLayoutMode::Chat => {
                self.layout.zen_mode = false;
                self.layout.kobo_mode = false;
                self.persist_session_workspace_layout_mode();
                self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                self.status_text = SharedString::from("Switched to Chat Mode");
            }
            WorkspaceLayoutMode::Shosai => {
                self.layout.kobo_mode = false;
                self.enter_zen_mode_internal(true, window, cx);
                return;
            }
            WorkspaceLayoutMode::Kobo => {
                self.layout.zen_mode = false;
                let seed_path = self
                    .kobo
                    .path
                    .clone()
                    .filter(|p| p.is_file())
                    .or_else(|| self.comfy.active_image.clone().filter(|p| p.is_file()))
                    .or_else(|| self.deck.items.first().map(|it| it.path.clone()));
                if let Some(p) = seed_path {
                    let keep_tool = self.kobo.tool;
                    self.open_kobo_studio(p, keep_tool, None, None, None, window, cx);
                } else {
                    self.kobo.pre_kobo_bar_mode = Some(self.layout.model_bar_mode);
                    self.layout.kobo_mode = true;
                    self.sync_model_bar_for_kobo_tool(self.kobo.tool);
                    self.persist_session_workspace_layout_mode();
                    self.kobo.focus_handle.focus(window, cx);
                    self.status_text =
                        SharedString::from("Kōbō (工房) Mode — pick or import an image");
                }
            }
        }
        cx.notify();
    }

    // -------------------------------------------------------------------------
    // Keep-Warm VRAM Lifecycle (Athena / LAN ComfyUI Speedup)
    // -------------------------------------------------------------------------

    /// Determines whether `CacheCleaner` should flush VRAM (`Some(true)`) or stay warm (`Some(false)`)
    /// for a ComfyUI render targeting `(server_url, workflow_stem)`.
    /// Keeps models hot across consecutive same-engine Kōbō renders on local/LAN servers,
    /// while always flushing on remote/serverless servers or non-Kōbō single renders.
    pub(crate) fn kobo_effective_clean_cache_flag(
        &self,
        comfy_url: &str,
        _workflow_stem: &str,
    ) -> Option<bool> {
        if self.layout.kobo_mode
            && self.comfy.keep_warm_enabled
            && is_local_or_lan_url(comfy_url)
        {
            Some(false)
        } else {
            None
        }
    }

    /// Records that `workflow_stem` on `comfy_url` was intentionally kept warm in VRAM and arms
    /// a 90-second idle auto-flush timer (cancelled/reset on every subsequent Kōbō render).
    pub(crate) fn kobo_mark_comfy_warm(
        &mut self,
        comfy_url: String,
        workflow_stem: String,
        cx: &mut Context<Self>,
    ) {
        if !is_local_or_lan_url(&comfy_url) || !self.comfy.keep_warm_enabled {
            return;
        }
        self.comfy.warm_server_url = Some(comfy_url);
        self.comfy.warm_workflow_stem = Some(workflow_stem);
        self.comfy.warm_last_used = Some(Instant::now());
        self.comfy.warm_flush_seq = self.comfy.warm_flush_seq.wrapping_add(1);
        let seq = self.comfy.warm_flush_seq;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_secs(90))
                .await;
            let _ = cx.update(|cx| {
                if let Some(app) = this.upgrade() {
                    app.update(cx, |app, cx| {
                        if app.comfy.warm_flush_seq == seq
                            && !app.comfy.busy
                            && app.comfy.queue.is_empty()
                        {
                            app.kobo_flush_warm_vram_if_needed("90s idle", cx);
                        }
                    });
                }
            });
        })
        .detach();
    }

    /// If Kōbō kept a model warm on ComfyUI (and the user switches engines, leaves Kōbō, starts
    /// an Ollama turn, or hits idle timeout), asynchronously posts ComfyUI `POST /free`.
    pub(crate) fn kobo_flush_warm_vram_if_needed(
        &mut self,
        reason: &'static str,
        cx: &mut Context<Self>,
    ) {
        let Some(url) = self.comfy.warm_server_url.take() else {
            return;
        };
        let prev_wf = self.comfy.warm_workflow_stem.take();
        self.comfy.warm_last_used = None;
        self.comfy.warm_flush_seq = self.comfy.warm_flush_seq.wrapping_add(1);
        if self.comfy.busy {
            return;
        }
        let auth_hdr = self.active_comfy_auth_header();
        let timeout = self
            .config
            .providers
            .active_comfy(&self.comfy.edit_id)
            .timeout_secs;
        let global_online = self.config.providers.global_online;
        self.comfy.vram_flushing = true;
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let res = rt
                .spawn(async move {
                    let client = ComfyClient::with_auth_and_timeout(
                        url,
                        auth_hdr,
                        global_online,
                        timeout,
                    )?;
                    client.free_vram().await
                })
                .await;
            let _ = cx.update(|cx| {
                if let Some(app) = this.upgrade() {
                    app.update(cx, |app, cx| {
                        app.comfy.vram_flushing = false;
                        if matches!(res, Ok(Ok(())))
                            && let Some(wf) = prev_wf
                            && app.layout.kobo_mode
                        {
                            app.status_text = SharedString::from(format!(
                                "Unloaded cached Kōbō workflow ({wf} — {reason})"
                            ));
                        }
                        cx.notify();
                    });
                }
            });
        })
        .detach();
    }

    /// Before switching to a *different* ComfyUI workflow while a prior engine was kept warm,
    /// clears warm state cleanly (the new workflow loads freshly or we flush proactively).
    pub(crate) fn kobo_prepare_warm_vram_for_workflow(
        &mut self,
        comfy_url: &str,
        next_workflow_stem: &str,
        cx: &mut Context<Self>,
    ) {
        let same_engine = self.comfy.warm_server_url.as_deref() == Some(comfy_url)
            && self.comfy.warm_workflow_stem.as_deref() == Some(next_workflow_stem);
        if !same_engine && self.comfy.warm_server_url.is_some() {
            self.kobo_flush_warm_vram_if_needed("switching engine", cx);
        }
    }

    // -------------------------------------------------------------------------
    // Two-Tier 0-VRAM Local Finishing Engine (Proxy + 60–120 FPS Preview)
    // -------------------------------------------------------------------------

    /// Ensures the cached `<=1280px` linear-RGB working proxy is loaded off-thread for the
    /// currently open Kōbō image. Zero UI-thread PNG decode!
    pub(crate) fn kobo_ensure_finish_proxy(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.kobo.path.clone() else {
            return;
        };
        if self.kobo.finish_proxy_path.as_ref() == Some(&path)
            && (self.kobo.finish_proxy.is_some() || self.kobo.finish_proxy_loading)
        {
            if self.kobo.finish_proxy.is_some() && self.kobo.finish_preview_image.is_none() {
                self.kobo_recompute_finish_preview(cx);
            }
            return;
        }
        self.kobo.finish_proxy_path = Some(path.clone());
        self.kobo.finish_proxy = None;
        self.set_kobo_finish_preview_image(None, cx);
        self.kobo.finish_preview_dims = None;
        self.kobo.finish_preview_in_flight = false;
        self.kobo.finish_preview_dirty = false;
        self.kobo.retouch_live_session = None;
        self.kobo.finish_proxy_loading = true;

        let target_path = path.clone();
        cx.spawn(async move |this, cx| {
            let loaded = cx
                .background_executor()
                .spawn(async move {
                    FinishWorkingProxy::from_path(&target_path, DEFAULT_FINISH_PROXY_MAX_EDGE)
                })
                .await;
            let _ = cx.update(|cx| {
                if let Some(app) = this.upgrade() {
                    app.update(cx, |app, cx| {
                        if app.kobo.finish_proxy_path.as_ref() != Some(&path) {
                            return;
                        }
                        app.kobo.finish_proxy_loading = false;
                        match loaded {
                            Ok(proxy) => {
                                app.kobo.finish_proxy = Some(Arc::new(proxy));
                                app.kobo_recompute_finish_preview(cx);
                            }
                            Err(err) => {
                                app.status_text = SharedString::from(format!(
                                    "Finish proxy decode failed: {err}"
                                ));
                                cx.notify();
                            }
                        }
                    });
                }
            });
        })
        .detach();
    }

    /// Recomputes the live GPU `RenderImage` preview & 256-bin histogram off-thread on
    /// `cx.background_executor()` with latest-wins coalescing (zero UI-thread stalls & zero
    /// leaked GPU atlas textures!).
    pub(crate) fn kobo_recompute_finish_preview(&mut self, cx: &mut Context<Self>) {
        // Any non-incremental recipe edit invalidates the warm retouch session.
        self.kobo.retouch_live_session = None;
        let Some(proxy) = self.kobo.finish_proxy.clone() else {
            self.kobo_ensure_finish_proxy(cx);
            return;
        };

        if self.kobo.finish_preview_in_flight {
            self.kobo.finish_preview_dirty = true;
            return;
        }
        self.kobo.finish_preview_in_flight = true;
        self.kobo.finish_preview_dirty = false;
        self.kobo.finish_preview_seq = self.kobo.finish_preview_seq.wrapping_add(1);
        let target_path = self.kobo.finish_proxy_path.clone();
        let recipe = self.kobo.finish_recipe.clone();
        let is_identity = recipe.is_identity();

        // Resolve cached `.cube` LUT if already loaded; pass path to load off-thread if uncached.
        let cached_lut = recipe.lut_path.as_ref().and_then(|lp| {
            self.kobo
                .finish_lut_cache
                .as_ref()
                .filter(|(p, _)| p == lp)
                .map(|(_, l)| l.clone())
        });
        let uncached_lut_path = recipe
            .lut_path
            .clone()
            .filter(|_| cached_lut.is_none());

        // Resolve cached seam mask sized to proxy dimensions if already loaded.
        let seam_key = recipe
            .seam_blend
            .as_ref()
            .filter(|sb| !sb.mask_path.is_empty() && (sb.color_strength > 1e-3 || sb.grain_match > 1e-3))
            .map(|sb| (format!("{}@{}x{}", sb.mask_path, proxy.width, proxy.height), sb.mask_path.clone()));
        let cached_seam = seam_key.as_ref().and_then(|(k, _)| {
            self.kobo
                .finish_seam_mask_cache
                .as_ref()
                .filter(|(ck, _)| ck == k)
                .map(|(_, m)| m.clone())
        });
        let uncached_seam = seam_key.filter(|_| cached_seam.is_none());

        cx.spawn(async move |this, cx| {
            let computed = cx
                .background_executor()
                .spawn(async move {
                    let loaded_lut = match (cached_lut, uncached_lut_path) {
                        (Some(l), _) => (None, Some(l)),
                        (None, Some(lp)) => {
                            let parsed = CubeLut::from_file(Path::new(&lp)).ok().map(Arc::new);
                            (parsed.as_ref().map(|a| (lp, a.clone())), parsed)
                        }
                        (None, None) => (None, None),
                    };
                    let loaded_seam = match (cached_seam, uncached_seam) {
                        (Some(m), _) => (None, Some(m)),
                        (None, Some((key, mp))) => {
                            let parsed =
                                load_seam_mask_for_size(Path::new(&mp), proxy.width, proxy.height)
                                    .ok()
                                    .map(Arc::new);
                            (parsed.as_ref().map(|a| (key, a.clone())), parsed)
                        }
                        (None, None) => (None, None),
                    };
                    let (pw, ph, bgra, hist) = proxy.render_preview_bgra(
                        &recipe,
                        loaded_lut.1.as_deref(),
                        loaded_seam.1.as_deref().map(|v| v.as_slice()),
                    );
                    let img = if is_identity {
                        None
                    } else {
                        bgra_to_render_image(pw, ph, bgra)
                    };
                    (pw, ph, img, hist, is_identity, loaded_lut.0, loaded_seam.0)
                })
                .await;

            let _ = cx.update(|cx| {
                if let Some(app) = this.upgrade() {
                    app.update(cx, |app, cx| {
                        app.kobo.finish_preview_in_flight = false;
                        let (pw, ph, img, hist, was_identity, new_lut, new_seam) = computed;
                        if let Some(lut_entry) = new_lut {
                            app.kobo.finish_lut_cache = Some(lut_entry);
                        }
                        if let Some(seam_entry) = new_seam {
                            app.kobo.finish_seam_mask_cache = Some(seam_entry);
                        }
                        if app.kobo.finish_proxy_path == target_path && !app.kobo.retouch_painting {
                            app.kobo.finish_histogram = hist;
                            if was_identity {
                                app.set_kobo_finish_preview_image(None, cx);
                                app.kobo.finish_preview_dims = None;
                            } else {
                                app.set_kobo_finish_preview_image(img, cx);
                                app.kobo.finish_preview_dims = Some((pw, ph));
                            }
                            cx.notify();
                        } else if let Some(stale) = img {
                            cx.drop_image(stale, None);
                        }
                        if app.kobo.finish_preview_dirty {
                            app.kobo.finish_preview_dirty = false;
                            app.kobo_recompute_finish_preview(cx);
                        }
                    });
                }
            });
        })
        .detach();
    }

    pub(crate) fn kobo_reset_finish(&mut self, cx: &mut Context<Self>) {
        self.kobo.finish_recipe = FinishRecipe::default();
        self.kobo.retouch_redo.clear();
        self.kobo.finish_auto_grade_rationale = None;
        self.kobo.finish_eyedropper_active = false;
        self.kobo_recompute_finish_preview(cx);
        self.status_text = SharedString::from("Reset local finishing adjustments");
    }

    /// Commits `self.kobo.finish_recipe` at full native resolution off-thread via `spawn_blocking`,
    /// writing a lossless PNG sibling and recording 1 editable `MilestoneOp::Finish` step.
    pub(crate) fn kobo_apply_finish(&mut self, cx: &mut Context<Self>) {
        if self.kobo.finish_applying {
            return;
        }
        let Some(src_path) = self.kobo.path.clone() else {
            return;
        };
        if self.kobo.finish_recipe.is_identity() {
            self.status_text = SharedString::from("No local finishing adjustments to apply");
            cx.notify();
            return;
        }
        let mut recipe = self.kobo.finish_recipe.clone();
        recipe.clamp_all();
        let dst_path = next_non_destructive_sibling_path(&src_path, "finish");
        self.kobo.finish_applying = true;
        self.status_text = SharedString::from("Applying local finish at full resolution…");
        cx.notify();

        let src_clone = src_path.clone();
        let dst_clone = dst_path.clone();
        let rec_clone = recipe.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { apply_finish_to_file(&src_clone, &dst_clone, &rec_clone) })
                .await;
            let _ = cx.update(|cx| {
                if let Some(app) = this.upgrade() {
                    app.update(cx, |app, cx| {
                        app.kobo.finish_applying = false;
                        match res {
                            Ok((out_w, out_h)) => {
                                let dst_name = dst_path
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or("finish.png")
                                    .to_string();
                                app.comfy.active_image = Some(dst_path.clone());
                                app.refresh_deck_items();
                                app.kobo.finish_recipe = FinishRecipe::default();
                                app.kobo.retouch_redo.clear();
                                app.kobo.finish_auto_grade_rationale = None;
                                app.set_kobo_finish_preview_image(None, cx);
                                app.kobo.finish_preview_dims = None;
                                app.kobo.retouch_live_session = None;
                                app.kobo.finish_proxy = None;
                                app.kobo.finish_proxy_path = None;
                                app.notify_kobo_stage_result_with_milestone(
                                    &src_path,
                                    dst_path.clone(),
                                    None,
                                    MilestoneOp::Finish { recipe },
                                    cx,
                                );
                                app.kobo_ensure_finish_proxy(cx);
                                app.status_text = SharedString::from(format!(
                                    "Applied Finish: {dst_name} ({out_w}×{out_h})"
                                ));
                            }
                            Err(err) => {
                                app.status_text =
                                    SharedString::from(format!("Finish apply failed: {err}"));
                            }
                        }
                        cx.notify();
                    });
                }
            });
        })
        .detach();
    }

    // -------------------------------------------------------------------------
    // 0-Token Local Auto-Assist, Eyedropper, Presets, LUTs & OKLab Color-Match
    // -------------------------------------------------------------------------

    pub(crate) fn kobo_auto_wb(&mut self, cx: &mut Context<Self>) {
        let Some(proxy) = self.kobo.finish_proxy.as_ref() else {
            self.kobo_ensure_finish_proxy(cx);
            return;
        };
        let (temp, tint) = compute_auto_white_balance(proxy);
        self.kobo.finish_recipe.temperature = temp;
        self.kobo.finish_recipe.tint = tint;
        self.kobo_recompute_finish_preview(cx);
        self.status_text = SharedString::from(format!("Auto WB: Temp {temp:+.1}, Tint {tint:+.1}"));
    }

    pub(crate) fn kobo_auto_tone(&mut self, cx: &mut Context<Self>) {
        let Some(proxy) = self.kobo.finish_proxy.as_ref() else {
            self.kobo_ensure_finish_proxy(cx);
            return;
        };
        let t = compute_auto_tone(proxy);
        self.kobo.finish_recipe.exposure = t.exposure;
        self.kobo.finish_recipe.contrast = t.contrast;
        self.kobo.finish_recipe.highlights = t.highlights;
        self.kobo.finish_recipe.shadows = t.shadows;
        self.kobo.finish_recipe.whites = t.whites;
        self.kobo.finish_recipe.blacks = t.blacks;
        self.kobo_recompute_finish_preview(cx);
        self.status_text = SharedString::from(format!(
            "Auto Tone: Exp {:+.2} EV · Con {:+.0}",
            t.exposure, t.contrast
        ));
    }

    pub(crate) fn kobo_auto_horizon(&mut self, cx: &mut Context<Self>) {
        let Some(proxy) = self.kobo.finish_proxy.as_ref() else {
            self.kobo_ensure_finish_proxy(cx);
            return;
        };
        let deg = estimate_horizon_angle(proxy);
        self.kobo.finish_recipe.straighten_deg = deg;
        self.kobo.finish_recipe.auto_crop_straighten = true;
        self.kobo_recompute_finish_preview(cx);
        self.status_text = SharedString::from(if deg.abs() < 0.1 {
            "Horizon already level (0.0°)".to_string()
        } else {
            format!("Auto-leveled horizon: {deg:+.1}°")
        });
    }

    pub(crate) fn kobo_eyedropper_pick_at(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        let Some((ix, iy)) = Self::kobo_screen_to_image_px(&self.kobo, pos) else {
            return;
        };
        let (nw, nh) = self.kobo.natural_size.unwrap_or((1024, 1024));
        let nx = (ix / nw.max(1) as f32).clamp(0.0, 1.0);
        let ny = (iy / nh.max(1) as f32).clamp(0.0, 1.0);
        if let Some(proxy) = self.kobo.finish_proxy.as_ref() {
            let (temp, tint) = eyedropper_white_balance(proxy, nx, ny);
            self.kobo.finish_recipe.temperature = temp;
            self.kobo.finish_recipe.tint = tint;
            self.kobo.finish_eyedropper_active = false;
            self.kobo_recompute_finish_preview(cx);
            self.status_text =
                SharedString::from(format!("WB Eyedropper: Temp {temp:+.1}, Tint {tint:+.1}"));
        }
    }

    pub(crate) fn kobo_apply_look_preset(&mut self, preset: &FinishLookPreset, cx: &mut Context<Self>) {
        // Preserve geometry, retouch strokes, and seam blend while swapping the color look!
        let geom_rot = self.kobo.finish_recipe.rotate_90;
        let geom_fh = self.kobo.finish_recipe.flip_h;
        let geom_fv = self.kobo.finish_recipe.flip_v;
        let geom_deg = self.kobo.finish_recipe.straighten_deg;
        let geom_ac = self.kobo.finish_recipe.auto_crop_straighten;
        let geom_kv = self.kobo.finish_recipe.keystone_v;
        let geom_kh = self.kobo.finish_recipe.keystone_h;
        let retouch = self.kobo.finish_recipe.retouch_strokes.clone();
        let seam = self.kobo.finish_recipe.seam_blend.clone();

        self.kobo.finish_recipe = preset.recipe.clone();
        self.kobo.finish_recipe.rotate_90 = geom_rot;
        self.kobo.finish_recipe.flip_h = geom_fh;
        self.kobo.finish_recipe.flip_v = geom_fv;
        self.kobo.finish_recipe.straighten_deg = geom_deg;
        self.kobo.finish_recipe.auto_crop_straighten = geom_ac;
        self.kobo.finish_recipe.keystone_v = geom_kv;
        self.kobo.finish_recipe.keystone_h = geom_kh;
        self.kobo.finish_recipe.retouch_strokes = retouch;
        self.kobo.finish_recipe.seam_blend = seam;
        self.kobo.finish_recipe.note = Some(preset.name.clone());
        self.kobo_recompute_finish_preview(cx);
        self.status_text = SharedString::from(format!("Applied look preset: {}", preset.name));
    }

    pub(crate) fn kobo_save_current_look_preset(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = self
            .kobo
            .finish_preset_name_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if name.is_empty() {
            self.status_text = SharedString::from("Enter a preset name first");
            cx.notify();
            return;
        }
        let mut rec = self.kobo.finish_recipe.clone();
        // Look presets store color/tone/detail only (not image-specific geometry/strokes/seam).
        rec.rotate_90 = 0;
        rec.flip_h = false;
        rec.flip_v = false;
        rec.straighten_deg = 0.0;
        rec.keystone_v = 0.0;
        rec.keystone_h = 0.0;
        rec.retouch_strokes.clear();
        rec.seam_blend = None;
        rec.note = Some(name.clone());

        self.kobo
            .finish_user_presets
            .retain(|p| !p.name.eq_ignore_ascii_case(&name));
        self.kobo.finish_user_presets.push(FinishLookPreset {
            name: name.clone(),
            recipe: rec,
        });
        let path = default_kobo_looks_path();
        if let Err(err) = save_user_look_presets(&path, &self.kobo.finish_user_presets) {
            self.status_text = SharedString::from(format!("Failed saving preset: {err}"));
        } else {
            self.kobo
                .finish_preset_name_input
                .update(cx, |i, cx| i.set_value("", window, cx));
            self.status_text = SharedString::from(format!("Saved Look Preset: {name}"));
        }
        cx.notify();
    }

    pub(crate) fn kobo_pick_cube_lut_file(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(gpui_kit::gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Select a 3D .cube LUT file".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(p) = paths.into_iter().next()
            {
                let parsed = CubeLut::from_file(&p);
                let _ = cx.update(|cx| {
                    if let Some(app) = this.upgrade() {
                        app.update(cx, |app, cx| match parsed {
                            Ok(lut) => {
                                let p_str = p.to_string_lossy().to_string();
                                let label = if lut.title.is_empty() {
                                    p.file_stem()
                                        .and_then(|s| s.to_str())
                                        .unwrap_or("LUT")
                                        .to_string()
                                } else {
                                    lut.title.clone()
                                };
                                app.kobo.finish_lut_cache = Some((p_str.clone(), Arc::new(lut)));
                                app.kobo.finish_recipe.lut_path = Some(p_str);
                                if app.kobo.finish_recipe.lut_strength < 0.05 {
                                    app.kobo.finish_recipe.lut_strength = 0.85;
                                }
                                app.kobo_recompute_finish_preview(cx);
                                app.status_text =
                                    SharedString::from(format!("Loaded 3D LUT: {label}"));
                            }
                            Err(err) => {
                                app.status_text =
                                    SharedString::from(format!("Invalid .cube LUT: {err}"));
                                cx.notify();
                            }
                        });
                    }
                });
            }
        })
        .detach();
    }

    pub(crate) fn kobo_set_color_match_reference(
        &mut self,
        ref_path: PathBuf,
        cx: &mut Context<Self>,
    ) {
        let ref_clone = ref_path.clone();
        self.status_text = SharedString::from("Sampling reference color grade…");
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { compute_image_oklab_stats(&ref_clone) })
                .await;
            let _ = cx.update(|cx| {
                if let Some(app) = this.upgrade() {
                    app.update(cx, |app, cx| match res {
                        Ok(stats) => {
                            let fname = ref_path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("reference")
                                .to_string();
                            app.kobo.finish_recipe.color_match_path =
                                Some(ref_path.to_string_lossy().to_string());
                            app.kobo.finish_recipe.color_match_stats = Some(stats);
                            if app.kobo.finish_recipe.color_match_strength < 0.05 {
                                app.kobo.finish_recipe.color_match_strength = 0.70;
                            }
                            app.kobo_recompute_finish_preview(cx);
                            app.status_text =
                                SharedString::from(format!("Color-matched look from {fname}"));
                        }
                        Err(err) => {
                            app.status_text =
                                SharedString::from(format!("Color match failed: {err}"));
                            cx.notify();
                        }
                    });
                }
            });
        })
        .detach();
    }

    // -------------------------------------------------------------------------
    // Vision-LLM Auto-Grade (Natural Language -> Live Local Sliders in ~1-2s!)
    // -------------------------------------------------------------------------

    pub(crate) fn kobo_run_vision_auto_grade(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.kobo.finish_auto_grading {
            return;
        }
        let Some(img_path) = self.kobo.path.clone() else {
            return;
        };
        let req_text = self
            .kobo
            .finish_auto_grade_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        let prompt_body = if req_text.is_empty() {
            "Analyze this image and craft a balanced, natural professional color grade and exposure correction.".to_string()
        } else {
            req_text.clone()
        };
        let provider = self.active_llm_provider();
        let model = self.llm.selected_model.trim().to_string();
        if model.is_empty() {
            self.status_text = SharedString::from("Select a Vision model for Auto-Grade");
            cx.notify();
            return;
        }
        if let Err(msg) = jinrai_core::enforce_model_online_gate(
            &provider,
            &model,
            self.config.providers.global_online,
        ) {
            self.status_text = SharedString::from(msg.to_string());
            cx.notify();
            return;
        }
        // Flush warm ComfyUI VRAM before hitting local Ollama!
        if is_local_or_lan_url(&provider.base_url) {
            self.kobo_flush_warm_vram_if_needed("Vision Auto-Grade", cx);
        }
        let secrets_snap = self.llm.secrets.clone();
        let secrets_path = self.llm.secrets_path.clone();
        let global_online = self.config.providers.global_online;
        let rt = self.rt.clone();
        self.kobo.finish_auto_grading = true;
        self.kobo.finish_auto_grade_rationale = None;
        self.status_text = SharedString::from("Auto-Grade: analyzing image for local sliders…");
        cx.notify();
        let _ = window;

        cx.spawn(async move |this, cx| {
            let res: anyhow::Result<VisionAutoGradePatch> = rt
                .spawn(async move {
                    let api_key = ensure_fresh_oauth_credential(
                        &provider,
                        secrets_path.as_deref(),
                        &secrets_snap,
                        global_online,
                    )
                    .await;
                    let messages = vec![
                        ChatMessage {
                            role: "system".to_string(),
                            content: vision_auto_grade_system_prompt().to_string(),
                            images: Vec::new(),
                        },
                        ChatMessage {
                            role: "user".to_string(),
                            content: format!("Desired look / correction: {prompt_body}"),
                            images: vec![img_path.to_string_lossy().to_string()],
                        },
                    ];
                    let mut opts = ChatOptions::default();
                    opts.num_ctx = Some(8192);
                    opts.temperature = Some(0.2);
                    opts.reasoning_effort = Some(ReasoningEffort::Low);
                    opts.structured_schema = Some(vision_auto_grade_json_schema());
                    opts.structured_schema_name = Some("jinrai_kobo_auto_grade".to_string());
                    let reply = chat_once_provider(
                        &provider,
                        api_key.as_deref(),
                        global_online,
                        model,
                        messages,
                        Some(false),
                        opts,
                    )
                    .await?;
                    parse_vision_auto_grade_response(&reply)
                })
                .await
                .unwrap_or_else(|e| Err(anyhow::anyhow!("Auto-Grade task error: {e}")));

            let _ = cx.update(|cx| {
                if let Some(app) = this.upgrade() {
                    app.update(cx, |app, cx| {
                        app.kobo.finish_auto_grading = false;
                        match res {
                            Ok(patch) => {
                                let note = patch
                                    .rationale
                                    .clone()
                                    .filter(|s| !s.trim().is_empty())
                                    .unwrap_or_else(|| "Applied Auto-Grade sliders".to_string());
                                patch.apply_to(&mut app.kobo.finish_recipe);
                                app.kobo.finish_recipe.note = Some(if req_text.is_empty() {
                                    "Auto-Grade".to_string()
                                } else {
                                    format!("Auto-Grade: {req_text}")
                                });
                                app.kobo.finish_auto_grade_rationale = Some(note.clone());
                                app.kobo_recompute_finish_preview(cx);
                                app.status_text = SharedString::from(format!("Auto-Grade: {note}"));
                            }
                            Err(err) => {
                                app.status_text =
                                    SharedString::from(format!("Auto-Grade failed: {err}"));
                                cx.notify();
                            }
                        }
                    });
                }
            });
        })
        .detach();
    }

    // -------------------------------------------------------------------------
    // Kōbō Vision Edit Advisor (Fast Cancellable Critique + Reverse Prompt +
    // 1-Click Tool Jumps + Pop-out Markdown Reader + Continue in Chat)
    // -------------------------------------------------------------------------

    pub(crate) fn kobo_stop_vision(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.kobo.vision_busy {
            return false;
        }
        self.kobo.vision_cancel.store(true, Ordering::Relaxed);
        self.kobo.vision_busy = false;
        self.kobo.vision_action = None;
        self.kobo.vision_status = None;
        self.status_text = SharedString::from("Stopped Vision analysis");
        cx.notify();
        true
    }

    pub(crate) fn kobo_run_vision_action(
        &mut self,
        action: KoboVisionAction,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.kobo.vision_busy {
            return;
        }
        let Some(img_path) = self.kobo.path.clone() else {
            return;
        };
        let provider = self.active_llm_provider();
        let model = self.llm.selected_model.trim().to_string();
        if model.is_empty() {
            let msg = "Select a Vision model in the top bar first.".to_string();
            self.kobo.vision_error = Some(msg.clone());
            self.status_text = SharedString::from(msg);
            cx.notify();
            return;
        }
        if let Err(msg) = jinrai_core::enforce_model_online_gate(
            &provider,
            &model,
            self.config.providers.global_online,
        ) {
            let s = msg.to_string();
            self.kobo.vision_error = Some(s.clone());
            self.status_text = SharedString::from(s);
            cx.notify();
            return;
        }
        // Unload warm ComfyUI workflow before hitting a local/LAN Vision LLM.
        if is_local_or_lan_url(&provider.base_url) {
            self.kobo_flush_warm_vram_if_needed("Vision", cx);
        }

        let cancel = Arc::new(AtomicBool::new(false));
        self.kobo.vision_cancel = cancel.clone();
        self.kobo.vision_busy = true;
        self.kobo.vision_action = Some(action);
        self.kobo.vision_error = None;
        let run_label = match action {
            KoboVisionAction::Critique => "Critiquing image…",
            KoboVisionAction::ReversePrompt => "Extracting prompt…",
        };
        self.kobo.vision_status = Some(format!("{run_label} ({model})"));
        self.status_text = SharedString::from(format!("Vision: {run_label}"));
        cx.notify();

        let secrets_snap = self.llm.secrets.clone();
        let secrets_path = self.llm.secrets_path.clone();
        let global_online = self.config.providers.global_online;
        let rt = self.rt.clone();
        let img_path_bg = img_path.clone();

        enum VisionRunOutcome {
            Critique(KoboVisionCritiqueResult),
            Reverse(KoboVisionReverseResult),
            Cancelled,
        }

        cx.spawn(async move |this, cx| {
            let cancel_bg = cancel.clone();
            let res: anyhow::Result<VisionRunOutcome> = rt
                .spawn(async move {
                    let api_key = ensure_fresh_oauth_credential(
                        &provider,
                        secrets_path.as_deref(),
                        &secrets_snap,
                        global_online,
                    )
                    .await;
                    let (sys_prompt, user_prompt, schema, schema_name) = match action {
                        KoboVisionAction::Critique => (
                            kobo_vision_critique_system_prompt(),
                            "Review this image and return 3 to 5 concrete, high-impact fixes mapped to the right editing tools.",
                            kobo_vision_critique_json_schema(),
                            "jinrai_kobo_vision_critique",
                        ),
                        KoboVisionAction::ReversePrompt => (
                            kobo_vision_reverse_system_prompt(),
                            "Reverse-engineer this image into a concrete, render-ready prompt with brief lighting and framing notes.",
                            kobo_vision_reverse_json_schema(),
                            "jinrai_kobo_vision_reverse",
                        ),
                    };
                    let messages = vec![
                        ChatMessage {
                            role: "system".to_string(),
                            content: sys_prompt.to_string(),
                            images: Vec::new(),
                        },
                        ChatMessage {
                            role: "user".to_string(),
                            content: user_prompt.to_string(),
                            images: vec![img_path_bg.to_string_lossy().to_string()],
                        },
                    ];
                    let mut opts = ChatOptions::default();
                    opts.num_ctx = Some(8192);
                    opts.temperature = Some(0.2);
                    // Request minimum reasoning (`think: false` on standard models; automatically
                    // maps to `Reasoning strength: 8.` with omitted wire `think` on muse-glimmer)
                    // without modifying the user's session Thinking preference.
                    opts.reasoning_effort = Some(ReasoningEffort::Low);
                    opts.structured_schema = Some(schema);
                    opts.structured_schema_name = Some(schema_name.to_string());

                    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
                    let cancel_stream = cancel_bg.clone();
                    let stream_handle = tokio::spawn(async move {
                        jinrai_core::stream_provider_chat(
                            &provider,
                            api_key.as_deref(),
                            global_online,
                            model,
                            messages,
                            Some(false),
                            opts,
                            cancel_stream,
                            tx,
                        )
                        .await;
                    });
                    let mut content = String::new();
                    while let Some(ev) = rx.recv().await {
                        match ev {
                            StreamDelta::Content(chunk) => content.push_str(&chunk),
                            StreamDelta::Thinking(_) => {}
                            StreamDelta::Error(err) => {
                                let _ = stream_handle.await;
                                return Err(anyhow::anyhow!(err));
                            }
                            StreamDelta::Cancelled => {
                                let _ = stream_handle.await;
                                return Ok(VisionRunOutcome::Cancelled);
                            }
                            StreamDelta::Done { .. } => break,
                        }
                    }
                    let _ = stream_handle.await;
                    if cancel_bg.load(Ordering::Relaxed) {
                        return Ok(VisionRunOutcome::Cancelled);
                    }
                    match action {
                        KoboVisionAction::Critique => {
                            Ok(VisionRunOutcome::Critique(parse_kobo_vision_critique(&content)?))
                        }
                        KoboVisionAction::ReversePrompt => {
                            Ok(VisionRunOutcome::Reverse(parse_kobo_vision_reverse(&content)?))
                        }
                    }
                })
                .await
                .unwrap_or_else(|e| Err(anyhow::anyhow!("Vision task error: {e}")));

            let _ = cx.update(|cx| {
                if let Some(app) = this.upgrade() {
                    app.update(cx, |app, cx| {
                        // Only clear busy if this exact run is still the active cancel token.
                        if Arc::ptr_eq(&app.kobo.vision_cancel, &cancel) {
                            app.kobo.vision_busy = false;
                            app.kobo.vision_action = None;
                            app.kobo.vision_status = None;
                        }
                        match res {
                            Ok(VisionRunOutcome::Cancelled) => {
                                cx.notify();
                            }
                            Ok(VisionRunOutcome::Critique(critique)) => {
                                let fix_count = critique.fixes.len();
                                app.kobo
                                    .vision_cache
                                    .entry(img_path.clone())
                                    .or_default()
                                    .critique = Some(critique.clone());
                                if app.kobo.path.as_ref() == Some(&img_path) {
                                    app.kobo.vision_result_path = Some(img_path.clone());
                                    app.kobo.vision_critique = Some(critique);
                                    app.kobo.vision_error = None;
                                }
                                app.status_text = SharedString::from(if fix_count == 1 {
                                    "Critique ready — 1 actionable fix".to_string()
                                } else if fix_count > 1 {
                                    format!("Critique ready — {fix_count} actionable fixes")
                                } else {
                                    "Critique ready — open Reader for full notes".to_string()
                                });
                                cx.notify();
                            }
                            Ok(VisionRunOutcome::Reverse(rev)) => {
                                let extracted = rev.prompt.clone();
                                app.kobo
                                    .vision_cache
                                    .entry(img_path.clone())
                                    .or_default()
                                    .reverse = Some(rev.clone());
                                if app.kobo.path.as_ref() == Some(&img_path) {
                                    app.kobo.vision_result_path = Some(img_path.clone());
                                    app.kobo.vision_reverse = Some(rev);
                                    app.kobo.vision_error = None;
                                }
                                app.set_active_comfy_prompt(
                                    Some(extracted),
                                    ActivePromptSource::Llm,
                                    cx,
                                );
                                app.status_text = SharedString::from(
                                    "Reverse Prompt synced to Active Directive",
                                );
                                cx.notify();
                            }
                            Err(err) => {
                                if app.kobo.path.as_ref() == Some(&img_path) {
                                    app.kobo.vision_error = Some(err.to_string());
                                }
                                app.status_text =
                                    SharedString::from(format!("Vision failed: {err}"));
                                cx.notify();
                            }
                        }
                    });
                }
            });
        })
        .detach();
    }

    /// Jumps straight from a Vision Critique fix card into the target Kōbō tool, pre-filling its
    /// prompt or finishing input cleanly.
    pub(crate) fn kobo_apply_vision_fix(
        &mut self,
        fix: KoboVisionFixItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.kobo.vision_reader_open = false;
        let prompt_clean = fix.prompt.trim().to_string();
        match fix.target {
            KoboVisionFixTarget::Inpaint => {
                self.set_kobo_tool(KoboTool::Mask, window, cx);
                if !prompt_clean.is_empty() {
                    self.kobo_set_prompt_text(&prompt_clean, window, cx);
                }
                self.kobo.focus_handle.focus(window, cx);
                self.status_text = SharedString::from(format!(
                    "Inpaint ready — paint mask for: {}",
                    fix.title
                ));
            }
            KoboVisionFixTarget::Edit => {
                self.set_kobo_tool(KoboTool::Edit, window, cx);
                if !prompt_clean.is_empty() {
                    self.kobo_set_prompt_text(&prompt_clean, window, cx);
                }
                self.kobo
                    .prompt_input
                    .update(cx, |ed, cx| ed.focus(window, cx));
                self.status_text =
                    SharedString::from(format!("Image Edit loaded: {}", fix.title));
            }
            KoboVisionFixTarget::Erase => {
                self.set_kobo_tool(KoboTool::Erase, window, cx);
                self.kobo.focus_handle.focus(window, cx);
                self.status_text = SharedString::from(format!(
                    "Erase ready — paint mask over target: {}",
                    fix.title
                ));
            }
            KoboVisionFixTarget::ToneColor => {
                self.set_kobo_tool(KoboTool::ToneColor, window, cx);
                self.kobo.finish_open_basic = true;
                if !prompt_clean.is_empty() {
                    let val = prompt_clean.clone();
                    self.kobo.finish_auto_grade_input.update(cx, |inp, cx| {
                        inp.set_value(val, window, cx);
                    });
                }
                self.status_text = SharedString::from(format!(
                    "Tone & Color loaded — click Auto-Grade or tune sliders ({})",
                    fix.title
                ));
            }
            KoboVisionFixTarget::DetailOptics => {
                self.set_kobo_tool(KoboTool::DetailOptics, window, cx);
                self.kobo.focus_handle.focus(window, cx);
                self.status_text =
                    SharedString::from(format!("Detail & Optics ready: {}", fix.title));
            }
            KoboVisionFixTarget::Crop => {
                self.set_kobo_tool(KoboTool::Crop, window, cx);
                self.kobo.focus_handle.focus(window, cx);
                self.status_text = SharedString::from(format!("Crop ready: {}", fix.title));
            }
            KoboVisionFixTarget::Outpaint => {
                self.set_kobo_tool(KoboTool::Outpaint, window, cx);
                if !prompt_clean.is_empty() {
                    self.kobo_set_prompt_text(&prompt_clean, window, cx);
                }
                self.kobo.focus_handle.focus(window, cx);
                self.status_text = SharedString::from(format!(
                    "Outpaint loaded — drag edge to extend ({})",
                    fix.title
                ));
            }
        }
        cx.notify();
    }

    /// Sends the extracted Reverse Prompt into Image Edit or Inpaint (and syncs Active Directive).
    pub(crate) fn kobo_send_reverse_prompt_to_tool(
        &mut self,
        target_tool: KoboTool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(prompt) = self
            .kobo
            .vision_reverse
            .as_ref()
            .map(|r| r.prompt.trim().to_string())
            .filter(|s| !s.is_empty())
        else {
            return;
        };
        self.kobo.vision_reader_open = false;
        self.set_active_comfy_prompt(Some(prompt.clone()), ActivePromptSource::Llm, cx);
        self.set_kobo_tool(target_tool, window, cx);
        self.kobo_set_prompt_text(&prompt, window, cx);
        let label = match target_tool {
            KoboTool::Mask => "Inpaint",
            KoboTool::Outpaint => "Outpaint",
            KoboTool::Pose => "Subject Pose",
            _ => "Image Edit",
        };
        self.status_text = SharedString::from(format!("Loaded Reverse Prompt into {label}"));
        cx.notify();
    }

    /// Opens the centered, formatted Markdown pop-out reader for full Vision output.
    pub(crate) fn kobo_open_vision_reader(
        &mut self,
        title: impl Into<SharedString>,
        markdown: String,
        cx: &mut Context<Self>,
    ) {
        self.kobo.sliders_popover_open = false;
        self.kobo.export_popover_open = false;
        self.overlays.active_picker = None;
        self.kobo.vision_reader_title = title.into();
        self.kobo.vision_reader_raw = markdown.clone();
        self.kobo.vision_reader_md.update(cx, |st, cx| {
            st.set_text(&markdown, cx);
        });
        self.kobo.vision_reader_open = true;
        cx.notify();
    }

    /// Hands the active Kōbō image cleanly into Chat Mode for deep conversational Q&A without
    /// dumping raw JSON or cluttering the thread.
    pub(crate) fn kobo_vision_continue_in_chat(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let img_path = self.kobo.path.clone();
        self.kobo.vision_reader_open = false;
        self.switch_workspace_mode(WorkspaceLayoutMode::Chat, window, cx);
        if let Some(p) = img_path.filter(|p| p.is_file()) {
            let fname = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("image")
                .to_string();
            self.comfy.active_image = Some(p.clone());
            if !self.prompt.vision_images.iter().any(|existing| existing == &p) {
                self.prompt.vision_images.push(p);
            }
            self.status_text = SharedString::from(format!(
                "Attached {fname} in Chat — ask anything about this image"
            ));
            cx.notify();
        }
    }

    // -------------------------------------------------------------------------
    // 0-VRAM Local Retouch Brushes (O(dab) Incremental Live Session + 60 Hz Upload Pacing)
    // -------------------------------------------------------------------------

    fn kobo_cached_lut_arc(&self) -> Option<Arc<CubeLut>> {
        self.kobo.finish_recipe.lut_path.as_ref().and_then(|lp| {
            self.kobo
                .finish_lut_cache
                .as_ref()
                .filter(|(p, _)| p == lp)
                .map(|(_, l)| l.clone())
        })
    }

    fn kobo_cached_seam_arc(&self, pw: u32, ph: u32) -> Option<Arc<Vec<f32>>> {
        let sb = self.kobo.finish_recipe.seam_blend.as_ref()?;
        if sb.mask_path.is_empty() || (sb.color_strength <= 1e-3 && sb.grain_match <= 1e-3) {
            return None;
        }
        let key = format!("{}@{}x{}", sb.mask_path, pw, ph);
        self.kobo
            .finish_seam_mask_cache
            .as_ref()
            .filter(|(k, _)| k == &key)
            .map(|(_, m)| m.clone())
    }

    pub(crate) fn kobo_retouch_pointer_down(
        &mut self,
        pos: Point<Pixels>,
        alt_sample: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(pt) = Self::kobo_screen_to_image_px(&self.kobo, pos) else {
            return;
        };
        let eff_kind = match self.kobo.tool {
            KoboTool::CloneStamp => RetouchBrushKind::CloneStamp,
            KoboTool::DodgeBurn => {
                if alt_sample {
                    RetouchBrushKind::Burn
                } else {
                    RetouchBrushKind::Dodge
                }
            }
            KoboTool::SoftenSharpen => {
                if alt_sample {
                    RetouchBrushKind::Soften
                } else {
                    RetouchBrushKind::Sharpen
                }
            }
            _ => self.kobo.retouch_kind,
        };
        self.kobo.retouch_kind = eff_kind;
        if eff_kind == RetouchBrushKind::CloneStamp && alt_sample {
            self.kobo.retouch_clone_source = Some(pt);
            self.status_text = SharedString::from(format!(
                "Clone Stamp source set at ({:.0}, {:.0}) — paint to clone",
                pt.0, pt.1
            ));
            cx.notify();
            return;
        }
        let clone_offset = if eff_kind == RetouchBrushKind::CloneStamp {
            let Some((sx, sy)) = self.kobo.retouch_clone_source else {
                self.status_text =
                    SharedString::from("Alt+Click on the canvas first to pick Clone Stamp source");
                cx.notify();
                return;
            };
            Some((sx - pt.0, sy - pt.1))
        } else {
            None
        };
        self.kobo.retouch_redo.clear();
        let prior_count = self.kobo.finish_recipe.retouch_strokes.len();
        self.kobo.finish_recipe.retouch_strokes.push(RetouchStroke {
            kind: eff_kind,
            radius_px: self.kobo.retouch_radius_px,
            strength: self.kobo.retouch_strength,
            hardness: self.kobo.retouch_hardness,
            points: vec![pt],
            clone_offset,
        });
        self.kobo.retouch_painting = true;
        self.kobo.retouch_cursor_img_pos = Some(pt);

        let lut_arc = self.kobo_cached_lut_arc();
        if let Some(ref mut sess) = self.kobo.retouch_live_session {
            sess.prepare_next_stroke();
        } else if let Some(proxy) = self.kobo.finish_proxy.clone() {
            let seam_arc = self.kobo_cached_seam_arc(proxy.width, proxy.height);
            let sess = FinishLiveRetouchSession::from_proxy(
                &proxy,
                &self.kobo.finish_recipe,
                prior_count,
                lut_arc.as_deref(),
                seam_arc.as_deref().map(|v| v.as_slice()),
            );
            self.kobo.retouch_live_session = Some(sess);
        } else {
            self.kobo_recompute_finish_preview(cx);
            return;
        }

        let uploaded = if let (Some(sess), Some(stroke)) = (
            self.kobo.retouch_live_session.as_mut(),
            self.kobo.finish_recipe.retouch_strokes.last(),
        ) {
            sess.stamp_segment(stroke, pt, pt, &self.kobo.finish_recipe, lut_arc.as_deref());
            Some((
                sess.width,
                sess.height,
                bgra_to_render_image(sess.width, sess.height, sess.live_bgra.clone()),
            ))
        } else {
            None
        };
        if let Some((w, h, img)) = uploaded {
            self.set_kobo_finish_preview_image(img, cx);
            self.kobo.finish_preview_dims = Some((w, h));
            self.kobo.retouch_last_upload = Some(Instant::now());
        }
        cx.notify();
    }

    pub(crate) fn kobo_retouch_pointer_move(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        if self.kobo.retouch_painting {
            if let Some(pt) = Self::kobo_screen_to_image_px(&self.kobo, pos) {
                self.kobo.retouch_cursor_img_pos = Some(pt);
                let mut prev_pt = None;
                if let Some(last) = self.kobo.finish_recipe.retouch_strokes.last_mut() {
                    let last_p = last.points.last().copied();
                    let should_push = last_p.is_none_or(|(lx, ly)| {
                        let dx = pt.0 - lx;
                        let dy = pt.1 - ly;
                        dx * dx + dy * dy >= 9.0
                    });
                    if should_push {
                        prev_pt = last_p.or(Some(pt));
                        last.points.push(pt);
                    }
                }
                if let Some(p0) = prev_pt {
                    let lut_arc = self.kobo_cached_lut_arc();
                    let mut should_upload = self
                        .kobo
                        .retouch_last_upload
                        .is_none_or(|t| t.elapsed() >= std::time::Duration::from_millis(16));
                    let mut upload_data = None;
                    if let (Some(sess), Some(stroke)) = (
                        self.kobo.retouch_live_session.as_mut(),
                        self.kobo.finish_recipe.retouch_strokes.last(),
                    ) {
                        let changed = sess.stamp_segment(
                            stroke,
                            p0,
                            pt,
                            &self.kobo.finish_recipe,
                            lut_arc.as_deref(),
                        );
                        if changed && should_upload {
                            upload_data = Some((
                                sess.width,
                                sess.height,
                                bgra_to_render_image(sess.width, sess.height, sess.live_bgra.clone()),
                            ));
                        } else {
                            should_upload = false;
                        }
                    } else {
                        self.kobo_recompute_finish_preview(cx);
                        return;
                    }
                    if should_upload && let Some((w, h, img)) = upload_data {
                        self.set_kobo_finish_preview_image(img, cx);
                        self.kobo.finish_preview_dims = Some((w, h));
                        self.kobo.retouch_last_upload = Some(Instant::now());
                    }
                }
                cx.notify();
            }
            return;
        }
        let next = Self::kobo_screen_to_image_px_if_inside(&self.kobo, pos);
        if self.kobo.retouch_cursor_img_pos != next {
            self.kobo.retouch_cursor_img_pos = next;
            cx.notify();
        }
    }

    pub(crate) fn kobo_retouch_pointer_up(&mut self, cx: &mut Context<Self>) {
        if self.kobo.retouch_painting {
            self.kobo.retouch_painting = false;
            let mut spatial_sync = false;
            let final_upload = if let Some(ref sess) = self.kobo.retouch_live_session {
                spatial_sync = sess.has_spatial_ops;
                sess.compute_histogram_into(&mut self.kobo.finish_histogram);
                Some((
                    sess.width,
                    sess.height,
                    bgra_to_render_image(sess.width, sess.height, sess.live_bgra.clone()),
                ))
            } else {
                None
            };
            if let Some((w, h, img)) = final_upload {
                self.set_kobo_finish_preview_image(img, cx);
                self.kobo.finish_preview_dims = Some((w, h));
                self.kobo.retouch_last_upload = Some(Instant::now());
            }
            if spatial_sync {
                // Re-apply global spatial filters (Clarity/Sharpen/Denoise/Dehaze) cleanly off-thread.
                self.kobo_recompute_finish_preview(cx);
            } else {
                cx.notify();
            }
        }
    }

    pub(crate) fn kobo_retouch_undo(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.kobo.finish_recipe.retouch_strokes.pop() {
            self.kobo.retouch_redo.push(s);
            self.kobo_recompute_finish_preview(cx);
        }
    }

    pub(crate) fn kobo_retouch_redo(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.kobo.retouch_redo.pop() {
            self.kobo.finish_recipe.retouch_strokes.push(s);
            self.kobo_recompute_finish_preview(cx);
        }
    }

    // -------------------------------------------------------------------------
    // Split-Wipe Before/After, 100% Pixel Loupe & Image Export
    // -------------------------------------------------------------------------

    pub(crate) fn kobo_toggle_split_wipe(&mut self, cx: &mut Context<Self>) {
        self.kobo.split_wipe_enabled = !self.kobo.split_wipe_enabled;
        if self.kobo.split_wipe_enabled {
            self.kobo.showing_before = false;
        }
        cx.notify();
    }

    pub(crate) fn kobo_split_wipe_update_from_pos(
        &mut self,
        pos: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let bounds = self.kobo.stage_bounds.get();
        let (img_left, _img_top, disp_w, _disp_h) = Self::kobo_image_disp_rect(&self.kobo);
        if disp_w <= 10.0 {
            return;
        }
        let lx: f32 = (pos.x - bounds.origin.x).into();
        let ratio = ((lx - img_left) / disp_w).clamp(0.04, 0.96);
        if (self.kobo.split_wipe_ratio - ratio).abs() > 0.002 {
            self.kobo.split_wipe_ratio = ratio;
            cx.notify();
        }
    }

    pub(crate) fn kobo_toggle_loupe(&mut self, cx: &mut Context<Self>) {
        self.kobo.loupe_enabled = !self.kobo.loupe_enabled;
        if !self.kobo.loupe_enabled {
            self.kobo.loupe_cursor_img_pos = None;
        }
        cx.notify();
    }

    pub(crate) fn kobo_run_smart_export(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.kobo.export_busy {
            return;
        }
        let Some(src_path) = self.kobo.path.clone() else {
            return;
        };
        let opts = self.kobo.export_opts.clone();
        let recipe = if self.kobo.finish_recipe.is_identity() {
            None
        } else {
            Some(self.kobo.finish_recipe.clone())
        };
        let stem = src_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("export");
        let ext = opts.format.ext();
        let parent = src_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| expand_tilde_path(&self.config.comfyui.output_dir));
        let mut dst = parent.join(format!("{stem}-export.{ext}"));
        let mut idx = 2u32;
        while dst.exists() {
            dst = parent.join(format!("{stem}-export-{idx}.{ext}"));
            idx += 1;
        }
        self.kobo.export_busy = true;
        self.kobo.export_popover_open = false;
        self.status_text = SharedString::from(format!("Exporting {}…", opts.format.label()));
        cx.notify();
        let _ = window;

        let dst_clone = dst.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    smart_export_image(&src_path, &dst_clone, recipe.as_ref(), &opts)
                })
                .await;
            let _ = cx.update(|cx| {
                if let Some(app) = this.upgrade() {
                    app.update(cx, |app, cx| {
                        app.kobo.export_busy = false;
                        match res {
                            Ok((ow, oh, bytes)) => {
                                let kb = bytes as f64 / 1024.0;
                                let size_str = if kb >= 1024.0 {
                                    format!("{:.2} MB", kb / 1024.0)
                                } else {
                                    format!("{kb:.0} KB")
                                };
                                let fname = dst
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or("export");
                                app.status_text = SharedString::from(format!(
                                    "Exported {fname} ({ow}×{oh}, {size_str})"
                                ));
                                app.refresh_deck_items();
                            }
                            Err(err) => {
                                app.status_text =
                                    SharedString::from(format!("Export failed: {err}"));
                            }
                        }
                        cx.notify();
                    });
                }
            });
        })
        .detach();
    }

    // -------------------------------------------------------------------------
    // Unified 2D/3D Plane Transform On-Canvas Gizmo (Quad + 3D Orbit Puck)
    // -------------------------------------------------------------------------

    /// Computes live stage-relative coordinates for the Transform wireframe gizmo:
    /// - `verts`: `[NW, NE, SE, SW]` transformed plane corners in stage-local pixels
    /// - `mids`: `[N, E, S, W]` edge midpoints
    /// - `center`: quad center (where the 3D Orbit Puck sits)
    /// - `roll_pt`: top Roll lollipop knob (`24px` outward from top edge `N`)
    /// - `(hx, hy)`: image half-width & half-height in stage pixels
    #[allow(clippy::type_complexity)]
    pub(crate) fn kobo_transform_stage_geometry(
        &self,
    ) -> Option<([(f32, f32); 4], [(f32, f32); 4], (f32, f32), (f32, f32), f32, f32)> {
        let (nw, nh) = self.kobo.natural_size.filter(|(w, h)| *w > 0 && *h > 0)?;
        let sb = self.kobo.stage_bounds.get();
        let sw: f32 = sb.size.width.into();
        let sh: f32 = sb.size.height.into();
        if sw <= 20.0 || sh <= 20.0 {
            return None;
        }
        let (ix, iy, dw, dh) = Self::kobo_image_disp_rect(&self.kobo);
        if dw <= 8.0 || dh <= 8.0 {
            return None;
        }
        let hx = dw * 0.5;
        let hy = dh * 0.5;
        let icx = ix + hx;
        let icy = iy + hy;

        let quad = compute_transform_quad(nw, nh, &self.kobo.finish_recipe);
        let mut verts = [(0.0f32, 0.0f32); 4];
        for i in 0..4 {
            verts[i] = (icx + quad[i].0 * hx, icy + quad[i].1 * hy);
        }
        let mids = [
            ((verts[0].0 + verts[1].0) * 0.5, (verts[0].1 + verts[1].1) * 0.5), // N
            ((verts[1].0 + verts[2].0) * 0.5, (verts[1].1 + verts[2].1) * 0.5), // E
            ((verts[2].0 + verts[3].0) * 0.5, (verts[2].1 + verts[3].1) * 0.5), // S
            ((verts[3].0 + verts[0].0) * 0.5, (verts[3].1 + verts[0].1) * 0.5), // W
        ];
        let center = (
            (verts[0].0 + verts[1].0 + verts[2].0 + verts[3].0) * 0.25,
            (verts[0].1 + verts[1].1 + verts[2].1 + verts[3].1) * 0.25,
        );
        // Outward normal of top edge NW -> NE pointing away from quad center
        let mut nx = mids[0].0 - center.0;
        let mut ny = mids[0].1 - center.1;
        let nlen = (nx * nx + ny * ny).sqrt();
        if nlen > 1e-3 {
            nx /= nlen;
            ny /= nlen;
        } else {
            nx = 0.0;
            ny = -1.0;
        }
        let roll_pt = (mids[0].0 + nx * 24.0, mids[0].1 + ny * 24.0);
        Some((verts, mids, center, roll_pt, hx, hy))
    }

    pub(crate) fn kobo_transform_hit_test(
        &self,
        pos: Point<Pixels>,
    ) -> Option<TransformDragHandle> {
        let (verts, mids, center, roll_pt, _, _) = self.kobo_transform_stage_geometry()?;
        let sb = self.kobo.stage_bounds.get();
        let lx: f32 = (pos.x - sb.origin.x).into();
        let ly: f32 = (pos.y - sb.origin.y).into();

        let dist = |a: (f32, f32)| -> f32 { ((lx - a.0).powi(2) + (ly - a.1).powi(2)).sqrt() };

        // 1. Top Roll lollipop knob
        if dist(roll_pt) <= 13.0 {
            return Some(TransformDragHandle::Roll);
        }
        // 2. Center 3D Orbit Puck (simultaneous Yaw + Pitch)
        if dist(center) <= 18.0 {
            return Some(TransformDragHandle::Orbit3d);
        }
        // 3. 4 Quad Corners (Scale / Ctrl+Corner = Free 4-Corner Pin)
        let mut best_corner: Option<(usize, f32)> = None;
        for (i, &v) in verts.iter().enumerate() {
            let d = dist(v);
            if d <= 13.0 && best_corner.is_none_or(|(_, bd)| d < bd) {
                best_corner = Some((i, d));
            }
        }
        if let Some((i, _)) = best_corner {
            return Some(TransformDragHandle::Corner(i));
        }
        // 4. 4 Edge Midpoints & edge rails (Pitch/Yaw tilt, Shift = Skew)
        let dist_seg = |a: (f32, f32), b: (f32, f32)| -> f32 {
            let abx = b.0 - a.0;
            let aby = b.1 - a.1;
            let len2 = abx * abx + aby * aby;
            if len2 < 1e-4 {
                return dist(a);
            }
            let t = (((lx - a.0) * abx + (ly - a.1) * aby) / len2).clamp(0.0, 1.0);
            let px_c = a.0 + abx * t;
            let py_c = a.1 + aby * t;
            ((lx - px_c).powi(2) + (ly - py_c).powi(2)).sqrt()
        };
        let mut best_edge: Option<(usize, f32)> = None;
        for i in 0..4 {
            let dm = dist(mids[i]);
            let ds = dist_seg(verts[i], verts[(i + 1) % 4]);
            let d = dm.min(ds);
            let thresh = if dm <= 14.0 { 14.0 } else { 9.0 };
            if d <= thresh && best_edge.is_none_or(|(_, bd)| d < bd) {
                best_edge = Some((i, d));
            }
        }
        if let Some((i, _)) = best_edge {
            return Some(TransformDragHandle::Edge(i));
        }

        // Point-in-convex-quad test (screen coords +y down -> clockwise cross >= 0)
        let inside_quad = (0..4).all(|i| {
            let a = verts[i];
            let b = verts[(i + 1) % 4];
            let cross = (b.0 - a.0) * (ly - a.1) - (b.1 - a.1) * (lx - a.0);
            cross >= 0.0
        });

        // 5. Outer corner roll zone (13..34px outside any corner)
        if !inside_quad && verts.iter().any(|&v| dist(v) <= 34.0) {
            return Some(TransformDragHandle::Roll);
        }
        // 6. Inside quad -> Shift (pan plane)
        if inside_quad {
            return Some(TransformDragHandle::Shift);
        }
        None
    }

    pub(crate) fn kobo_transform_hover_move(
        &mut self,
        pos: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let hit = self.kobo_transform_hit_test(pos);
        if self.kobo.transform_hover_handle != hit {
            self.kobo.transform_hover_handle = hit;
            cx.notify();
        }
    }

    pub(crate) fn kobo_transform_pointer_down(
        &mut self,
        pos: Point<Pixels>,
        modifiers: gpui_kit::Modifiers,
        click_count: usize,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(handle) = self.kobo_transform_hit_test(pos) else {
            return false;
        };
        let Some((_, _, center, _, _, _)) = self.kobo_transform_stage_geometry() else {
            return false;
        };
        // Ergonomic double-click quick resets on canvas handles!
        if click_count >= 2 {
            match handle {
                TransformDragHandle::Orbit3d => {
                    self.kobo.finish_recipe.keystone_v = 0.0;
                    self.kobo.finish_recipe.keystone_h = 0.0;
                }
                TransformDragHandle::Roll => {
                    self.kobo.finish_recipe.straighten_deg = 0.0;
                }
                TransformDragHandle::Corner(i) => {
                    if modifiers.control {
                        self.kobo.finish_recipe.corner_offsets[i] = (0.0, 0.0);
                    } else {
                        self.kobo.finish_recipe.scale_x = 1.0;
                        self.kobo.finish_recipe.scale_y = 1.0;
                    }
                }
                TransformDragHandle::Edge(0 | 2) => {
                    if modifiers.shift {
                        self.kobo.finish_recipe.skew_x = 0.0;
                    } else {
                        self.kobo.finish_recipe.keystone_v = 0.0;
                    }
                }
                TransformDragHandle::Edge(_) => {
                    if modifiers.shift {
                        self.kobo.finish_recipe.skew_y = 0.0;
                    } else {
                        self.kobo.finish_recipe.keystone_h = 0.0;
                    }
                }
                TransformDragHandle::Shift => {
                    self.kobo.finish_recipe.shift_x = 0.0;
                    self.kobo.finish_recipe.shift_y = 0.0;
                }
            }
            self.kobo_recompute_finish_preview(cx);
            return true;
        }

        let sb = self.kobo.stage_bounds.get();
        let lx: f32 = (pos.x - sb.origin.x).into();
        let ly: f32 = (pos.y - sb.origin.y).into();
        let dcx = lx - center.0;
        let dcy = ly - center.1;
        let start_angle_rad = dcy.atan2(dcx);
        let start_dist = (dcx * dcx + dcy * dcy).sqrt().max(12.0);

        self.kobo.transform_hover_handle = Some(handle);
        self.kobo.transform_drag = Some(TransformDragState {
            handle,
            start_pos: pos,
            start_recipe: self.kobo.finish_recipe.clone(),
            start_angle_rad,
            start_dist,
            start_delta_center: (dcx, dcy),
            start_ctrl: modifiers.control,
            start_shift: modifiers.shift,
            hud_label: String::new(),
        });
        cx.notify();
        true
    }

    pub(crate) fn kobo_transform_pointer_move(
        &mut self,
        pos: Point<Pixels>,
        modifiers: gpui_kit::Modifiers,
        cx: &mut Context<Self>,
    ) {
        let Some(drag) = self.kobo.transform_drag.clone() else {
            return;
        };
        let Some((_, _, center, _, hx, hy)) = self.kobo_transform_stage_geometry() else {
            return;
        };
        let sb = self.kobo.stage_bounds.get();
        let dx: f32 = (pos.x - drag.start_pos.x).into();
        let dy: f32 = (pos.y - drag.start_pos.y).into();
        let lx: f32 = (pos.x - sb.origin.x).into();
        let ly: f32 = (pos.y - sb.origin.y).into();
        let snap5 = |deg: f32, snap: bool| -> f32 {
            if snap {
                (deg / 5.0).round() * 5.0
            } else {
                (deg * 2.0).round() * 0.5
            }
        };

        let mut next = drag.start_recipe.clone();
        let hud = match drag.handle {
            TransformDragHandle::Orbit3d => {
                // Drag UP tilts top away (+Pitch); drag RIGHT turns right away (+Yaw)
                let pitch = snap5(next.keystone_v - dy * 0.25, modifiers.shift).clamp(-45.0, 45.0);
                let yaw = snap5(next.keystone_h + dx * 0.25, modifiers.shift).clamp(-45.0, 45.0);
                next.keystone_v = pitch;
                next.keystone_h = yaw;
                format!("Pitch {pitch:+.1}° · Yaw {yaw:+.1}°")
            }
            TransformDragHandle::Roll => {
                let cur_angle = (ly - center.1).atan2(lx - center.0);
                let mut delta = cur_angle - drag.start_angle_rad;
                while delta > std::f32::consts::PI {
                    delta -= std::f32::consts::TAU;
                }
                while delta < -std::f32::consts::PI {
                    delta += std::f32::consts::TAU;
                }
                let roll = snap5(next.straighten_deg + delta.to_degrees(), modifiers.shift)
                    .clamp(-45.0, 45.0);
                next.straighten_deg = roll;
                format!("Roll {roll:+.1}°")
            }
            TransformDragHandle::Corner(idx) => {
                let pin_mode = modifiers.control || drag.start_ctrl;
                if pin_mode {
                    let nx_d = dx / hx.max(12.0);
                    let ny_d = dy / hy.max(12.0);
                    next.corner_offsets[idx].0 = (next.corner_offsets[idx].0 + nx_d).clamp(-1.2, 1.2);
                    next.corner_offsets[idx].1 = (next.corner_offsets[idx].1 + ny_d).clamp(-1.2, 1.2);
                    // Free 4-corner pin switches to Keep Transparent so corners track cursor 1:1
                    next.auto_crop_straighten = false;
                    let corner_name = ["NW", "NE", "SE", "SW"][idx.min(3)];
                    format!(
                        "Pin {corner_name} ({:+.0}%, {:+.0}%)",
                        next.corner_offsets[idx].0 * 100.0,
                        next.corner_offsets[idx].1 * 100.0
                    )
                } else {
                    let dcx = lx - center.0;
                    let dcy = ly - center.1;
                    let non_uniform = modifiers.shift || drag.start_shift || !next.scale_locked;
                    if non_uniform {
                        let rx = (dcx.abs() / drag.start_delta_center.0.abs().max(12.0))
                            .clamp(0.15, 4.0);
                        let ry = (dcy.abs() / drag.start_delta_center.1.abs().max(12.0))
                            .clamp(0.15, 4.0);
                        next.scale_x = ((drag.start_recipe.scale_x * rx) * 100.0).round() / 100.0;
                        next.scale_y = ((drag.start_recipe.scale_y * ry) * 100.0).round() / 100.0;
                        next.scale_x = next.scale_x.clamp(0.25, 3.0);
                        next.scale_y = next.scale_y.clamp(0.25, 3.0);
                        next.scale_locked = false;
                    } else {
                        let cur_dist = (dcx * dcx + dcy * dcy).sqrt().max(6.0);
                        let ratio = (cur_dist / drag.start_dist).clamp(0.15, 4.0);
                        let sx = ((drag.start_recipe.scale_x * ratio) * 100.0).round() / 100.0;
                        let sy = ((drag.start_recipe.scale_y * ratio) * 100.0).round() / 100.0;
                        next.scale_x = sx.clamp(0.25, 3.0);
                        next.scale_y = sy.clamp(0.25, 3.0);
                    }
                    if next.scale_x < 0.995 || next.scale_y < 0.995 {
                        next.auto_crop_straighten = false;
                    }
                    if (next.scale_x - next.scale_y).abs() < 0.01 {
                        format!("Scale {:.0}%", next.scale_x * 100.0)
                    } else {
                        format!(
                            "Scale {:.0}% × {:.0}%",
                            next.scale_x * 100.0,
                            next.scale_y * 100.0
                        )
                    }
                }
            }
            TransformDragHandle::Edge(idx) => {
                let skew_mode = modifiers.shift || drag.start_shift;
                if skew_mode {
                    match idx {
                        0 => {
                            let sk = ((next.skew_x - dx * 0.25) * 2.0).round() * 0.5;
                            next.skew_x = sk.clamp(-45.0, 45.0);
                            format!("Skew X {:+.1}°", next.skew_x)
                        }
                        2 => {
                            let sk = ((next.skew_x + dx * 0.25) * 2.0).round() * 0.5;
                            next.skew_x = sk.clamp(-45.0, 45.0);
                            format!("Skew X {:+.1}°", next.skew_x)
                        }
                        3 => {
                            let sk = ((next.skew_y - dy * 0.25) * 2.0).round() * 0.5;
                            next.skew_y = sk.clamp(-45.0, 45.0);
                            format!("Skew Y {:+.1}°", next.skew_y)
                        }
                        _ => {
                            let sk = ((next.skew_y + dy * 0.25) * 2.0).round() * 0.5;
                            next.skew_y = sk.clamp(-45.0, 45.0);
                            format!("Skew Y {:+.1}°", next.skew_y)
                        }
                    }
                } else {
                    match idx {
                        0 => {
                            next.keystone_v =
                                (((next.keystone_v - dy * 0.25) * 2.0).round() * 0.5)
                                    .clamp(-45.0, 45.0);
                            format!("Pitch {:+.1}°", next.keystone_v)
                        }
                        2 => {
                            next.keystone_v =
                                (((next.keystone_v + dy * 0.25) * 2.0).round() * 0.5)
                                    .clamp(-45.0, 45.0);
                            format!("Pitch {:+.1}°", next.keystone_v)
                        }
                        1 => {
                            next.keystone_h =
                                (((next.keystone_h - dx * 0.25) * 2.0).round() * 0.5)
                                    .clamp(-45.0, 45.0);
                            format!("Yaw {:+.1}°", next.keystone_h)
                        }
                        _ => {
                            next.keystone_h =
                                (((next.keystone_h + dx * 0.25) * 2.0).round() * 0.5)
                                    .clamp(-45.0, 45.0);
                            format!("Yaw {:+.1}°", next.keystone_h)
                        }
                    }
                }
            }
            TransformDragHandle::Shift => {
                next.shift_x = ((next.shift_x + dx / hx.max(12.0)) * 100.0).round() / 100.0;
                next.shift_y = ((next.shift_y + dy / hy.max(12.0)) * 100.0).round() / 100.0;
                next.shift_x = next.shift_x.clamp(-1.0, 1.0);
                next.shift_y = next.shift_y.clamp(-1.0, 1.0);
                if next.shift_x.abs() > 1e-3 || next.shift_y.abs() > 1e-3 {
                    next.auto_crop_straighten = false;
                }
                format!(
                    "Shift {:+.0}%, {:+.0}%",
                    next.shift_x * 100.0,
                    next.shift_y * 100.0
                )
            }
        };

        next.clamp_all();
        self.kobo.finish_recipe = next;
        if let Some(ref mut td) = self.kobo.transform_drag {
            td.hud_label = hud;
        }
        self.kobo_recompute_finish_preview(cx);
    }

    pub(crate) fn kobo_transform_pointer_up(&mut self, cx: &mut Context<Self>) {
        if self.kobo.transform_drag.take().is_some() {
            cx.notify();
        }
    }
}
