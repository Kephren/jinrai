//! First-class persistent **Kōbō (工房) Mode** workspace controller (peer to Zen Mode).
//!
//! Owns `self.kobo: KoboState` and `self.layout.kobo_mode`:
//! - Never unexpectedly vanishes when running Edit, Pose, Inpaint, Outpaint, Cutout, Upscale, or Vision.
//! - Preserves active image, tool, zoom/pan, mask strokes, outpaint padding, crop frame, and Before/After
//!   state when switching between Chat, Zen, and Kōbō.
//! - Powers the desktop left vertical Tool Rail, slim contextual dropdown Options Ribbon, direct 4-edge
//!   Outpaint drag handles, 8-handle Local Crop, WYSIWYG composited Mask Paint/Erase, and right Inspector dock.

use crate::*;

pub(crate) const KOBO_BRUSH_PRESETS: [u32; 8] = [8, 16, 24, 36, 56, 84, 128, 180];
pub(crate) const KOBO_ASPECT_PRESETS: [&str; 6] = ["Free", "16:9", "4:3", "1:1", "3:2", "9:16"];
pub(crate) const KOBO_CROP_APPLY_OPTIONS: [&str; 5] = [
    "Save Crop",
    "Crop → Cutout",
    "Crop & Edit in Kōbō",
    "Crop & Upscale",
    "Copy Cropped Image",
];

impl JinraiApp {
    /// Toggles persistent **Kōbō (工房) Mode** (`Ctrl+Alt+K` / top-bar Kōbō button),
    /// preserving all existing Kōbō workspace state across toggles.
    pub(crate) fn toggle_kobo_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.layout.kobo_mode {
            self.exit_kobo_mode(window, cx);
        } else {
            self.enter_kobo_mode(window, cx);
        }
    }

    pub(crate) fn exit_kobo_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.layout.kobo_mode {
            return;
        }
        self.layout.kobo_mode = false;
        self.kobo.drag = None;
        self.kobo.mask_painting = false;
        self.kobo.brush_cursor_img_pos = None;
        self.kobo.outpaint_drag = None;
        self.kobo.outpaint_hover_handle = None;
        self.kobo.cutout_drag = None;
        self.kobo.crop_drag = None;
        self.kobo.crop_hover_handle = None;
        self.kobo.transform_drag = None;
        self.kobo.transform_hover_handle = None;
        self.kobo.active_resize = None;
        if let Some(prev_bar) = self.kobo.pre_kobo_bar_mode.take() {
            self.layout.model_bar_mode = prev_bar;
        }
        self.persist_session_workspace_layout_mode();
        self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
        cx.notify();
    }

    pub(crate) fn enter_kobo_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.enter_kobo_mode_internal(true, window, cx);
    }

    pub(crate) fn enter_kobo_mode_internal(
        &mut self,
        persist: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.layout.zen_mode {
            self.layout.zen_mode = false;
        }
        self.overlays.image_lightbox = None;
        self.overlays.image_context_menu = None;
        self.overlays.active_picker = None;
        self.results.turn_actions_popover = None;
        if self.kobo.pre_kobo_bar_mode.is_none() {
            self.kobo.pre_kobo_bar_mode = Some(self.layout.model_bar_mode);
        }
        self.layout.kobo_mode = true;
        if self.deck.items.is_empty() {
            self.refresh_deck_items();
        }
        // Keep existing image if still valid; otherwise pick Active Image or latest session render.
        let need_pick = self
            .kobo
            .path
            .as_ref()
            .is_none_or(|p| !p.is_file());
        if need_pick {
            let fallback = self
                .comfy
                .active_image
                .clone()
                .filter(|p| p.is_file())
                .or_else(|| {
                    self.deck
                        .items
                        .iter()
                        .find(|it| !it.in_trash && it.path.is_file())
                        .map(|it| it.path.clone())
                });
            if let Some(p) = fallback {
                self.kobo_load_image(p, false, cx);
            }
        }
        self.sync_model_bar_for_kobo_tool(self.kobo.tool);
        if persist {
            self.persist_session_workspace_layout_mode();
        }
        self.kobo.focus_handle.focus(window, cx);
        cx.notify();
    }

    /// Enters persistent **Kōbō (工房) Mode** focused directly on `path` and `tool`.
    /// Preserves zoom/pan if already viewing the same image.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn open_kobo_studio(
        &mut self,
        path: PathBuf,
        tool: KoboTool,
        workflow_override: Option<String>,
        aspect_override: Option<String>,
        initial_prompt: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !path.is_file() {
            self.status_text = SharedString::from(format!("Image not found: {}", path.display()));
            cx.notify();
            return;
        }
        if self.layout.zen_mode {
            self.layout.zen_mode = false;
        }
        // Preserve zoom/pan if hopping from Preview Lightbox of the exact same image!
        let lb_view = self
            .overlays
            .image_lightbox
            .as_ref()
            .filter(|lb| lb.path == path)
            .map(|lb| (lb.zoom, lb.pan));

        self.overlays.image_lightbox = None;
        self.overlays.image_context_menu = None;
        self.overlays.active_picker = None;
        self.results.turn_actions_popover = None;
        self.deck.matrix_menu_open = false;

        if self.kobo.pre_kobo_bar_mode.is_none() {
            self.kobo.pre_kobo_bar_mode = Some(self.layout.model_bar_mode);
        }
        self.layout.kobo_mode = true;
        if self.deck.items.is_empty() {
            self.refresh_deck_items();
        }

        let same_img = self.kobo.path.as_ref() == Some(&path);
        if !same_img {
            self.kobo_load_image(path.clone(), false, cx);
        }
        if let Some((z, p)) = lb_view {
            self.kobo.zoom = z;
            self.kobo.pan = p;
        }
        self.kobo.tool = tool;
        self.kobo.workflow_override = workflow_override;

        if let Some(ar_str) = aspect_override.as_deref() {
            if let Some((aw, ah)) = Self::parse_aspect_pair(ar_str) {
                match tool {
                    KoboTool::Outpaint => {
                        if let Some((nw, nh)) = self.kobo.natural_size {
                            self.kobo.outpaint_pad =
                                compute_outpaint_padding_for_aspect(nw, nh, aw, ah);
                            self.kobo.outpaint_aspect_preset =
                                Self::match_static_aspect_label(ar_str);
                        }
                    }
                    KoboTool::Crop => {
                        self.kobo.crop_aspect = Some((aw, ah));
                        self.kobo.crop_rect =
                            Self::fit_crop_rect_to_aspect(self.kobo.natural_size, (aw, ah));
                    }
                    _ => {}
                }
            }
        }

        if let Some(prompt) = initial_prompt {
            self.kobo.prompt_input.update(cx, |ta, cx| {
                ta.set_value(prompt, window, cx);
            });
        }
        self.sync_model_bar_for_kobo_tool(tool);
        self.persist_session_workspace_layout_mode();
        self.kobo.focus_handle.focus(window, cx);
        cx.notify();
    }

    /// Loads `path` into Kōbō's active canvas, loading its persisted Fusion-style Milestone
    /// Timeline from SQLite (or initializing a fresh Origin timeline) and resetting transient tool state.
    pub(crate) fn kobo_load_image(
        &mut self,
        path: PathBuf,
        preserve_view: bool,
        cx: &mut Context<Self>,
    ) {
        if !path.is_file() {
            return;
        }
        let path_str = path.to_string_lossy().to_string();
        let loaded_tl = self
            .store
            .load_kobo_timeline_for_path(&path_str)
            .ok()
            .flatten();
        let timeline = loaded_tl.unwrap_or_else(|| KoboTimeline::new_origin(path_str.clone()));
        let parent_before = timeline
            .active_node()
            .and_then(|n| n.parent_id.as_deref())
            .and_then(|pid| timeline.node(pid))
            .map(|p| PathBuf::from(&p.output_path))
            .filter(|p| p.is_file());
        self.kobo.timeline = Some(timeline);
        self.kobo.inspected_milestone_id = None;
        self.kobo.milestone_panel_active = false;
        self.kobo_swap_canvas_image(path, parent_before, preserve_view, cx);
    }

    /// Low-level 0ms canvas image swap (used by `kobo_load_image`, Undo/Redo, Timeline Scrub,
    /// Branch Switch, and completed renders without clobbering `self.kobo.timeline`).
    pub(crate) fn kobo_swap_canvas_image(
        &mut self,
        path: PathBuf,
        before_path: Option<PathBuf>,
        preserve_view: bool,
        cx: &mut Context<Self>,
    ) {
        if !path.is_file() {
            return;
        }
        let filename = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("image")
            .to_string();
        let prev_size = self.kobo.natural_size;
        let natural_size = jinrai_core::thumbs::read_image_dimensions(&path);
        let has_alpha = self.image_has_alpha_cached(&path);
        self.kobo.path = Some(path.clone());
        self.kobo.filename = filename;
        self.kobo.natural_size = natural_size;
        self.kobo.has_alpha = has_alpha;
        self.kobo.checkerboard_override = None;
        self.kobo.before_path = before_path;
        self.kobo.showing_before = false;
        self.kobo.mask_strokes.clear();
        self.kobo.mask_redo.clear();
        self.kobo.mask_invert = false;
        self.kobo.mask_painting = false;
        self.kobo.mask_preview_cache = (0, 0, Vec::new());
        self.set_kobo_mask_preview_image(None, cx);
        self.kobo.mask_live_surface = None;
        self.kobo.mask_last_upload = None;
        self.kobo.brush_cursor_img_pos = None;
        self.kobo.finish_recipe = FinishRecipe::default();
        self.kobo.retouch_redo.clear();
        self.kobo.retouch_painting = false;
        self.kobo.retouch_cursor_img_pos = None;
        self.kobo.retouch_live_session = None;
        self.kobo.retouch_last_upload = None;
        self.kobo.active_slider_drag = None;
        self.kobo.finish_eyedropper_active = false;
        self.kobo.finish_auto_grade_rationale = None;
        self.set_kobo_finish_preview_image(None, cx);
        self.kobo.finish_preview_dims = None;
        self.kobo.finish_preview_in_flight = false;
        self.kobo.finish_preview_dirty = false;
        self.kobo.finish_proxy = None;
        self.kobo.finish_proxy_path = None;
        self.kobo.outpaint_pad = OutpaintPadding::default();
        self.kobo.outpaint_aspect_preset = None;
        self.kobo.outpaint_drag = None;
        self.kobo.outpaint_hover_handle = None;
        self.kobo.cutout_drag = None;
        self.kobo.crop_rect = (0.05, 0.05, 0.95, 0.95);
        self.kobo.crop_aspect = None;
        self.kobo.crop_drag = None;
        self.kobo.crop_hover_handle = None;
        self.kobo.transform_drag = None;
        self.kobo.transform_hover_handle = None;
        self.kobo.drag = None;
        self.kobo.split_wipe_dragging = false;
        self.kobo.last_prompt_expanded = false;
        self.kobo.vision_error = None;
        self.kobo.vision_reader_open = false;
        if self.kobo.vision_result_path.as_ref() != Some(&path) {
            if let Some(cached) = self.kobo.vision_cache.get(&path).cloned() {
                self.kobo.vision_critique = cached.critique;
                self.kobo.vision_reverse = cached.reverse;
            } else {
                self.kobo.vision_critique = None;
                self.kobo.vision_reverse = None;
            }
            self.kobo.vision_result_path = Some(path.clone());
        }
        let same_dims = prev_size.is_some() && prev_size == natural_size;
        if !(preserve_view && same_dims) {
            self.kobo.zoom = 1.0;
            self.kobo.pan = (0.0, 0.0);
        }
        self.comfy.active_image = Some(path);
        if self.kobo.is_finish_tool() {
            self.kobo_ensure_finish_proxy(cx);
        }
        cx.notify();
    }

    pub(crate) fn sync_model_bar_for_kobo_tool(&mut self, tool: KoboTool) {
        let next = match tool {
            KoboTool::Mask | KoboTool::Erase | KoboTool::Outpaint => ModelBarMode::ComfyInpaint,
            KoboTool::Edit => ModelBarMode::ComfyEdit,
            KoboTool::Pose => ModelBarMode::ComfyPose,
            KoboTool::Cutout => ModelBarMode::ComfyCutout,
            KoboTool::Upscale => ModelBarMode::ComfyUpscale,
            KoboTool::Vision => ModelBarMode::Llm,
            KoboTool::Pan
            | KoboTool::Crop
            | KoboTool::ToneColor
            | KoboTool::DetailOptics
            | KoboTool::Geometry
            | KoboTool::CloneStamp
            | KoboTool::DodgeBurn
            | KoboTool::SoftenSharpen => {
                if self.layout.model_bar_mode == ModelBarMode::Llm {
                    ModelBarMode::ComfyInpaint
                } else {
                    self.layout.model_bar_mode
                }
            }
        };
        if self.layout.model_bar_mode != next {
            self.layout.model_bar_mode = next;
        }
        // Always sync the active tool's saved workflow profile (e.g. switching Mask <-> Erase
        // shares ModelBarMode::ComfyInpaint but uses distinct Inpaint vs Erase workflows!).
        self.apply_active_comfy_workflow_profile();
    }

    pub(crate) fn set_kobo_tool(
        &mut self,
        tool: KoboTool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.kobo.tool = tool;
        // Clicking any tool on the Left Tool Rail switches the Right Dock back to the Action Panel
        // (ready to branch a brand-new edit from the currently active/scrubbed step!).
        self.kobo.milestone_panel_active = false;
        self.kobo.drag = None;
        self.kobo.mask_painting = false;
        if tool == KoboTool::Erase && self.kobo.mask_invert {
            self.kobo.mask_invert = false;
            self.rebuild_kobo_mask_preview(cx);
        }
        if !matches!(tool, KoboTool::Mask | KoboTool::Erase) {
            self.kobo.brush_cursor_img_pos = None;
        }
        self.kobo.outpaint_drag = None;
        self.kobo.outpaint_hover_handle = None;
        self.kobo.cutout_drag = None;
        self.kobo.crop_drag = None;
        self.kobo.crop_hover_handle = None;
        self.kobo.transform_drag = None;
        self.kobo.transform_hover_handle = None;
        self.kobo.retouch_painting = false;
        self.kobo.finish_eyedropper_active = false;
        self.kobo.split_wipe_dragging = false;
        if !self.kobo.is_local_brush_tool() {
            self.kobo.retouch_cursor_img_pos = None;
        } else {
            self.kobo.retouch_kind = match tool {
                KoboTool::CloneStamp => RetouchBrushKind::CloneStamp,
                KoboTool::DodgeBurn => RetouchBrushKind::Dodge,
                KoboTool::SoftenSharpen => RetouchBrushKind::Sharpen,
                _ => self.kobo.retouch_kind,
            };
        }
        if self.kobo.is_finish_tool() {
            self.kobo_ensure_finish_proxy(cx);
        }
        self.sync_model_bar_for_kobo_tool(tool);
        if tool == KoboTool::Edit
            && let Some(p) = self.kobo.path.clone()
            && self.comfy.editing_source_image.is_none()
        {
            self.comfy.editing_source_image = Some(p);
        }
        if tool == KoboTool::Pose
            && let Some(p) = self.kobo.path.clone()
            && self.comfy.posing_source_images.is_empty()
        {
            self.comfy.posing_source_images.push(p);
        }
        self.kobo.focus_handle.focus(window, cx);
        cx.notify();
    }

    pub(crate) fn kobo_step_gallery(&mut self, delta: isize, cx: &mut Context<Self>) -> bool {
        let items: Vec<PathBuf> = self
            .deck
            .items
            .iter()
            .filter(|it| !it.in_trash && it.path.is_file())
            .map(|it| it.path.clone())
            .collect();
        if items.len() <= 1 {
            return false;
        }
        let cur_idx = self
            .kobo
            .path
            .as_ref()
            .and_then(|p| items.iter().position(|it| it == p))
            .map(|i| i as isize)
            .unwrap_or(0);
        let len = items.len() as isize;
        let next_idx = ((cur_idx + delta) % len + len) as usize % items.len();
        let next_path = items[next_idx].clone();
        self.kobo_load_image(next_path, false, cx);
        true
    }

    /// Refreshes the in-memory Kōbō timelines cache from SQLite for 0ms Gallery Stack rendering.
    pub(crate) fn refresh_kobo_timelines_cache(&mut self) {
        self.deck.kobo_timelines_cache = self
            .store
            .load_all_kobo_timelines()
            .unwrap_or_default();
    }

    /// Toggles Stacked (branch tips only) ↔ Flat (all files) Gallery mode across Kōbō & Deck.
    pub(crate) fn toggle_gallery_stacked_mode(&mut self, cx: &mut Context<Self>) {
        self.deck.gallery_stacked = !self.deck.gallery_stacked;
        self.status_text = SharedString::from(if self.deck.gallery_stacked {
            "Gallery: Stacked (branch tips)"
        } else {
            "Gallery: Flat (all steps)"
        });
        cx.notify();
    }

    /// Expands or collapses an individual branch tip's ancestor stack inline in the Gallery.
    pub(crate) fn toggle_gallery_stack_expand(&mut self, tip_path: PathBuf, cx: &mut Context<Self>) {
        if !self.deck.expanded_stack_tips.remove(&tip_path) {
            self.deck.expanded_stack_tips.insert(tip_path);
        }
        cx.notify();
    }

    /// Builds Gallery display entries from `items`:
    /// - In **Stacked** mode (for `Session` & `All` scopes), every live branch tip renders as a
    ///   single stack card (with `stack_count` & `has_forks`), hiding intermediate ancestors unless
    ///   that specific stack is expanded inline.
    /// - **Favorites** and **Trash** scopes always render flat so starred intermediates & trashed
    ///   attempts are never hidden.
    pub(crate) fn build_stacked_gallery_entries(&self, items: &[DeckItem]) -> Vec<GalleryDisplayEntry> {
        if !self.deck.gallery_stacked
            || matches!(self.deck.scope, DeckScope::Starred | DeckScope::Trash)
            || self.deck.kobo_timelines_cache.is_empty()
        {
            return items
                .iter()
                .cloned()
                .map(|item| GalleryDisplayEntry {
                    item,
                    stack_count: 1,
                    has_forks: false,
                    is_expanded: false,
                    is_stack_child: false,
                })
                .collect();
        }

        let item_by_path: HashMap<PathBuf, &DeckItem> =
            items.iter().map(|it| (it.path.clone(), it)).collect();
        let mut tip_map: HashMap<PathBuf, jinrai_core::BranchTipInfo> = HashMap::new();
        let mut hidden_ancestors: std::collections::HashSet<PathBuf> =
            std::collections::HashSet::new();

        for tl in &self.deck.kobo_timelines_cache {
            for tip in tl.live_branch_tips() {
                if tip.step_count <= 1 {
                    continue;
                }
                let tip_pb = PathBuf::from(&tip.tip_path);
                if !item_by_path.contains_key(&tip_pb) {
                    continue;
                }
                for anc in &tip.ancestor_paths {
                    hidden_ancestors.insert(PathBuf::from(anc));
                }
                tip_map.insert(tip_pb, tip);
            }
        }
        // Never hide a path that is itself a live branch tip!
        for tip_pb in tip_map.keys() {
            hidden_ancestors.remove(tip_pb);
        }

        let mut out = Vec::with_capacity(items.len());
        for it in items {
            if hidden_ancestors.contains(&it.path) {
                continue;
            }
            if let Some(tip) = tip_map.get(&it.path) {
                let is_expanded = self.deck.expanded_stack_tips.contains(&it.path);
                out.push(GalleryDisplayEntry {
                    item: it.clone(),
                    stack_count: tip.step_count,
                    has_forks: tip.has_forks,
                    is_expanded,
                    is_stack_child: false,
                });
                if is_expanded {
                    // Show ancestors newest-to-oldest right beneath the expanded tip card
                    for anc in tip.ancestor_paths.iter().rev() {
                        let anc_pb = PathBuf::from(anc);
                        if let Some(anc_item) = item_by_path.get(&anc_pb) {
                            out.push(GalleryDisplayEntry {
                                item: (*anc_item).clone(),
                                stack_count: 1,
                                has_forks: false,
                                is_expanded: false,
                                is_stack_child: true,
                            });
                        }
                    }
                }
            } else {
                out.push(GalleryDisplayEntry {
                    item: it.clone(),
                    stack_count: 1,
                    has_forks: false,
                    is_expanded: false,
                    is_stack_child: false,
                });
            }
        }
        out
    }

    /// Persists the current Kōbō timeline to SQLite (when non-trivial or already saved) and
    /// refreshes the Gallery Stacks cache immediately.
    pub(crate) fn persist_kobo_timeline(&mut self) {
        if let Some(ref tl) = self.kobo.timeline
            && tl.nodes.len() > 1
        {
            let _ = self.store.save_kobo_timeline(tl);
        }
        self.refresh_kobo_timelines_cache();
    }

    /// Syncs Kōbō's active canvas & SQLite-persisted Milestone Timeline when an image is moved to
    /// recoverable Deck Trash: hides the trashed milestone, updates SQLite, and smoothly rolls
    /// Kōbō onto the nearest surviving milestone (or next non-trashed Gallery image).
    pub(crate) fn kobo_sync_image_trashed(
        &mut self,
        removed_path: &std::path::Path,
        cx: &mut Context<Self>,
    ) {
        let p_str = removed_path.to_string_lossy().to_string();
        let _ = self.store.sync_kobo_timeline_path_trashed(&p_str);
        let mut next_canvas: Option<(PathBuf, Option<PathBuf>)> = None;
        let mut clear_canvas = false;
        if let Some(ref mut tl) = self.kobo.timeline
            && tl.mark_path_trashed(&p_str)
        {
            let _ = self.store.save_kobo_timeline(tl);
            if self.kobo.path.as_deref() == Some(removed_path) {
                if let Some(active) = tl.active_node().filter(|n| !n.trashed) {
                    let cand = PathBuf::from(&active.output_path);
                    if cand.is_file() {
                        let parent_p = active
                            .parent_id
                            .as_deref()
                            .and_then(|pid| tl.node(pid))
                            .filter(|pn| !pn.trashed)
                            .map(|pn| PathBuf::from(&pn.output_path))
                            .filter(|pp| pp.is_file());
                        next_canvas = Some((cand, parent_p));
                    } else {
                        clear_canvas = true;
                    }
                } else {
                    clear_canvas = true;
                }
            }
            if let Some(ref iid) = self.kobo.inspected_milestone_id
                && tl.node(iid).is_some_and(|n| n.trashed)
            {
                let cur_id = tl.active_node_id.clone();
                let is_hist = tl.is_historic(&cur_id);
                self.kobo.inspected_milestone_id = if is_hist { Some(cur_id) } else { None };
                self.kobo.milestone_panel_active = is_hist;
            }
        } else if self.kobo.path.as_deref() == Some(removed_path) {
            clear_canvas = true;
        }
        self.refresh_kobo_timelines_cache();
        if let Some((cand, before)) = next_canvas {
            self.kobo_swap_canvas_image(cand, before, true, cx);
        } else if clear_canvas {
            if let Some(fallback) = self
                .deck
                .items
                .iter()
                .find(|it| !it.in_trash && it.path != removed_path && it.path.is_file())
                .map(|it| it.path.clone())
            {
                self.kobo_load_image(fallback, false, cx);
            } else {
                self.kobo.path = None;
                self.kobo.filename.clear();
                self.kobo.natural_size = None;
                self.kobo.before_path = None;
                self.kobo.timeline = None;
                self.kobo.inspected_milestone_id = None;
            }
        }
    }

    /// Syncs Kōbō's SQLite-persisted Milestone Timeline when an image is restored from Deck Trash.
    pub(crate) fn kobo_sync_image_restored(
        &mut self,
        restored_path: &std::path::Path,
        cx: &mut Context<Self>,
    ) {
        let p_str = restored_path.to_string_lossy().to_string();
        let _ = self.store.sync_kobo_timeline_path_restored(&p_str);
        if let Some(ref mut tl) = self.kobo.timeline
            && tl.mark_path_restored(&p_str)
        {
            let _ = self.store.save_kobo_timeline(tl);
            cx.notify();
        }
        self.refresh_kobo_timelines_cache();
    }

    /// Syncs Kōbō's active canvas & SQLite-persisted Milestone Timeline when an image is
    /// permanently deleted (individual flame delete or Empty Trash).
    pub(crate) fn kobo_sync_image_deleted(
        &mut self,
        deleted_path: Option<&std::path::Path>,
        cx: &mut Context<Self>,
    ) {
        if let Some(p) = deleted_path {
            let p_str = p.to_string_lossy().to_string();
            let _ = self.store.sync_kobo_timeline_path_deleted(&p_str);
            if let Some(ref mut tl) = self.kobo.timeline
                && tl.prune_path_permanently(&p_str)
            {
                if tl.nodes.is_empty() {
                    self.kobo.timeline = None;
                } else {
                    let _ = self.store.save_kobo_timeline(tl);
                }
            }
            if self.kobo.path.as_deref() == Some(p) {
                if let Some(fallback) = self
                    .deck
                    .items
                    .iter()
                    .find(|it| !it.in_trash && it.path != p && it.path.is_file())
                    .map(|it| it.path.clone())
                {
                    self.kobo_load_image(fallback, false, cx);
                } else {
                    self.kobo.path = None;
                    self.kobo.filename.clear();
                    self.kobo.natural_size = None;
                    self.kobo.before_path = None;
                    self.kobo.timeline = None;
                }
            }
        } else {
            // Empty Trash: prune all trashed nodes whose files were permanently deleted
            let _ = self.store.prune_trashed_kobo_timelines();
            if let Some(ref mut tl) = self.kobo.timeline {
                let dead: Vec<String> = tl
                    .nodes
                    .iter()
                    .filter(|n| n.trashed && !std::path::Path::new(&n.output_path).is_file())
                    .map(|n| n.output_path.clone())
                    .collect();
                for dp in dead {
                    tl.prune_path_permanently(&dp);
                }
                if tl.nodes.is_empty() {
                    self.kobo.timeline = None;
                } else {
                    let _ = self.store.save_kobo_timeline(tl);
                }
            }
        }
        self.refresh_kobo_timelines_cache();
        cx.notify();
    }

    /// Records a completed Kōbō operation (Crop, Inpaint, Outpaint, Cutout, Edit, Pose, Upscale)
    /// into the persistent Fusion 360 Milestone Timeline (auto-branching if rolled back, or
    /// updating the node in-place during Replay Downstream) and swaps Kōbō's canvas cleanly.
    pub(crate) fn notify_kobo_stage_result_with_milestone(
        &mut self,
        orig_source: &std::path::Path,
        new_output: PathBuf,
        resolved_seed: Option<u64>,
        fallback_op: MilestoneOp,
        cx: &mut Context<Self>,
    ) {
        let mut op = self.kobo.pending_milestone_op.take().unwrap_or(fallback_op);
        if resolved_seed.is_some() {
            op.set_seed(resolved_seed);
        }
        let orig_str = orig_source.to_string_lossy().to_string();
        let out_str = new_output.to_string_lossy().to_string();

        // 1. Replay Downstream in-place update
        if let Some(replay_id) = self.kobo.active_replay_node_id.take() {
            let resolved_wf = op.workflow().map(str::to_string);
            let parent_before = if let Some(ref mut tl) = self.kobo.timeline {
                tl.mark_replayed_with_workflow(
                    &replay_id,
                    out_str.clone(),
                    resolved_seed,
                    resolved_wf,
                );
                tl.scrub_to(&replay_id);
                tl.effective_input_path(&replay_id)
                    .map(PathBuf::from)
                    .filter(|p| p.is_file())
            } else {
                None
            };
            self.persist_kobo_timeline();
            self.kobo_swap_canvas_image(
                new_output,
                parent_before.or_else(|| Some(orig_source.to_path_buf())),
                true,
                cx,
            );
            self.kobo_drain_replay_queue(cx);
            return;
        }

        // 2. Normal completion: append child (auto-branching if active cursor was rolled back!)
        let should_attach = self.kobo.path.as_deref() == Some(orig_source) || self.layout.kobo_mode;
        if should_attach {
            let tl = self
                .kobo
                .timeline
                .get_or_insert_with(|| KoboTimeline::new_origin(orig_str.clone()));
            let parent_id = if tl
                .active_node()
                .is_some_and(|n| n.output_path == orig_str)
            {
                tl.active_node_id.clone()
            } else if let Some(existing) = tl.find_node_by_path(&orig_str) {
                existing.id.clone()
            } else {
                // Unrelated image started a fresh edit chain
                *tl = KoboTimeline::new_origin(orig_str.clone());
                tl.root_id.clone()
            };
            let new_id = tl.append_child(&parent_id, op, out_str);
            let tl_id = tl.root_id.clone();
            // Newly created tip stays Action Panel only (not a historic milestone yet!)
            self.kobo.inspected_milestone_id = None;
            self.kobo.milestone_panel_active = false;
            self.kobo.last_deleted_tip_op = None;
            self.kobo.last_chain_output = Some((tl_id.clone(), new_output.clone()));
            self.kobo.active_chain_anchor = Some((tl_id, new_id));
            self.persist_kobo_timeline();
            self.kobo_swap_canvas_image(new_output, Some(orig_source.to_path_buf()), true, cx);
        } else {
            // Even if rendered outside Kōbō (e.g. Chat / Deck context menu), persist lineage in SQLite!
            let mut tl = self
                .store
                .load_kobo_timeline_for_path(&orig_str)
                .ok()
                .flatten()
                .unwrap_or_else(|| KoboTimeline::new_origin(orig_str.clone()));
            let parent_id = tl
                .find_node_by_path(&orig_str)
                .map(|n| n.id.clone())
                .unwrap_or_else(|| tl.active_node_id.clone());
            tl.append_child(&parent_id, op, out_str);
            let _ = self.store.save_kobo_timeline(&tl);
            self.refresh_kobo_timelines_cache();
        }
    }

    // -------------------------------------------------------------------------
    // Two-Tier Always-Available Undo / Redo + Fusion 360 Milestone Timeline Ops
    // -------------------------------------------------------------------------

    pub(crate) fn kobo_effective_erase_workflow_stem(&self) -> Option<String> {
        let req = self
            .kobo
            .workflow_override
            .as_deref()
            .or(self.comfy.active_erase_workflow.as_deref())
            .or(self.config.comfyui.default_erase_workflow.as_deref());
        resolve_comfy_erase_workflow(&self.comfy.workflows, req).map(|w| w.stem)
    }

    pub(crate) fn kobo_can_undo(&self) -> bool {
        (self.kobo.is_mask_tool() && !self.kobo.mask_strokes.is_empty())
            || (self.kobo.is_local_brush_tool()
                && !self.kobo.finish_recipe.retouch_strokes.is_empty())
            || self.kobo.timeline.as_ref().is_some_and(|tl| tl.can_undo())
    }

    pub(crate) fn kobo_can_redo(&self) -> bool {
        (self.kobo.is_mask_tool() && !self.kobo.mask_redo.is_empty())
            || (self.kobo.is_local_brush_tool() && !self.kobo.retouch_redo.is_empty())
            || self.kobo.timeline.as_ref().is_some_and(|tl| tl.can_redo())
    }

    /// Restores a `MilestoneOp`'s exact live configuration (tool, mask strokes + invert, outpaint
    /// padding, crop rectangle, cutout mode, Edit/Pose refs, and prompt text) onto the currently
    /// loaded input image in Action Panel so Undo and Restore & Fork give back the exact
    /// pre-render workspace frame ready to tweak and re-run as a fork!
    pub(crate) fn kobo_restore_op_as_live_draft(
        &mut self,
        op: &MilestoneOp,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.kobo.milestone_panel_active = false;
        self.kobo.inspected_milestone_id = None;
        match op {
            MilestoneOp::Origin => {}
            MilestoneOp::Inpaint {
                prompt,
                workflow,
                strokes,
                invert,
                ..
            } => {
                let is_erase = prompt.trim().is_empty()
                    && !*invert
                    && workflow
                        .as_deref()
                        .is_some_and(|w| {
                            let low = w.to_ascii_lowercase();
                            low.contains("lama") || low.contains("remove")
                        });
                self.set_kobo_tool(
                    if is_erase {
                        KoboTool::Erase
                    } else {
                        KoboTool::Mask
                    },
                    window,
                    cx,
                );
                if is_erase
                    && let Some(wf_stem) = workflow.as_deref()
                    && let Some(found) = resolve_comfy_erase_workflow(&self.comfy.workflows, Some(wf_stem))
                {
                    self.comfy.active_erase_workflow = Some(found.stem);
                }
                self.kobo.mask_strokes = strokes.clone();
                self.kobo.mask_redo.clear();
                self.kobo.mask_invert = !is_erase && *invert;
                self.rebuild_kobo_mask_preview(cx);
                if !is_erase {
                    self.kobo
                        .prompt_input
                        .update(cx, |ed, cx| ed.set_value(prompt.clone(), window, cx));
                }
            }
            MilestoneOp::Outpaint { prompt, pad, .. } => {
                self.set_kobo_tool(KoboTool::Outpaint, window, cx);
                self.kobo.outpaint_pad = *pad;
                self.kobo
                    .prompt_input
                    .update(cx, |ed, cx| ed.set_value(prompt.clone(), window, cx));
            }
            MilestoneOp::Crop { rect } => {
                self.set_kobo_tool(KoboTool::Crop, window, cx);
                if let Some((nw, nh)) = self.kobo.natural_size
                    && nw > 0
                    && nh > 0
                {
                    let x0 = (rect.x as f32 / nw as f32).clamp(0.0, 0.98);
                    let y0 = (rect.y as f32 / nh as f32).clamp(0.0, 0.98);
                    let x1 = ((rect.x + rect.width) as f32 / nw as f32).clamp(x0 + 0.02, 1.0);
                    let y1 = ((rect.y + rect.height) as f32 / nh as f32).clamp(y0 + 0.02, 1.0);
                    self.kobo.crop_rect = (x0, y0, x1, y1);
                }
            }
            MilestoneOp::Finish { recipe } => {
                let target_tool = if !recipe.retouch_strokes.is_empty()
                    && !recipe.has_geometry_ops()
                    && recipe.exposure.abs() < 1e-3
                    && recipe.temperature.abs() < 1e-2
                {
                    match recipe.retouch_strokes.last().map(|s| s.kind) {
                        Some(RetouchBrushKind::CloneStamp) => KoboTool::CloneStamp,
                        Some(RetouchBrushKind::Sharpen | RetouchBrushKind::Soften) => {
                            KoboTool::SoftenSharpen
                        }
                        _ => KoboTool::DodgeBurn,
                    }
                } else if recipe.has_geometry_ops()
                    && recipe.exposure.abs() < 1e-3
                    && recipe.contrast.abs() < 1e-2
                    && recipe.temperature.abs() < 1e-2
                {
                    KoboTool::Geometry
                } else if (recipe.has_spatial_ops()
                    || recipe.grain_amount > 0.5
                    || recipe.vignette_amount.abs() > 0.5
                    || recipe.has_seam_blend())
                    && recipe.exposure.abs() < 1e-3
                    && recipe.temperature.abs() < 1e-2
                {
                    KoboTool::DetailOptics
                } else {
                    KoboTool::ToneColor
                };
                self.set_kobo_tool(target_tool, window, cx);
                self.kobo.finish_recipe = recipe.clone();
                self.kobo_recompute_finish_preview(cx);
            }
            MilestoneOp::Cutout { full_frame, .. } => {
                self.set_kobo_tool(KoboTool::Cutout, window, cx);
                self.kobo.cutout_output_mode = if *full_frame {
                    CutoutOutputMode::FullFrame
                } else {
                    CutoutOutputMode::Trimmed
                };
            }
            MilestoneOp::Edit {
                prompt, extra_refs, ..
            } => {
                self.set_kobo_tool(KoboTool::Edit, window, cx);
                self.comfy.editing_source_image = self.kobo.path.clone();
                self.comfy.editing_extra_images = extra_refs
                    .iter()
                    .map(PathBuf::from)
                    .filter(|p| p.is_file())
                    .take(3)
                    .collect();
                self.kobo
                    .prompt_input
                    .update(cx, |ed, cx| ed.set_value(prompt.clone(), window, cx));
            }
            MilestoneOp::Pose { prompt, refs, .. } => {
                self.set_kobo_tool(KoboTool::Pose, window, cx);
                let mut all_refs = Vec::new();
                if let Some(p) = self.kobo.path.clone() {
                    all_refs.push(p);
                }
                for r in refs {
                    let pb = PathBuf::from(r);
                    if pb.is_file() && !all_refs.contains(&pb) && all_refs.len() < 4 {
                        all_refs.push(pb);
                    }
                }
                self.comfy.posing_source_images = all_refs;
                self.kobo
                    .prompt_input
                    .update(cx, |ed, cx| ed.set_value(prompt.clone(), window, cx));
            }
            MilestoneOp::Upscale { .. } => {
                self.set_kobo_tool(KoboTool::Upscale, window, cx);
            }
        }
        cx.notify();
    }

    /// Jumps to `node_id`'s parent (input) image in live Action Panel with `node_id`'s exact
    /// tool, mask strokes, outpaint padding, crop rect, refs, and prompt restored ready to fork!
    pub(crate) fn kobo_timeline_restore_and_fork(
        &mut self,
        node_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let info = self.kobo.timeline.as_ref().and_then(|tl| {
            let n = tl.node(node_id)?;
            let pid = n.parent_id.clone()?;
            Some((pid, n.op.clone()))
        });
        if let Some((parent_id, op)) = info {
            let label = op.short_label();
            self.kobo_timeline_scrub(&parent_id, window, cx);
            self.kobo_restore_op_as_live_draft(&op, window, cx);
            self.status_text = SharedString::from(format!(
                "Restored {label} on previous image — tweak & run to fork"
            ));
            cx.notify();
        }
    }

    pub(crate) fn kobo_undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.kobo.is_mask_tool() && !self.kobo.mask_strokes.is_empty() {
            self.kobo_mask_undo(cx);
            return;
        }
        if self.kobo.is_local_brush_tool()
            && !self.kobo.finish_recipe.retouch_strokes.is_empty()
        {
            self.kobo_retouch_undo(cx);
            return;
        }
        // Capture the undone step's exact op BEFORE rolling back so we can restore its live tool,
        // mask strokes, outpaint padding, crop rect, refs, and prompt directly onto its parent!
        let undone_op = self
            .kobo
            .timeline
            .as_ref()
            .and_then(|tl| tl.active_node().map(|n| n.op.clone()));
        let target = if let Some(ref mut tl) = self.kobo.timeline {
            let stepped = tl.undo().map(|n| {
                (
                    n.id.clone(),
                    n.op.short_label(),
                    PathBuf::from(&n.output_path),
                    n.parent_id.clone(),
                )
            });
            stepped.map(|(nid, label, p, parent_id)| {
                let parent_p = parent_id
                    .as_deref()
                    .and_then(|pid| tl.node(pid))
                    .map(|pn| PathBuf::from(&pn.output_path))
                    .filter(|pp| pp.is_file());
                (nid, label, p, parent_p)
            })
        } else {
            None
        };
        if let Some((_nid, parent_label, path, before)) = target {
            // Undo NEVER traps the user in a read-only Milestone Panel: stay in live Action Panel
            // armed with the undone step's exact tool, mask, geometry, and prompt to tweak & fork!
            self.kobo.inspected_milestone_id = None;
            self.kobo.milestone_panel_active = false;
            self.persist_kobo_timeline();
            if path.is_file() {
                self.kobo_swap_canvas_image(path, before, true, cx);
            }
            if let Some(op) = undone_op {
                let undone_label = op.short_label();
                self.kobo_restore_op_as_live_draft(&op, window, cx);
                self.status_text = SharedString::from(format!(
                    "Undo → restored {undone_label} on {parent_label} (tweak & run to fork)"
                ));
            } else {
                self.status_text = SharedString::from(format!("Undo → {parent_label}"));
            }
            cx.notify();
        }
    }

    pub(crate) fn kobo_redo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.kobo.is_mask_tool() && !self.kobo.mask_redo.is_empty() {
            self.kobo_mask_redo(cx);
            return;
        }
        if self.kobo.is_local_brush_tool() && !self.kobo.retouch_redo.is_empty() {
            self.kobo_retouch_redo(cx);
            return;
        }
        let target = if let Some(ref mut tl) = self.kobo.timeline {
            let stepped = tl.redo().map(|n| {
                (
                    n.id.clone(),
                    n.op.short_label(),
                    n.op.prompt_text().map(str::to_string),
                    PathBuf::from(&n.output_path),
                    n.parent_id.clone(),
                )
            });
            stepped.map(|(nid, label, prompt_opt, p, parent_id)| {
                let is_hist_editable = tl.is_historic(&nid) && parent_id.is_some();
                let parent_p = parent_id
                    .as_deref()
                    .and_then(|pid| tl.node(pid))
                    .map(|pn| PathBuf::from(&pn.output_path))
                    .filter(|pp| pp.is_file());
                (nid, label, prompt_opt, p, parent_p, is_hist_editable)
            })
        } else {
            None
        };
        if let Some((nid, label, prompt_opt, path, before, is_hist_editable)) = target {
            self.kobo.inspected_milestone_id = if is_hist_editable { Some(nid) } else { None };
            self.kobo.milestone_panel_active = is_hist_editable;
            if is_hist_editable && let Some(ptxt) = prompt_opt {
                self.kobo
                    .milestone_prompt_input
                    .update(cx, |ed, cx| ed.set_value(ptxt, window, cx));
            }
            self.persist_kobo_timeline();
            if path.is_file() {
                self.kobo_swap_canvas_image(path, before, true, cx);
            }
            self.status_text = SharedString::from(format!("Redo → {label}"));
            cx.notify();
        }
    }

    fn kobo_tool_for_milestone_op(op: &MilestoneOp) -> Option<KoboTool> {
        match op {
            MilestoneOp::Origin => None,
            MilestoneOp::Crop { .. } => Some(KoboTool::Crop),
            MilestoneOp::Finish { .. } => Some(KoboTool::ToneColor),
            MilestoneOp::Inpaint { .. } => Some(if op.is_erase_op() {
                KoboTool::Erase
            } else {
                KoboTool::Mask
            }),
            MilestoneOp::Outpaint { .. } => Some(KoboTool::Outpaint),
            MilestoneOp::Cutout { .. } => Some(KoboTool::Cutout),
            MilestoneOp::Edit { .. } => Some(KoboTool::Edit),
            MilestoneOp::Pose { .. } => Some(KoboTool::Pose),
            MilestoneOp::Upscale { .. } => Some(KoboTool::Upscale),
        }
    }

    pub(crate) fn kobo_timeline_scrub(
        &mut self,
        node_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = if let Some(ref mut tl) = self.kobo.timeline {
            let stepped = tl.scrub_to(node_id).map(|n| {
                (
                    n.id.clone(),
                    n.op.short_label(),
                    if n.op.is_erase_op() {
                        None
                    } else {
                        n.op.prompt_text().map(str::to_string)
                    },
                    Self::kobo_tool_for_milestone_op(&n.op),
                    PathBuf::from(&n.output_path),
                    n.parent_id.clone(),
                )
            });
            stepped.map(|(nid, label, prompt_opt, op_tool, p, parent_id)| {
                // Origin never locks into a read-only Milestone Panel; only non-origin historic
                // steps open Milestone Panel on left-click (newest tips stay Action Panel only!).
                let is_hist_editable = tl.is_historic(&nid) && parent_id.is_some();
                let parent_p = parent_id
                    .as_deref()
                    .and_then(|pid| tl.node(pid))
                    .map(|pn| PathBuf::from(&pn.output_path))
                    .filter(|pp| pp.is_file());
                (nid, label, prompt_opt, op_tool, p, parent_p, is_hist_editable)
            })
        } else {
            None
        };
        if let Some((nid, label, prompt_opt, op_tool, path, before, is_hist_editable)) = target {
            self.kobo.inspected_milestone_id = if is_hist_editable { Some(nid) } else { None };
            self.kobo.milestone_panel_active = is_hist_editable;
            if is_hist_editable {
                self.kobo
                    .milestone_prompt_input
                    .update(cx, |ed, cx| ed.set_value(prompt_opt.unwrap_or_default(), window, cx));
                if let Some(t) = op_tool {
                    self.sync_model_bar_for_kobo_tool(t);
                }
            }
            self.persist_kobo_timeline();
            if path.is_file() {
                self.kobo_swap_canvas_image(path, before, true, cx);
            }
            self.status_text = SharedString::from(if is_hist_editable {
                format!("Historic pass: {label}")
            } else {
                format!("Active image: {label}")
            });
            cx.notify();
        }
    }

    /// Explicitly opens the Milestone Inspector Panel for ANY non-origin milestone (including
    /// the current Tip via right-click → `Edit Milestone`), populating `milestone_prompt_input`
    /// with its exact prompt and syncing the top bar to its role so overrides are live and visible.
    pub(crate) fn kobo_timeline_open_milestone_editor(
        &mut self,
        node_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let info = self.kobo.timeline.as_ref().and_then(|tl| {
            let n = tl.node(node_id)?;
            if n.parent_id.is_none() {
                return None;
            }
            let prompt_opt = if n.op.is_erase_op() {
                None
            } else {
                n.op.prompt_text().map(str::to_string)
            };
            Some((
                n.id.clone(),
                n.op.short_label(),
                prompt_opt,
                Self::kobo_tool_for_milestone_op(&n.op),
            ))
        });
        if let Some((nid, label, prompt_opt, op_tool)) = info {
            self.kobo_timeline_scrub(&nid, window, cx);
            self.kobo.inspected_milestone_id = Some(nid);
            self.kobo.milestone_panel_active = true;
            self.kobo
                .milestone_prompt_input
                .update(cx, |ed, cx| ed.set_value(prompt_opt.unwrap_or_default(), window, cx));
            if let Some(t) = op_tool {
                self.sync_model_bar_for_kobo_tool(t);
            }
            self.status_text = SharedString::from(format!(
                "Editing {label} — tweak prompt or top-bar overrides, then Replay"
            ));
            cx.notify();
        }
    }

    /// Opens the cursor-anchored context menu for any tile on Kōbō's Milestone Swimlanes.
    pub(crate) fn open_kobo_milestone_context_menu(
        &mut self,
        node_id: String,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.overlays.image_context_menu = None;
        self.overlays.timeline_context_menu = None;
        self.overlays.workspace_context_menu = None;
        self.overlays.kobo_milestone_context_menu = Some(KoboMilestoneContextMenuState {
            node_id,
            position,
        });
        cx.notify();
    }

    pub(crate) fn close_kobo_milestone_context_menu(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlays.kobo_milestone_context_menu.take().is_some() {
            self.focus_after_overlay(window, cx);
            cx.notify();
        }
    }

    /// Scrubs directly to `node_id` and arms the Action Panel (with the Forking banner) so the
    /// next edit creates a brand-new swimlane branch cleanly from that milestone.
    pub(crate) fn kobo_timeline_fork_from(
        &mut self,
        node_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.kobo_timeline_scrub(node_id, window, cx);
        self.kobo.milestone_panel_active = false;
        let label = self
            .kobo
            .timeline
            .as_ref()
            .and_then(|tl| tl.node(node_id).map(|n| n.op.short_label()))
            .unwrap_or("Pass");
        self.status_text = SharedString::from(format!(
            "Forking from {label} — run any tool to create a new branch"
        ));
        cx.notify();
    }

    /// Jumps straight back to the newest tip of the active lineage (exiting Milestone Panel).
    pub(crate) fn kobo_timeline_return_to_tip(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(tip_id) = self.kobo.timeline.as_ref().map(|tl| tl.active_tip_id()) {
            self.kobo_timeline_scrub(&tip_id, window, cx);
        } else {
            self.kobo.inspected_milestone_id = None;
            self.kobo.milestone_panel_active = false;
            cx.notify();
        }
    }

    /// Commits any pending milestone prompt edit (when actively inspecting `node_id` in Milestone
    /// Panel) and marks `node_id` + downstream stale, then immediately launches Replay Downstream
    /// using your live top-bar workflow and parameter overrides.
    pub(crate) fn kobo_timeline_commit_and_replay(
        &mut self,
        node_id: &str,
        cx: &mut Context<Self>,
    ) {
        let editing_this_node = self.kobo.milestone_panel_active
            && self.kobo.inspected_milestone_id.as_deref() == Some(node_id);
        let prompt_dirty = if editing_this_node {
            self.kobo
                .timeline
                .as_ref()
                .and_then(|tl| {
                    let n = tl.node(node_id)?;
                    if n.op.is_erase_op() {
                        return None;
                    }
                    let saved = n.op.prompt_text()?;
                    let cur = self.kobo.milestone_prompt_input.read(cx).value();
                    Some(cur.trim() != saved.trim())
                })
                .unwrap_or(false)
        } else {
            false
        };

        if prompt_dirty {
            self.kobo_timeline_apply_milestone_edit(node_id, false, cx);
        } else {
            if let Some(ref mut tl) = self.kobo.timeline {
                tl.mark_node_and_descendants_stale(node_id);
            }
            self.persist_kobo_timeline();
        }
        self.kobo_timeline_replay_downstream(cx);
    }

    /// Clean single entry point for **Replay Step / Replay → Tip** and **Re-roll Seed & Replay**
    /// on ANY non-origin milestone (Tip or Historic!):
    /// - NEVER touches or wipes `op.prompt` when `reroll_seed == true` (unless the user is
    ///   actively editing that exact node's prompt in Milestone Panel with unsaved edits).
    /// - Marks `node_id` + downstream stale and replays with live top-bar overrides.
    pub(crate) fn kobo_timeline_replay_node(
        &mut self,
        node_id: &str,
        reroll_seed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.comfy.busy {
            self.status_text = SharedString::from(
                "Wait for current ComfyUI job to finish before replaying",
            );
            cx.notify();
            return;
        }
        let editing_this_node = self.kobo.milestone_panel_active
            && self.kobo.inspected_milestone_id.as_deref() == Some(node_id);
        if editing_this_node {
            let prompt_dirty = self
                .kobo
                .timeline
                .as_ref()
                .and_then(|tl| {
                    let n = tl.node(node_id)?;
                    if n.op.is_erase_op() {
                        return None;
                    }
                    let saved = n.op.prompt_text()?;
                    let cur = self.kobo.milestone_prompt_input.read(cx).value();
                    Some(cur.trim() != saved.trim())
                })
                .unwrap_or(false);
            if prompt_dirty {
                self.kobo_timeline_apply_milestone_edit(node_id, reroll_seed, cx);
                self.kobo_timeline_replay_downstream(cx);
                return;
            }
        }
        self.kobo_timeline_scrub(node_id, window, cx);
        if let Some(ref mut tl) = self.kobo.timeline {
            if reroll_seed {
                tl.reroll_node_seed(node_id);
            } else {
                tl.mark_node_and_descendants_stale(node_id);
            }
        }
        self.persist_kobo_timeline();
        self.kobo_timeline_replay_downstream(cx);
    }

    pub(crate) fn kobo_timeline_toggle_suppress(
        &mut self,
        node_id: &str,
        cx: &mut Context<Self>,
    ) {
        let stale_n = self
            .kobo
            .timeline
            .as_mut()
            .map(|tl| tl.toggle_suppress(node_id))
            .unwrap_or(0);
        self.persist_kobo_timeline();
        self.status_text = SharedString::from(if stale_n > 0 {
            format!("Pass toggled — {stale_n} downstream pass(es) marked stale (click Replay when ready)")
        } else {
            "Pass suppression toggled".to_string()
        });
        cx.notify();
    }

    pub(crate) fn kobo_timeline_apply_milestone_edit(
        &mut self,
        node_id: &str,
        reroll_seed: bool,
        cx: &mut Context<Self>,
    ) {
        // STRICT INVARIANT: ONLY read `milestone_prompt_input` when the Milestone Panel is
        // actively open for THIS exact `node_id`! Never clobber a Tip or uninspected milestone's
        // prompt with empty/stale text from `milestone_prompt_input`.
        let editing_this_node = self.kobo.milestone_panel_active
            && self.kobo.inspected_milestone_id.as_deref() == Some(node_id);
        let edited_prompt = if editing_this_node {
            Some(
                self.kobo
                    .milestone_prompt_input
                    .read(cx)
                    .value()
                    .trim()
                    .to_string(),
            )
        } else {
            None
        };
        let next_op = self.kobo.timeline.as_ref().and_then(|tl| {
            let mut op = tl.node(node_id)?.op.clone();
            if let Some(ref ptxt) = edited_prompt
                && op.prompt_text().is_some()
                && !op.is_erase_op()
            {
                op.set_prompt(ptxt.clone());
            }
            if reroll_seed {
                op.set_seed(None);
            }
            Some(op)
        });
        if let Some(op) = next_op {
            let stale_n = self
                .kobo
                .timeline
                .as_mut()
                .map(|tl| tl.update_node_op(node_id, op))
                .unwrap_or(0);
            self.persist_kobo_timeline();
            self.status_text = SharedString::from(format!(
                "Pass updated{} — {stale_n} pass(es) ready to Replay",
                if reroll_seed { " (new seed)" } else { "" }
            ));
            cx.notify();
        }
    }

    pub(crate) fn kobo_timeline_delete(
        &mut self,
        node_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (deleted_path, deleted_op, was_tip, root_id) = self
            .kobo
            .timeline
            .as_ref()
            .map(|tl| {
                let node = tl.nodes.iter().find(|n| n.id == node_id);
                let p = node.map(|n| PathBuf::from(&n.output_path));
                let op = node.map(|n| n.op.clone());
                let is_tip = !tl.is_historic(node_id);
                (p, op, is_tip, Some(tl.root_id.clone()))
            })
            .unwrap_or((None, None, false, None));
        let next_active = self
            .kobo
            .timeline
            .as_mut()
            .and_then(|tl| tl.delete_node(node_id));
        if let Some(nid) = next_active {
            let remaining = self
                .kobo
                .timeline
                .as_ref()
                .map(|tl| tl.nodes.len())
                .unwrap_or(0);
            if remaining <= 1
                && let Some(rid) = root_id.as_deref()
            {
                let _ = self.store.delete_kobo_timeline(rid);
                self.refresh_kobo_timelines_cache();
            } else {
                self.persist_kobo_timeline();
            }
            if let Some(ref del_p) = deleted_path {
                let out_dir = self.config.comfyui.output_dir.clone();
                if del_p.is_file() {
                    let _ = trash_deck_image(&out_dir, del_p);
                }
                self.refresh_deck_items();
                self.hydrate_visible_deck_items(cx);
                self.prune_orphaned_comfy_render_turns(Some(del_p), cx);
            }
            self.kobo_timeline_scrub(&nid, window, cx);
            // Never lose the deleted Tip's prompt, mask, or tool configuration!
            // Save its op on the parent image so the Last Prompt strip surfaces it immediately
            // with 1-click Restore Tool/Mask, Yank, Copy, and Ctrl+↑ recall.
            if let Some(op) = deleted_op {
                if let Some(ptxt) = op.prompt_text() {
                    self.kobo_record_submitted_prompt(op.short_label(), ptxt);
                }
                if was_tip && let Some(cur_p) = self.kobo.path.clone() {
                    self.kobo.last_deleted_tip_op = Some((cur_p, op));
                }
            }
            let prev_label = self
                .kobo
                .timeline
                .as_ref()
                .and_then(|tl| tl.node(&nid).map(|n| n.op.short_label()))
                .unwrap_or("Origin");
            let prev_is_now_tip = self
                .kobo
                .timeline
                .as_ref()
                .is_some_and(|tl| !tl.is_historic(&nid));
            self.status_text = SharedString::from(if was_tip && prev_is_now_tip {
                format!("Tip deleted — {prev_label} is now the latest tip")
            } else if was_tip {
                format!("Branch tip deleted — returned to {prev_label}")
            } else {
                "Pass removed & synced with Gallery/Chat — downstream passes marked stale"
                    .to_string()
            });
            cx.notify();
        }
    }

    /// Explicitly replays all stale non-suppressed milestones along the active lineage in order.
    /// Local 0-VRAM steps (Crop) execute instantaneously; ComfyUI steps queue sequentially using
    /// pinned seeds and updated upstream outputs. Never auto-triggers without user click!
    pub(crate) fn kobo_timeline_replay_downstream(&mut self, cx: &mut Context<Self>) {
        if self.comfy.busy {
            self.status_text = SharedString::from("Wait for current ComfyUI job to finish before replaying");
            cx.notify();
            return;
        }
        let chain = self
            .kobo
            .timeline
            .as_ref()
            .map(|tl| tl.stale_replay_chain())
            .unwrap_or_default();
        if chain.is_empty() {
            self.status_text = SharedString::from("Timeline is already up to date");
            cx.notify();
            return;
        }
        self.kobo.replay_queue = chain.into_iter().map(|n| n.id).collect();
        self.status_text = SharedString::from(format!(
            "Replaying {} stale pass(es)…",
            self.kobo.replay_queue.len()
        ));
        self.kobo_drain_replay_queue(cx);
    }

    pub(crate) fn kobo_drain_replay_queue(&mut self, cx: &mut Context<Self>) {
        while let Some(node_id) = self.kobo.replay_queue.pop_front() {
            let Some((op, input_path)) = self.kobo.timeline.as_ref().and_then(|tl| {
                let n = tl.node(&node_id)?;
                if n.suppressed {
                    return None;
                }
                let inp = PathBuf::from(tl.effective_input_path(&node_id)?);
                Some((n.op.clone(), inp))
            }) else {
                continue;
            };
            if !input_path.is_file() {
                self.status_text = SharedString::from(format!(
                    "Replay halted: upstream image missing ({})",
                    input_path.display()
                ));
                self.kobo.replay_queue.clear();
                cx.notify();
                return;
            }
            match op {
                MilestoneOp::Origin => continue,
                MilestoneOp::Crop { rect } => {
                    let dst = next_non_destructive_sibling_path(&input_path, "crop");
                    match crop_image_to_png(&input_path, rect, &dst) {
                        Ok(_) => {
                            if let Some(ref mut tl) = self.kobo.timeline {
                                tl.mark_replayed(&node_id, dst.to_string_lossy().to_string(), None);
                                tl.scrub_to(&node_id);
                            }
                            self.persist_kobo_timeline();
                            self.refresh_deck_items();
                            self.kobo_swap_canvas_image(dst, Some(input_path), false, cx);
                            // Instant 0-VRAM step done — immediately continue loop to next step!
                            continue;
                        }
                        Err(err) => {
                            self.status_text = SharedString::from(format!("Replay Crop failed: {err}"));
                            self.kobo.replay_queue.clear();
                            cx.notify();
                            return;
                        }
                    }
                }
                MilestoneOp::Finish { recipe } => {
                    let dst = next_non_destructive_sibling_path(&input_path, "finish");
                    match apply_finish_to_file(&input_path, &dst, &recipe) {
                        Ok(_) => {
                            if let Some(ref mut tl) = self.kobo.timeline {
                                tl.mark_replayed(&node_id, dst.to_string_lossy().to_string(), None);
                                tl.scrub_to(&node_id);
                            }
                            self.persist_kobo_timeline();
                            self.refresh_deck_items();
                            self.kobo_swap_canvas_image(dst, Some(input_path), true, cx);
                            continue;
                        }
                        Err(err) => {
                            self.status_text =
                                SharedString::from(format!("Replay Finish failed: {err}"));
                            self.kobo.replay_queue.clear();
                            cx.notify();
                            return;
                        }
                    }
                }
                MilestoneOp::Inpaint {
                    prompt,
                    workflow,
                    seed,
                    strokes,
                    invert,
                    ..
                } => {
                    let is_erase = prompt.trim().is_empty()
                        && !invert
                        && workflow.as_deref().is_some_and(|w| {
                            let low = w.to_ascii_lowercase();
                            low.contains("remove") || low.contains("lama")
                        });
                    // Respect live top-bar / erase-engine workflow overrides on Replay!
                    let live_wf = if is_erase {
                        self.kobo_effective_erase_workflow_stem().or(workflow)
                    } else {
                        self.active_comfy_inpaint_workflow_stem().or(workflow)
                    };
                    let nonce = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_nanos())
                        .unwrap_or(0);
                    let tmp_work_img = std::env::temp_dir()
                        .join(format!("jinrai-kobo-replay-inpaint-crop-{nonce}.png"));
                    let tmp_work_mask = std::env::temp_dir()
                        .join(format!("jinrai-kobo-replay-inpaint-mask-{nonce}.png"));
                    let tmp_full_mask = std::env::temp_dir()
                        .join(format!("jinrai-kobo-replay-inpaint-full-{nonce}.png"));
                    let Ok((_, _, plan)) = prepare_inpaint_crop_and_mask(
                        &input_path,
                        &strokes,
                        invert,
                        &tmp_work_img,
                        &tmp_work_mask,
                        &tmp_full_mask,
                    ) else {
                        self.status_text =
                            SharedString::from("Replay Inpaint failed to prepare mask");
                        self.kobo.replay_queue.clear();
                        cx.notify();
                        return;
                    };
                    self.kobo.active_replay_node_id = Some(node_id);
                    self.kobo.next_dispatch_seed = seed;
                    self.inpaint_image_in_comfy(
                        tmp_work_img.clone(),
                        tmp_work_mask.clone(),
                        prompt,
                        live_wf,
                        false,
                        input_path,
                        Some(plan),
                        vec![tmp_work_img, tmp_work_mask, tmp_full_mask],
                        cx,
                    );
                    return;
                }
                MilestoneOp::Outpaint {
                    prompt,
                    workflow,
                    seed,
                    pad,
                    ..
                } => {
                    let live_wf = self.active_comfy_outpaint_workflow_stem().or(workflow);
                    let nonce = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_nanos())
                        .unwrap_or(0);
                    let tmp_canvas = std::env::temp_dir()
                        .join(format!("jinrai-kobo-replay-outpaint-img-{nonce}.png"));
                    let tmp_mask = std::env::temp_dir()
                        .join(format!("jinrai-kobo-replay-outpaint-mask-{nonce}.png"));
                    let Ok((_, _, plan)) = build_outpaint_canvas_and_mask_with_plan(
                        &input_path,
                        pad,
                        12,
                        &tmp_canvas,
                        &tmp_mask,
                    ) else {
                        self.status_text =
                            SharedString::from("Replay Outpaint failed to prepare canvas");
                        self.kobo.replay_queue.clear();
                        cx.notify();
                        return;
                    };
                    self.kobo.active_replay_node_id = Some(node_id);
                    self.kobo.next_dispatch_seed = seed;
                    self.inpaint_image_in_comfy(
                        tmp_canvas.clone(),
                        tmp_mask.clone(),
                        prompt,
                        live_wf,
                        true,
                        input_path,
                        Some(plan),
                        vec![tmp_canvas, tmp_mask],
                        cx,
                    );
                    return;
                }
                MilestoneOp::Cutout {
                    workflow,
                    region,
                    full_frame,
                } => {
                    let live_wf = self.active_comfy_cutout_workflow_stem().or(workflow);
                    self.kobo.active_replay_node_id = Some(node_id);
                    if let Some(rect) = region {
                        let mode = if full_frame {
                            CutoutOutputMode::FullFrame
                        } else {
                            CutoutOutputMode::Trimmed
                        };
                        self.kobo_cutout_run_region(input_path, rect, mode, live_wf, cx);
                    } else {
                        self.cutout_image_in_comfy(input_path, live_wf, cx);
                    }
                    return;
                }
                MilestoneOp::Edit {
                    prompt,
                    workflow,
                    seed,
                    extra_refs,
                    ..
                } => {
                    let live_wf = self.active_comfy_edit_workflow_stem().or(workflow);
                    self.kobo.active_replay_node_id = Some(node_id);
                    self.kobo.next_dispatch_seed = seed;
                    self.comfy.editing_source_image = None;
                    self.comfy.editing_extra_images = extra_refs
                        .into_iter()
                        .map(PathBuf::from)
                        .filter(|p| p.is_file())
                        .collect();
                    // Force batch_override = Some(1) so single-step replay respects live profile
                    // overrides (workflow, steps, cfg, edit_res, negative) without multi-batch burn!
                    self.edit_image_in_comfy(input_path, prompt, live_wf, None, Some(1), cx);
                    return;
                }
                MilestoneOp::Pose {
                    prompt,
                    workflow,
                    seed,
                    refs,
                    ..
                } => {
                    let live_wf = self.active_comfy_pose_workflow_stem().or(workflow);
                    self.kobo.active_replay_node_id = Some(node_id);
                    let mut all_refs = vec![input_path];
                    for r in refs {
                        let pb = PathBuf::from(r);
                        if pb.is_file() && !all_refs.contains(&pb) {
                            all_refs.push(pb);
                        }
                    }
                    let ov = RenderOverrides {
                        workflow: live_wf,
                        seed,
                        batch_count: Some(1),
                        ..RenderOverrides::default()
                    };
                    self.pose_image_in_comfy(all_refs, prompt, ov, cx);
                    return;
                }
                MilestoneOp::Upscale {
                    workflow,
                    scale_factor,
                } => {
                    let live_wf = self.active_comfy_upscale_workflow_stem().or(workflow);
                    let live_scale = live_wf
                        .as_deref()
                        .and_then(|wf| self.config.comfyui.profile_for(wf).scale_factor)
                        .map(|v| v as f64)
                        .or(scale_factor);
                    self.kobo.active_replay_node_id = Some(node_id);
                    self.upscale_image_in_comfy(input_path, live_wf, live_scale, cx);
                    return;
                }
            }
        }
        if let Some(ref tl) = self.kobo.timeline {
            let cur = tl.active_node_id.clone();
            if !tl.is_historic(&cur) {
                self.kobo.inspected_milestone_id = None;
                self.kobo.milestone_panel_active = false;
            }
        }
        self.refresh_deck_items();
        self.status_text = SharedString::from("Replay complete — updated through latest tip");
        cx.notify();
    }

    // -------------------------------------------------------------------------
    // Region / Subject Box BiRefNet Cutout (drag box -> auto-run BiRefNet!)
    // -------------------------------------------------------------------------

    pub(crate) fn kobo_cutout_pointer_down(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        self.kobo.cutout_drag = Some((pos, pos));
        cx.notify();
    }

    pub(crate) fn kobo_cutout_pointer_move(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some((start, _)) = self.kobo.cutout_drag {
            self.kobo.cutout_drag = Some((start, pos));
            cx.notify();
        }
    }

    pub(crate) fn kobo_cutout_pointer_up(&mut self, cx: &mut Context<Self>) {
        let Some((start, end)) = self.kobo.cutout_drag.take() else {
            return;
        };
        let Some(src_path) = self.kobo.path.clone() else {
            cx.notify();
            return;
        };
        let Some((nw, nh)) = self
            .kobo
            .natural_size
            .or_else(|| jinrai_core::thumbs::read_image_dimensions(&src_path))
        else {
            cx.notify();
            return;
        };
        let Some((ax, ay)) = Self::kobo_screen_to_image_px(&self.kobo, start) else {
            cx.notify();
            return;
        };
        let Some((bx, by)) = Self::kobo_screen_to_image_px(&self.kobo, end) else {
            cx.notify();
            return;
        };
        let x0 = (ax.min(bx).floor() as u32).min(nw.saturating_sub(1));
        let y0 = (ay.min(by).floor() as u32).min(nh.saturating_sub(1));
        let x1 = (ax.max(bx).ceil() as u32).min(nw);
        let y1 = (ay.max(by).ceil() as u32).min(nh);
        let rw = x1.saturating_sub(x0);
        let rh = y1.saturating_sub(y0);
        if rw < 12 || rh < 12 {
            // Tiny accidental click — don't fire BiRefNet unexpectedly
            cx.notify();
            return;
        }
        let rect = CropRectPx {
            x: x0,
            y: y0,
            width: rw,
            height: rh,
        };
        let mode = self.kobo.cutout_output_mode;
        let wf_ov = self.kobo.workflow_override.clone();
        self.kobo_cutout_run_region(src_path, rect, mode, wf_ov, cx);
    }

    pub(crate) fn kobo_cutout_run_region(
        &mut self,
        src_path: PathBuf,
        rect: CropRectPx,
        mode: CutoutOutputMode,
        workflow_override: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let Some((nw, nh)) = jinrai_core::thumbs::read_image_dimensions(&src_path) else {
            self.status_text = SharedString::from("Cannot read image dimensions for region cutout");
            cx.notify();
            return;
        };
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp_crop = std::env::temp_dir().join(format!("jinrai-kobo-cutout-box-{nonce}.png"));
        let wf_stem = workflow_override
            .clone()
            .or_else(|| self.active_comfy_cutout_workflow_stem());
        self.kobo.prep_busy = true;
        self.status_text = SharedString::from("Preparing cutout region…");
        cx.notify();
        let src_clone = src_path.clone();
        let tmp_clone = tmp_crop.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { crop_image_to_png(&src_clone, rect, &tmp_clone) })
                .await;
            let _ = cx.update(|cx| {
                if let Some(app) = this.upgrade() {
                    app.update(cx, |app, cx| {
                        app.kobo.prep_busy = false;
                        match res {
                            Ok((cw, ch)) => {
                                let placement = CutoutPlacementPlan {
                                    orig_w: nw,
                                    orig_h: nh,
                                    crop_x: rect.x,
                                    crop_y: rect.y,
                                    crop_w: cw,
                                    crop_h: ch,
                                    mode,
                                };
                                app.kobo.staged_milestone_op = Some(MilestoneOp::Cutout {
                                    workflow: wf_stem,
                                    region: Some(rect),
                                    full_frame: mode == CutoutOutputMode::FullFrame,
                                });
                                app.cutout_region_in_comfy(
                                    tmp_crop.clone(),
                                    src_path,
                                    workflow_override,
                                    Some(placement),
                                    vec![tmp_crop],
                                    cx,
                                );
                            }
                            Err(err) => {
                                app.status_text = SharedString::from(format!(
                                    "Region cutout prep failed: {err}"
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

    // -------------------------------------------------------------------------
    // Geometry & Zoom / Pan
    // -------------------------------------------------------------------------

    pub(crate) fn parse_aspect_pair(s: &str) -> Option<(f32, f32)> {
        let (a, b) = s.trim().split_once(':')?;
        let aw: f32 = a.trim().parse().ok()?;
        let ah: f32 = b.trim().parse().ok()?;
        if aw > 0.0 && ah > 0.0 {
            Some((aw, ah))
        } else {
            None
        }
    }

    pub(crate) fn match_static_aspect_label(s: &str) -> Option<&'static str> {
        match s.trim() {
            "16:9" => Some("16:9"),
            "4:3" => Some("4:3"),
            "1:1" => Some("1:1"),
            "3:2" => Some("3:2"),
            "9:16" => Some("9:16"),
            "3:4" => Some("3:4"),
            "2:3" => Some("2:3"),
            _ => None,
        }
    }

    pub(crate) fn fit_crop_rect_to_aspect(
        natural: Option<(u32, u32)>,
        aspect: (f32, f32),
    ) -> (f32, f32, f32, f32) {
        let (nw, nh) = natural.unwrap_or((1024, 1024));
        let img_ar = (nw.max(1) as f32) / (nh.max(1) as f32);
        let tgt_ar = (aspect.0 / aspect.1).max(0.05);
        let (rw, rh) = if tgt_ar >= img_ar {
            let w = 1.0_f32;
            let h = (w * img_ar / tgt_ar).min(1.0);
            (w, h)
        } else {
            let h = 1.0_f32;
            let w = (h * tgt_ar / img_ar).min(1.0);
            (w, h)
        };
        let x0 = (1.0 - rw) * 0.5;
        let y0 = (1.0 - rh) * 0.5;
        (x0, y0, x0 + rw, y0 + rh)
    }

    /// Computes the displayed `(left, top, width, height)` of the source image inside the stage.
    /// In Outpaint mode:
    /// - During a drag, returns `(drag.img_left, drag.img_top, nw * drag.view_scale, nh * drag.view_scale)`
    ///   directly so the dragged border is $C^0$-welded to the cursor inside the stage and glides
    ///   smoothly without runaway when expanding at/past the stage edge.
    /// - When idle, frames the image with generous desktop pasteboard (`~16%` per side when empty,
    ///   or `28px` margin around the expanded frame matching the edge-expand zone so mouse-up never jumps).
    pub(crate) fn kobo_image_disp_rect(kobo: &KoboState) -> (f32, f32, f32, f32) {
        let bounds = kobo.stage_bounds.get();
        let sw: f32 = bounds.size.width.into();
        let sh: f32 = bounds.size.height.into();
        let stage = (
            if sw > 20.0 { sw } else { 960.0 },
            if sh > 20.0 { sh } else { 640.0 },
        );
        let (nw, nh) = kobo.natural_size.unwrap_or((1024, 1024));
        if kobo.tool == KoboTool::Outpaint {
            let pad = kobo.outpaint_pad;
            if let Some(drag) = kobo.outpaint_drag {
                let sc = drag.view_scale.max(0.02);
                let dw = (nw as f32) * sc;
                let dh = (nh as f32) * sc;
                return (drag.img_left, drag.img_top, dw, dh);
            }
            let (tw, th) = pad.total_size(nw, nh);
            let (avail_w, avail_h) = if pad.is_empty() {
                let mx = (stage.0 * 0.16).clamp(64.0, 160.0);
                let my = (stage.1 * 0.16).clamp(56.0, 128.0);
                ((stage.0 - mx * 2.0).max(160.0), (stage.1 - my * 2.0).max(140.0))
            } else {
                // Exact 28px edge margin matches `OUTPAINT_EDGE_MARGIN` so releasing after
                // edge-expansion produces zero visual snap!
                ((stage.0 - 56.0).max(160.0), (stage.1 - 56.0).max(140.0))
            };
            let fit_total = Self::lightbox_fit_size(
                avail_w,
                avail_h,
                Some((tw.max(nw), th.max(nh))),
            );
            let sx = fit_total.0 / (tw.max(1) as f32);
            let sy = fit_total.1 / (th.max(1) as f32);
            let sc = sx.min(sy) * kobo.zoom;
            let dw = (nw as f32) * sc;
            let dh = (nh as f32) * sc;
            let pl = (pad.left as f32) * sc;
            let pr = (pad.right as f32) * sc;
            let pt = (pad.top as f32) * sc;
            let pb = (pad.bottom as f32) * sc;
            let total_w = dw + pl + pr;
            let total_h = dh + pt + pb;
            let left = (stage.0 - total_w) * 0.5 + pl + kobo.pan.0;
            let top = (stage.1 - total_h) * 0.5 + pt + kobo.pan.1;
            return (left, top, dw, dh);
        }
        let eff_stage_w = (stage.0 - 24.0).max(120.0);
        let eff_stage_h = (stage.1 - 24.0).max(120.0);
        let fit = Self::lightbox_fit_size(eff_stage_w, eff_stage_h, kobo.natural_size);
        let disp_w = fit.0 * kobo.zoom;
        let disp_h = fit.1 * kobo.zoom;
        let pan = Self::lightbox_clamp_pan(kobo.pan, fit, stage, kobo.zoom);
        let left = (stage.0 - disp_w) * 0.5 + pan.0;
        let top = (stage.1 - disp_h) * 0.5 + pan.1;
        (left, top, disp_w, disp_h)
    }

    /// Converts a window pointer coordinate to source-image pixels ONLY when the pointer lies
    /// inside both the canvas stage viewport AND the displayed image bounds (returns `None` when
    /// hovering margins, tool rails, ribbons, or inspector so the brush ring hides immediately).
    pub(crate) fn kobo_screen_to_image_px_if_inside(
        kobo: &KoboState,
        pos: Point<Pixels>,
    ) -> Option<(f32, f32)> {
        let (nw, nh) = kobo.natural_size?;
        let bounds = kobo.stage_bounds.get();
        let ox: f32 = bounds.origin.x.into();
        let oy: f32 = bounds.origin.y.into();
        let sw: f32 = bounds.size.width.into();
        let sh: f32 = bounds.size.height.into();
        if sw <= 1.0 || sh <= 1.0 {
            return None;
        }
        let lx: f32 = f32::from(pos.x) - ox;
        let ly: f32 = f32::from(pos.y) - oy;
        if lx < 0.0 || ly < 0.0 || lx > sw || ly > sh {
            return None;
        }
        let (left, top, dw, dh) = Self::kobo_image_disp_rect(kobo);
        if dw <= 1.0 || dh <= 1.0 {
            return None;
        }
        if lx < left || lx > left + dw || ly < top || ly > top + dh {
            return None;
        }
        let u = (lx - left) / dw;
        let v = (ly - top) / dh;
        Some((u * nw as f32, v * nh as f32))
    }

    pub(crate) fn kobo_screen_to_image_px(
        kobo: &KoboState,
        pos: Point<Pixels>,
    ) -> Option<(f32, f32)> {
        let (nw, nh) = kobo.natural_size?;
        let bounds = kobo.stage_bounds.get();
        let ox: f32 = bounds.origin.x.into();
        let oy: f32 = bounds.origin.y.into();
        let lx: f32 = f32::from(pos.x) - ox;
        let ly: f32 = f32::from(pos.y) - oy;
        let (left, top, dw, dh) = Self::kobo_image_disp_rect(kobo);
        if dw <= 1.0 || dh <= 1.0 {
            return None;
        }
        let u = ((lx - left) / dw).clamp(0.0, 1.0);
        let v = ((ly - top) / dh).clamp(0.0, 1.0);
        Some((u * nw as f32, v * nh as f32))
    }

    pub(crate) fn kobo_zoom_at(
        &mut self,
        factor: f32,
        cursor: Option<Point<Pixels>>,
        cx: &mut Context<Self>,
    ) {
        let old_zoom = self.kobo.zoom;
        let min_zoom = if self.kobo.tool == KoboTool::Outpaint {
            0.25
        } else {
            1.0
        };
        let new_zoom = (old_zoom * factor).clamp(min_zoom, 8.0);
        if (new_zoom - old_zoom).abs() < 0.0005 {
            return;
        }
        let bounds = self.kobo.stage_bounds.get();
        let sw: f32 = bounds.size.width.into();
        let sh: f32 = bounds.size.height.into();
        let stage = (
            if sw > 20.0 { sw } else { 960.0 },
            if sh > 20.0 { sh } else { 640.0 },
        );
        let fit = Self::lightbox_fit_size(stage.0, stage.1, self.kobo.natural_size);
        let next_pan = if new_zoom <= 1.001 {
            (0.0, 0.0)
        } else if let Some(cur) = cursor
            && sw > 20.0
            && sh > 20.0
        {
            let ox: f32 = bounds.origin.x.into();
            let oy: f32 = bounds.origin.y.into();
            let rel_x = f32::from(cur.x) - ox - stage.0 * 0.5;
            let rel_y = f32::from(cur.y) - oy - stage.1 * 0.5;
            let ratio = new_zoom / old_zoom;
            let px_n = rel_x - (rel_x - self.kobo.pan.0) * ratio;
            let py_n = rel_y - (rel_y - self.kobo.pan.1) * ratio;
            Self::lightbox_clamp_pan((px_n, py_n), fit, stage, new_zoom)
        } else {
            let ratio = new_zoom / old_zoom;
            Self::lightbox_clamp_pan(
                (self.kobo.pan.0 * ratio, self.kobo.pan.1 * ratio),
                fit,
                stage,
                new_zoom,
            )
        };
        self.kobo.zoom = new_zoom;
        self.kobo.pan = next_pan;
        cx.notify();
    }

    pub(crate) fn kobo_reset_fit(&mut self, cx: &mut Context<Self>) {
        self.kobo.zoom = 1.0;
        self.kobo.pan = (0.0, 0.0);
        self.kobo.drag = None;
        cx.notify();
    }

    pub(crate) fn kobo_toggle_double_click_zoom(
        &mut self,
        cursor: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        if self.kobo.zoom > 1.05 {
            self.kobo_reset_fit(cx);
        } else {
            self.kobo_zoom_at(2.0, Some(cursor), cx);
        }
    }

    pub(crate) fn kobo_start_drag(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        if self.kobo.zoom <= 1.001 && self.kobo.tool != KoboTool::Outpaint {
            return;
        }
        self.kobo.drag = Some((pos, self.kobo.pan.0, self.kobo.pan.1));
        cx.notify();
    }

    pub(crate) fn kobo_drag_move(&mut self, ev: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some((start, sx, sy)) = self.kobo.drag else {
            return;
        };
        let dx: f32 = (ev.position.x - start.x).into();
        let dy: f32 = (ev.position.y - start.y).into();
        let bounds = self.kobo.stage_bounds.get();
        let sw: f32 = bounds.size.width.into();
        let sh: f32 = bounds.size.height.into();
        let stage = (
            if sw > 20.0 { sw } else { 960.0 },
            if sh > 20.0 { sh } else { 640.0 },
        );
        let fit = Self::lightbox_fit_size(stage.0, stage.1, self.kobo.natural_size);
        self.kobo.pan = Self::lightbox_clamp_pan((sx + dx, sy + dy), fit, stage, self.kobo.zoom);
        cx.notify();
    }

    pub(crate) fn kobo_end_drag(&mut self, cx: &mut Context<Self>) {
        let mut changed = false;
        let mut resized = false;
        if self.kobo.drag.take().is_some() {
            changed = true;
        }
        if self.kobo.active_resize.take().is_some() {
            changed = true;
            resized = true;
        }
        if resized {
            self.persist_config();
        }
        if changed {
            cx.notify();
        }
    }

    /// Maximum height available for the Prompt or Milestone prompt textarea above the Gallery
    /// so resizing a prompt bar can NEVER expand underneath or crush the Gallery section.
    pub(crate) fn kobo_max_upper_textarea_height(&self, current_textarea_h: f32, min_h: f32, cap_h: f32) -> f32 {
        let dock_h: f32 = self.kobo.inspector_bounds.get().size.height.into();
        if dock_h <= 180.0 {
            return cap_h;
        }
        let gallery_reserved = match self.kobo.gallery_height {
            Some(gh) => gh + 6.0,
            None => 140.0 + 6.0,
        };
        let upper_avail = (dock_h - gallery_reserved).max(min_h + 72.0);
        let upper_content_h: f32 = self.kobo.upper_content_bounds.get().size.height.into();
        let other_upper_h = if upper_content_h > current_textarea_h {
            (upper_content_h - current_textarea_h).max(84.0)
        } else {
            96.0
        };
        (upper_avail - other_upper_h).clamp(min_h, cap_h)
    }

    pub(crate) fn kobo_resize_pointer_move(
        &mut self,
        pos: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Some((kind, start_pos, start_val)) = self.kobo.active_resize else {
            return;
        };
        match kind {
            KoboResizeKind::ToolRail => {
                let dx: f32 = (pos.x - start_pos.x).into();
                let raw = (start_val + dx).clamp(40.0, 96.0);
                // Snap cleanly between exact 1-col (40px) and exact 2-col (76px) widths so there
                // is never dead right-side whitespace on the Tool Rail!
                self.kobo.rail_width = if raw >= 62.0 { 76.0 } else { 40.0 };
            }
            KoboResizeKind::Inspector => {
                let dx: f32 = (start_pos.x - pos.x).into();
                self.kobo.inspector_width = (start_val + dx).clamp(240.0, 680.0);
            }
            KoboResizeKind::Prompt => {
                let dy: f32 = (pos.y - start_pos.y).into();
                let max_h = self.kobo_max_upper_textarea_height(self.kobo.prompt_height, 56.0, 520.0);
                self.kobo.prompt_height = (start_val + dy).clamp(56.0, max_h);
            }
            KoboResizeKind::MilestonePrompt => {
                let dy: f32 = (pos.y - start_pos.y).into();
                let max_h = self.kobo_max_upper_textarea_height(
                    self.kobo.milestone_prompt_height,
                    48.0,
                    480.0,
                );
                self.kobo.milestone_prompt_height = (start_val + dy).clamp(48.0, max_h);
            }
            KoboResizeKind::Gallery => {
                let dy: f32 = (start_pos.y - pos.y).into();
                let dock_h: f32 = self.kobo.inspector_bounds.get().size.height.into();
                let max_h = if dock_h > 260.0 {
                    (dock_h - 140.0).max(160.0)
                } else {
                    620.0
                };
                self.kobo.gallery_height = Some((start_val + dy).clamp(96.0, max_h));
            }
        }
        cx.notify();
    }

    // -------------------------------------------------------------------------
    // Mask Brush & Eraser (true composited WYSIWYG overlay)
    // -------------------------------------------------------------------------

    pub(crate) fn rebuild_kobo_mask_preview(&mut self, cx: &mut Context<Self>) {
        if self.kobo.mask_strokes.is_empty() && !self.kobo.mask_invert {
            self.kobo.mask_preview_cache = (0, 0, Vec::new());
            self.kobo.mask_live_surface = None;
            self.set_kobo_mask_preview_image(None, cx);
        } else {
            let (nw, nh) = self.kobo.natural_size.unwrap_or((1024, 1024));
            if let Some(surf) = MaskLiveSurface::from_strokes(
                nw,
                nh,
                &self.kobo.mask_strokes,
                self.kobo.mask_invert,
                1024,
            ) {
                let has_any = surf.has_any_active();
                let (gw, gh) = (surf.width, surf.height);
                let img = has_any
                    .then(|| bgra_to_render_image(gw, gh, surf.bgra.clone()))
                    .flatten();
                self.kobo.mask_live_surface = Some(surf);
                self.set_kobo_mask_preview_image(img, cx);
                self.kobo.mask_last_upload = Some(Instant::now());
                self.kobo.mask_preview_cache = if has_any {
                    (gw, gh, vec![(0, 0, gw as u16, gh as u16)])
                } else {
                    (0, 0, Vec::new())
                };
            } else {
                self.kobo.mask_live_surface = None;
                self.set_kobo_mask_preview_image(None, cx);
                self.kobo.mask_preview_cache = (0, 0, Vec::new());
            }
        }
    }

    pub(crate) fn kobo_mask_toggle_invert(&mut self, cx: &mut Context<Self>) {
        self.kobo.mask_invert = !self.kobo.mask_invert;
        self.rebuild_kobo_mask_preview(cx);
        cx.notify();
    }

    pub(crate) fn kobo_effective_mask_subtract_mode(&self) -> bool {
        self.kobo.is_mask_tool()
            && (self.kobo.mask_brush_mode == MaskBrushMode::Erase || self.prompt.alt_held)
    }

    pub(crate) fn kobo_mask_set_brush_mode(&mut self, mode: MaskBrushMode, cx: &mut Context<Self>) {
        if self.kobo.mask_brush_mode != mode {
            self.kobo.mask_brush_mode = mode;
            cx.notify();
        }
    }

    fn kobo_flush_mask_live_texture(&mut self, cx: &mut Context<Self>) {
        let upload = self.kobo.mask_live_surface.as_ref().map(|surf| {
            let has_any = surf.has_any_active();
            let (gw, gh) = (surf.width, surf.height);
            let img = has_any
                .then(|| bgra_to_render_image(gw, gh, surf.bgra.clone()))
                .flatten();
            (gw, gh, has_any, img)
        });
        if let Some((gw, gh, has_any, img)) = upload {
            self.set_kobo_mask_preview_image(img, cx);
            self.kobo.mask_last_upload = Some(Instant::now());
            self.kobo.mask_preview_cache = if has_any {
                (gw, gh, vec![(0, 0, gw as u16, gh as u16)])
            } else {
                (0, 0, Vec::new())
            };
        }
    }

    pub(crate) fn kobo_mask_pointer_down(
        &mut self,
        pos: Point<Pixels>,
        alt_subtract: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(pt) = Self::kobo_screen_to_image_px(&self.kobo, pos) {
            self.kobo.mask_redo.clear();
            let raw_mode = if alt_subtract {
                MaskBrushMode::Erase
            } else {
                self.kobo.mask_brush_mode
            };
            let effective_mode = if self.kobo.mask_invert && self.kobo.tool == KoboTool::Mask {
                match raw_mode {
                    MaskBrushMode::Paint => MaskBrushMode::Erase,
                    MaskBrushMode::Erase => MaskBrushMode::Paint,
                }
            } else {
                raw_mode
            };
            let radius = self.kobo.brush_radius_px;
            let (nw, nh) = self.kobo.natural_size.unwrap_or((1024, 1024));
            let need_init = self.kobo.mask_live_surface.as_ref().is_none_or(|s| {
                s.src_width != nw || s.src_height != nh || s.invert != self.kobo.mask_invert
            });
            if need_init {
                self.kobo.mask_live_surface = MaskLiveSurface::from_strokes(
                    nw,
                    nh,
                    &self.kobo.mask_strokes,
                    self.kobo.mask_invert,
                    1024,
                );
            }
            self.kobo.mask_strokes.push(MaskStroke {
                mode: effective_mode,
                radius_px: radius,
                points: vec![pt],
            });
            self.kobo.mask_painting = true;
            self.kobo.brush_cursor_img_pos = Some(pt);
            if let Some(ref mut surf) = self.kobo.mask_live_surface {
                surf.stamp_segment(effective_mode, radius, pt, pt);
            }
            self.kobo_flush_mask_live_texture(cx);
            cx.notify();
        }
    }

    pub(crate) fn kobo_mask_pointer_move(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        if self.kobo.mask_painting {
            if let Some(pt) = Self::kobo_screen_to_image_px(&self.kobo, pos) {
                self.kobo.brush_cursor_img_pos = Some(pt);
                let mut seg = None;
                if let Some(last) = self.kobo.mask_strokes.last_mut() {
                    let prev_p = last.points.last().copied();
                    let should_push = prev_p.is_none_or(|(lx, ly)| {
                        let dx = pt.0 - lx;
                        let dy = pt.1 - ly;
                        dx * dx + dy * dy >= 4.0
                    });
                    if should_push {
                        seg = Some((last.mode, last.radius_px, prev_p.unwrap_or(pt)));
                        last.points.push(pt);
                    }
                }
                if let Some((mode, radius, p0)) = seg {
                    let changed = self
                        .kobo
                        .mask_live_surface
                        .as_mut()
                        .is_some_and(|surf| surf.stamp_segment(mode, radius, p0, pt));
                    if changed
                        && self
                            .kobo
                            .mask_last_upload
                            .is_none_or(|t| t.elapsed() >= std::time::Duration::from_millis(16))
                    {
                        self.kobo_flush_mask_live_texture(cx);
                    }
                }
                cx.notify();
            }
            return;
        }
        // Hovering (not actively painting): show brush ring ONLY while cursor is over the image!
        let next_pos = Self::kobo_screen_to_image_px_if_inside(&self.kobo, pos);
        if self.kobo.brush_cursor_img_pos != next_pos {
            self.kobo.brush_cursor_img_pos = next_pos;
            cx.notify();
        }
    }

    pub(crate) fn kobo_mask_pointer_up(&mut self, cx: &mut Context<Self>) {
        if self.kobo.mask_painting {
            self.kobo.mask_painting = false;
            self.kobo_flush_mask_live_texture(cx);
            cx.notify();
        }
    }

    pub(crate) fn kobo_mask_undo(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.kobo.mask_strokes.pop() {
            self.kobo.mask_redo.push(s);
            self.rebuild_kobo_mask_preview(cx);
            cx.notify();
        }
    }

    pub(crate) fn kobo_mask_redo(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.kobo.mask_redo.pop() {
            self.kobo.mask_strokes.push(s);
            self.rebuild_kobo_mask_preview(cx);
            cx.notify();
        }
    }

    pub(crate) fn kobo_mask_clear(&mut self, cx: &mut Context<Self>) {
        self.kobo.mask_strokes.clear();
        self.kobo.mask_redo.clear();
        self.kobo.mask_invert = false;
        self.kobo.mask_preview_cache = (0, 0, Vec::new());
        self.kobo.mask_live_surface = None;
        self.set_kobo_mask_preview_image(None, cx);
        cx.notify();
    }

    pub(crate) fn kobo_mask_set_radius(&mut self, radius_px: f32, cx: &mut Context<Self>) {
        self.kobo.brush_radius_px = radius_px.clamp(6.0, 220.0);
        cx.notify();
    }

    // -------------------------------------------------------------------------
    // Outpaint: Aspect Dropdown + 8-Anchor Inverted-Crop Canvas Controls
    // -------------------------------------------------------------------------

    pub(crate) fn kobo_outpaint_set_aspect_label(&mut self, label: &str, cx: &mut Context<Self>) {
        if label.eq_ignore_ascii_case("free") {
            self.kobo.outpaint_pad = OutpaintPadding::default();
            self.kobo.outpaint_aspect_preset = None;
            cx.notify();
            return;
        }
        if let Some((aw, ah)) = Self::parse_aspect_pair(label)
            && let Some((nw, nh)) = self.kobo.natural_size
        {
            self.kobo.outpaint_pad = compute_outpaint_padding_for_aspect(nw, nh, aw, ah);
            self.kobo.outpaint_aspect_preset = Self::match_static_aspect_label(label);
            cx.notify();
        }
    }

    pub(crate) fn kobo_outpaint_reset(&mut self, cx: &mut Context<Self>) {
        self.kobo.outpaint_pad = OutpaintPadding::default();
        self.kobo.outpaint_aspect_preset = None;
        self.kobo.outpaint_drag = None;
        self.kobo.outpaint_hover_handle = None;
        cx.notify();
    }

    pub(crate) fn kobo_outpaint_nudge_side(
        &mut self,
        side: char,
        delta_px: i32,
        cx: &mut Context<Self>,
    ) {
        let apply = |cur: u32| -> u32 {
            let next = (cur as i32 + delta_px).clamp(0, 2048) as u32;
            ((next as f32 / 8.0).round() as u32) * 8
        };
        match side {
            'L' => self.kobo.outpaint_pad.left = apply(self.kobo.outpaint_pad.left),
            'R' => self.kobo.outpaint_pad.right = apply(self.kobo.outpaint_pad.right),
            'T' => self.kobo.outpaint_pad.top = apply(self.kobo.outpaint_pad.top),
            'B' => self.kobo.outpaint_pad.bottom = apply(self.kobo.outpaint_pad.bottom),
            _ => return,
        }
        self.kobo.outpaint_aspect_preset = None;
        cx.notify();
    }

    pub(crate) fn kobo_outpaint_zero_side(&mut self, side: char, cx: &mut Context<Self>) {
        match side {
            'L' => self.kobo.outpaint_pad.left = 0,
            'R' => self.kobo.outpaint_pad.right = 0,
            'T' => self.kobo.outpaint_pad.top = 0,
            'B' => self.kobo.outpaint_pad.bottom = 0,
            _ => return,
        }
        self.kobo.outpaint_aspect_preset = None;
        cx.notify();
    }

    /// Hit-tests all 8 Outpaint handles (4 corner L-brackets prioritized first, then all 4 full
    /// border lines) with precise desktop mouse tolerances.
    pub(crate) fn kobo_outpaint_hit_test(
        kobo: &KoboState,
        pos: Point<Pixels>,
    ) -> Option<OutpaintDragHandle> {
        let (nw, nh) = kobo.natural_size?;
        let bounds = kobo.stage_bounds.get();
        let ox: f32 = bounds.origin.x.into();
        let oy: f32 = bounds.origin.y.into();
        let sw: f32 = bounds.size.width.into();
        let sh: f32 = bounds.size.height.into();
        if sw <= 1.0 || sh <= 1.0 {
            return None;
        }
        let lx: f32 = f32::from(pos.x) - ox;
        let ly: f32 = f32::from(pos.y) - oy;
        if lx < -16.0 || ly < -16.0 || lx > sw + 16.0 || ly > sh + 16.0 {
            return None;
        }
        let (left, top, dw, dh) = Self::kobo_image_disp_rect(kobo);
        if dw <= 1.0 || dh <= 1.0 {
            return None;
        }
        let sx = dw / (nw.max(1) as f32);
        let sy = dh / (nh.max(1) as f32);
        let pad = kobo.outpaint_pad;
        let ex0 = left - (pad.left as f32) * sx;
        let ex1 = left + dw + (pad.right as f32) * sx;
        let ey0 = top - (pad.top as f32) * sy;
        let ey1 = top + dh + (pad.bottom as f32) * sy;

        let corner_tol = 14.0;
        let edge_tol = 10.0;
        let near_l = (lx - ex0).abs() <= corner_tol;
        let near_r = (lx - ex1).abs() <= corner_tol;
        let near_t = (ly - ey0).abs() <= corner_tol;
        let near_b = (ly - ey1).abs() <= corner_tol;

        if near_l && near_t {
            Some(OutpaintDragHandle::NW)
        } else if near_r && near_t {
            Some(OutpaintDragHandle::NE)
        } else if near_l && near_b {
            Some(OutpaintDragHandle::SW)
        } else if near_r && near_b {
            Some(OutpaintDragHandle::SE)
        } else if (lx - ex0).abs() <= edge_tol && ly >= ey0 - edge_tol && ly <= ey1 + edge_tol {
            Some(OutpaintDragHandle::W)
        } else if (lx - ex1).abs() <= edge_tol && ly >= ey0 - edge_tol && ly <= ey1 + edge_tol {
            Some(OutpaintDragHandle::E)
        } else if (ly - ey0).abs() <= edge_tol && lx >= ex0 - edge_tol && lx <= ex1 + edge_tol {
            Some(OutpaintDragHandle::N)
        } else if (ly - ey1).abs() <= edge_tol && lx >= ex0 - edge_tol && lx <= ex1 + edge_tol {
            Some(OutpaintDragHandle::S)
        } else {
            None
        }
    }

    pub(crate) fn kobo_outpaint_hover_move(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        let hit = Self::kobo_outpaint_hit_test(&self.kobo, pos);
        if self.kobo.outpaint_hover_handle != hit {
            self.kobo.outpaint_hover_handle = hit;
            cx.notify();
        }
    }

    /// Starts an Outpaint edge/corner drag if a handle was hit; returns `false` on empty canvas
    /// so normal desktop pan / double-click zoom works naturally in Outpaint mode.
    pub(crate) fn kobo_outpaint_pointer_down(
        &mut self,
        pos: Point<Pixels>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((nw, nh)) = self.kobo.natural_size else {
            return false;
        };
        let Some(handle) = Self::kobo_outpaint_hit_test(&self.kobo, pos) else {
            return false;
        };
        let bounds = self.kobo.stage_bounds.get();
        let ox: f32 = bounds.origin.x.into();
        let oy: f32 = bounds.origin.y.into();
        let lx: f32 = f32::from(pos.x) - ox;
        let ly: f32 = f32::from(pos.y) - oy;
        let (left, top, dw, dh) = Self::kobo_image_disp_rect(&self.kobo);
        if dw <= 1.0 || dh <= 1.0 {
            return false;
        }
        let view_scale = (dw / (nw.max(1) as f32)).max(0.02);
        let pad = self.kobo.outpaint_pad;
        let ex0 = left - (pad.left as f32) * view_scale;
        let ex1 = left + (nw as f32 + pad.right as f32) * view_scale;
        let ey0 = top - (pad.top as f32) * view_scale;
        let ey1 = top + (nh as f32 + pad.bottom as f32) * view_scale;
        let grab_offset = match handle {
            OutpaintDragHandle::W => (lx - ex0, 0.0),
            OutpaintDragHandle::E => (lx - ex1, 0.0),
            OutpaintDragHandle::N => (0.0, ly - ey0),
            OutpaintDragHandle::S => (0.0, ly - ey1),
            OutpaintDragHandle::NW => (lx - ex0, ly - ey0),
            OutpaintDragHandle::NE => (lx - ex1, ly - ey0),
            OutpaintDragHandle::SW => (lx - ex0, ly - ey1),
            OutpaintDragHandle::SE => (lx - ex1, ly - ey1),
        };
        self.kobo.outpaint_hover_handle = Some(handle);
        self.kobo.outpaint_drag = Some(OutpaintDragState {
            handle,
            grab_offset,
            orig_pad: pad,
            pad_f: (
                pad.left as f32,
                pad.right as f32,
                pad.top as f32,
                pad.bottom as f32,
            ),
            view_scale,
            img_left: left,
            img_top: top,
            last_pos: pos,
            last_modifiers: gpui_kit::Modifiers::default(),
            last_tick: Instant::now(),
        });
        self.kobo.outpaint_aspect_preset = None;
        // Spawn a steady 60 Hz wall-clock ticker that drives smooth edge auto-expansion whenever
        // the pointer is held at or beyond the stage border (including over Top Bar / Tool Rail /
        // Inspector Dock) and exits automatically the instant `outpaint_drag` ends.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                let still_dragging = this
                    .update(cx, |app, cx| {
                        if app.kobo.outpaint_drag.is_some() {
                            app.kobo_outpaint_edge_tick(cx);
                            true
                        } else {
                            false
                        }
                    })
                    .unwrap_or(false);
                if !still_dragging {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
        true
    }

    pub(crate) fn kobo_outpaint_pointer_move(
        &mut self,
        pos: Point<Pixels>,
        modifiers: gpui_kit::Modifiers,
        cx: &mut Context<Self>,
    ) {
        if let Some(drag) = self.kobo.outpaint_drag.as_mut() {
            drag.last_pos = pos;
            drag.last_modifiers = modifiers;
        } else {
            return;
        }
        self.kobo_outpaint_apply_step(false, cx);
    }

    /// Wall-clock `16 ms` tick driving smooth edge expansion when the cursor is held in or beyond
    /// the stage edge zone (even if the cursor stops moving over the Top Bar, Tool Rail, or Dock).
    pub(crate) fn kobo_outpaint_edge_tick(&mut self, cx: &mut Context<Self>) {
        if self.kobo.outpaint_drag.is_none() {
            return;
        }
        self.kobo_outpaint_apply_step(true, cx);
    }

    /// Unified Outpaint drag step:
    /// - Inside `[EDGE_MARGIN, sw - EDGE_MARGIN] × [EDGE_MARGIN, sh - EDGE_MARGIN]`: exact 1:1
    ///   cursor-welded tracking (`img_left`, `img_top`, `view_scale` stay 100% stationary!).
    /// - At or past `EDGE_MARGIN` (even if the cursor fast-flicked into the Top Bar, Tool Rail, or
    ///   Inspector Dock): immediately snaps the border to the edge margin so it never stalls behind
    ///   a fast flick, then integrates bounded wall-clock `dt` expansion (`160..680 img_px/s`) while
    ///   re-solving `(view_scale, img_left, img_top)` with $C^0$ continuity so pulling back onto the
    ///   canvas immediately resumes 1:1 fine control with zero jump and zero 1000-Hz runaway!
    fn kobo_outpaint_apply_step(&mut self, from_timer: bool, cx: &mut Context<Self>) {
        let Some(mut drag) = self.kobo.outpaint_drag else {
            return;
        };
        let Some((nw, nh)) = self.kobo.natural_size else {
            return;
        };
        let bounds = self.kobo.stage_bounds.get();
        let ox: f32 = bounds.origin.x.into();
        let oy: f32 = bounds.origin.y.into();
        let sw: f32 = bounds.size.width.into();
        let sh: f32 = bounds.size.height.into();
        if sw <= 40.0 || sh <= 40.0 {
            return;
        }

        const EDGE_MARGIN: f32 = 28.0;
        let nw_f = nw.max(1) as f32;
        let nh_f = nh.max(1) as f32;
        let ar = nw_f / nh_f;
        let sc = drag.view_scale.max(0.02);
        let hx = (f32::from(drag.last_pos.x) - ox) - drag.grab_offset.0;
        let hy = (f32::from(drag.last_pos.y) - oy) - drag.grab_offset.1;
        let modifiers = drag.last_modifiers;
        let symmetric = modifiers.alt;

        let now = Instant::now();
        let raw_dt = now.saturating_duration_since(drag.last_tick).as_secs_f32();
        // Wall-clock `dt` makes 60 Hz trackpads and 1000 Hz gaming mice expand at the EXACT same
        // human-controllable rate when held at/past the edge!
        let dt = raw_dt.min(0.05);

        let depth_w = matches!(
            drag.handle,
            OutpaintDragHandle::W | OutpaintDragHandle::NW | OutpaintDragHandle::SW
        )
        .then(|| (EDGE_MARGIN - hx).max(0.0))
        .unwrap_or(0.0);
        let depth_e = matches!(
            drag.handle,
            OutpaintDragHandle::E | OutpaintDragHandle::NE | OutpaintDragHandle::SE
        )
        .then(|| (hx - (sw - EDGE_MARGIN)).max(0.0))
        .unwrap_or(0.0);
        let depth_n = matches!(
            drag.handle,
            OutpaintDragHandle::N | OutpaintDragHandle::NW | OutpaintDragHandle::NE
        )
        .then(|| (EDGE_MARGIN - hy).max(0.0))
        .unwrap_or(0.0);
        let depth_s = matches!(
            drag.handle,
            OutpaintDragHandle::S | OutpaintDragHandle::SW | OutpaintDragHandle::SE
        )
        .then(|| (hy - (sh - EDGE_MARGIN)).max(0.0))
        .unwrap_or(0.0);

        let pushing_x = depth_w > 0.0 || depth_e > 0.0;
        let pushing_y = depth_n > 0.0 || depth_s > 0.0;

        // If invoked by the 60 Hz timer while pointer is comfortably inside the stage, do nothing.
        if from_timer && !pushing_x && !pushing_y {
            drag.last_tick = now;
            self.kobo.outpaint_drag = Some(drag);
            return;
        }

        let speed_for = |depth: f32| -> f32 { (160.0 + depth * 5.0).clamp(160.0, 680.0) };
        let (mut pl, mut pr, mut pt, mut pb) = drag.pad_f;

        // Horizontal axis
        match drag.handle {
            OutpaintDragHandle::W | OutpaintDragHandle::NW | OutpaintDragHandle::SW => {
                if depth_w > 0.0 {
                    // Instant catch-up to EDGE_MARGIN on fast flick + bounded wall-clock push
                    let catchup = ((drag.img_left - EDGE_MARGIN) / sc).clamp(0.0, 2048.0);
                    if catchup > pl {
                        pl = catchup;
                    }
                    if dt >= 0.004 {
                        pl = (pl + speed_for(depth_w) * dt).clamp(0.0, 2048.0);
                    }
                } else {
                    pl = ((drag.img_left - hx) / sc).clamp(0.0, 2048.0);
                }
                if symmetric {
                    let delta = pl - drag.orig_pad.left as f32;
                    pr = (drag.orig_pad.right as f32 + delta).clamp(0.0, 2048.0);
                }
            }
            OutpaintDragHandle::E | OutpaintDragHandle::NE | OutpaintDragHandle::SE => {
                if depth_e > 0.0 {
                    let catchup = (((sw - EDGE_MARGIN) - (drag.img_left + nw_f * sc)) / sc)
                        .clamp(0.0, 2048.0);
                    if catchup > pr {
                        pr = catchup;
                    }
                    if dt >= 0.004 {
                        pr = (pr + speed_for(depth_e) * dt).clamp(0.0, 2048.0);
                    }
                } else {
                    pr = ((hx - (drag.img_left + nw_f * sc)) / sc).clamp(0.0, 2048.0);
                }
                if symmetric {
                    let delta = pr - drag.orig_pad.right as f32;
                    pl = (drag.orig_pad.left as f32 + delta).clamp(0.0, 2048.0);
                }
            }
            _ => {}
        }

        // Vertical axis
        let is_corner = matches!(
            drag.handle,
            OutpaintDragHandle::NW
                | OutpaintDragHandle::NE
                | OutpaintDragHandle::SW
                | OutpaintDragHandle::SE
        );
        match drag.handle {
            OutpaintDragHandle::N | OutpaintDragHandle::NW | OutpaintDragHandle::NE => {
                if is_corner && modifiers.shift {
                    let dx_pad = match drag.handle {
                        OutpaintDragHandle::NW => pl - drag.orig_pad.left as f32,
                        _ => pr - drag.orig_pad.right as f32,
                    };
                    pt = (drag.orig_pad.top as f32 + dx_pad / ar).clamp(0.0, 2048.0);
                } else if depth_n > 0.0 {
                    let catchup = ((drag.img_top - EDGE_MARGIN) / sc).clamp(0.0, 2048.0);
                    if catchup > pt {
                        pt = catchup;
                    }
                    if dt >= 0.004 {
                        pt = (pt + speed_for(depth_n) * dt).clamp(0.0, 2048.0);
                    }
                } else {
                    pt = ((drag.img_top - hy) / sc).clamp(0.0, 2048.0);
                }
                if symmetric {
                    let delta = pt - drag.orig_pad.top as f32;
                    pb = (drag.orig_pad.bottom as f32 + delta).clamp(0.0, 2048.0);
                }
            }
            OutpaintDragHandle::S | OutpaintDragHandle::SW | OutpaintDragHandle::SE => {
                if is_corner && modifiers.shift {
                    let dx_pad = match drag.handle {
                        OutpaintDragHandle::SW => pl - drag.orig_pad.left as f32,
                        _ => pr - drag.orig_pad.right as f32,
                    };
                    pb = (drag.orig_pad.bottom as f32 + dx_pad / ar).clamp(0.0, 2048.0);
                } else if depth_s > 0.0 {
                    let catchup = (((sh - EDGE_MARGIN) - (drag.img_top + nh_f * sc)) / sc)
                        .clamp(0.0, 2048.0);
                    if catchup > pb {
                        pb = catchup;
                    }
                    if dt >= 0.004 {
                        pb = (pb + speed_for(depth_s) * dt).clamp(0.0, 2048.0);
                    }
                } else {
                    pb = ((hy - (drag.img_top + nh_f * sc)) / sc).clamp(0.0, 2048.0);
                }
                if symmetric {
                    let delta = pb - drag.orig_pad.bottom as f32;
                    pt = (drag.orig_pad.top as f32 + delta).clamp(0.0, 2048.0);
                }
            }
            _ => {}
        }

        drag.pad_f = (pl, pr, pt, pb);
        if dt >= 0.004 || (!pushing_x && !pushing_y) {
            drag.last_tick = now;
        }

        // Re-solve `(view_scale, img_left, img_top)` ONLY when edge expansion is active OR the
        // expanded frame would cross outside `[EDGE_MARGIN, stage - EDGE_MARGIN]`.
        let avail_w = (sw - EDGE_MARGIN * 2.0).max(120.0);
        let avail_h = (sh - EDGE_MARGIN * 2.0).max(120.0);
        let tw = nw_f + pl + pr;
        let th = nh_f + pt + pb;
        let ex0_cur = drag.img_left - pl * sc;
        let ex1_cur = drag.img_left + (nw_f + pr) * sc;
        let ey0_cur = drag.img_top - pt * sc;
        let ey1_cur = drag.img_top + (nh_f + pb) * sc;
        let needs_refit = pushing_x
            || pushing_y
            || ex0_cur < EDGE_MARGIN - 0.5
            || ex1_cur > sw - EDGE_MARGIN + 0.5
            || ey0_cur < EDGE_MARGIN - 0.5
            || ey1_cur > sh - EDGE_MARGIN + 0.5;

        if needs_refit {
            let fit_sc = (avail_w / tw.max(1.0)).min(avail_h / th.max(1.0));
            let new_sc = sc.min(fit_sc).max(0.05);
            drag.view_scale = new_sc;

            // Pin the actively pushed edge cleanly at `EDGE_MARGIN` / `stage - EDGE_MARGIN` so
            // transitioning back inward across the margin is $C^0$ continuous with zero jump!
            if depth_w > 0.0 && !symmetric {
                drag.img_left = EDGE_MARGIN + pl * new_sc;
            } else if depth_e > 0.0 && !symmetric {
                drag.img_left = (sw - EDGE_MARGIN) - (nw_f + pr) * new_sc;
            } else {
                let mut l = drag.img_left;
                let tot_w = tw * new_sc;
                if tot_w >= avail_w - 0.5 || symmetric {
                    l = (sw - tot_w) * 0.5 + pl * new_sc;
                } else {
                    if l - pl * new_sc < EDGE_MARGIN {
                        l = EDGE_MARGIN + pl * new_sc;
                    }
                    if l + (nw_f + pr) * new_sc > sw - EDGE_MARGIN {
                        l = (sw - EDGE_MARGIN) - (nw_f + pr) * new_sc;
                    }
                }
                drag.img_left = l;
            }

            if depth_n > 0.0 && !symmetric {
                drag.img_top = EDGE_MARGIN + pt * new_sc;
            } else if depth_s > 0.0 && !symmetric {
                drag.img_top = (sh - EDGE_MARGIN) - (nh_f + pb) * new_sc;
            } else {
                let mut t = drag.img_top;
                let tot_h = th * new_sc;
                if tot_h >= avail_h - 0.5 || symmetric {
                    t = (sh - tot_h) * 0.5 + pt * new_sc;
                } else {
                    if t - pt * new_sc < EDGE_MARGIN {
                        t = EDGE_MARGIN + pt * new_sc;
                    }
                    if t + (nh_f + pb) * new_sc > sh - EDGE_MARGIN {
                        t = (sh - EDGE_MARGIN) - (nh_f + pb) * new_sc;
                    }
                }
                drag.img_top = t;
            }
        }

        let snap8 = |v: f32| -> u32 {
            let clamped = v.clamp(0.0, 2048.0);
            ((clamped / 8.0).round() as u32) * 8
        };
        let next = OutpaintPadding {
            left: snap8(pl),
            right: snap8(pr),
            top: snap8(pt),
            bottom: snap8(pb),
        };
        let changed = self.kobo.outpaint_pad != next
            || (drag.view_scale - sc).abs() > 1e-4
            || pushing_x
            || pushing_y;
        self.kobo.outpaint_pad = next;
        self.kobo.outpaint_drag = Some(drag);
        if changed {
            cx.notify();
        }
    }

    pub(crate) fn kobo_outpaint_pointer_up(&mut self, cx: &mut Context<Self>) {
        if self.kobo.outpaint_drag.take().is_some() {
            // Reset any residual pan/zoom if we expanded so idle view matches the 28px framing cleanly.
            if !self.kobo.outpaint_pad.is_empty() {
                self.kobo.zoom = 1.0;
                self.kobo.pan = (0.0, 0.0);
            }
            cx.notify();
        }
    }

    // -------------------------------------------------------------------------
    // Local Crop: Desktop Mouse 8-Handle + Marquee + Exact Aspect Lock
    // -------------------------------------------------------------------------

    pub(crate) fn kobo_crop_reset(&mut self, cx: &mut Context<Self>) {
        if let Some(ar) = self.kobo.crop_aspect {
            self.kobo.crop_rect = Self::fit_crop_rect_to_aspect(self.kobo.natural_size, ar);
        } else {
            self.kobo.crop_rect = (0.0, 0.0, 1.0, 1.0);
        }
        self.kobo.crop_drag = None;
        cx.notify();
    }

    pub(crate) fn kobo_crop_set_aspect_label(&mut self, label: &str, cx: &mut Context<Self>) {
        if label.eq_ignore_ascii_case("free") {
            self.kobo.crop_aspect = None;
            cx.notify();
            return;
        }
        if let Some(ar) = Self::parse_aspect_pair(label) {
            self.kobo.crop_aspect = Some(ar);
            self.kobo.crop_rect = Self::fit_crop_rect_to_aspect(self.kobo.natural_size, ar);
            cx.notify();
        }
    }

    pub(crate) fn kobo_crop_flip_aspect(&mut self, cx: &mut Context<Self>) {
        if let Some((aw, ah)) = self.kobo.crop_aspect {
            let flipped = (ah, aw);
            self.kobo.crop_aspect = Some(flipped);
            self.kobo.crop_rect = Self::fit_crop_rect_to_aspect(self.kobo.natural_size, flipped);
        } else {
            let (x0, y0, x1, y1) = self.kobo.crop_rect;
            let cx_c = (x0 + x1) * 0.5;
            let cy_c = (y0 + y1) * 0.5;
            let (nw, nh) = self.kobo.natural_size.unwrap_or((1024, 1024));
            let img_ar = (nw.max(1) as f32) / (nh.max(1) as f32);
            let px_w = (x1 - x0) * (nw.max(1) as f32);
            let px_h = (y1 - y0) * (nh.max(1) as f32);
            let new_rw = (px_h / (nw.max(1) as f32)).min(1.0);
            let new_rh = (px_w / (nh.max(1) as f32)).min(1.0);
            let _ = img_ar;
            let nx0 = (cx_c - new_rw * 0.5).clamp(0.0, (1.0 - new_rw).max(0.0));
            let ny0 = (cy_c - new_rh * 0.5).clamp(0.0, (1.0 - new_rh).max(0.0));
            self.kobo.crop_rect = (
                nx0,
                ny0,
                (nx0 + new_rw).clamp(nx0 + 0.05, 1.0),
                (ny0 + new_rh).clamp(ny0 + 0.05, 1.0),
            );
        }
        cx.notify();
    }

    /// Hit-tests Crop handles with crisp desktop mouse precision:
    /// 4 corner L-brackets (`14px`) -> 4 full border lines (`10px`) -> inside frame (`Move`).
    pub(crate) fn kobo_crop_hit_test(
        kobo: &KoboState,
        pos: Point<Pixels>,
    ) -> Option<CropDragHandle> {
        let bounds = kobo.stage_bounds.get();
        let ox: f32 = bounds.origin.x.into();
        let oy: f32 = bounds.origin.y.into();
        let sw: f32 = bounds.size.width.into();
        let sh: f32 = bounds.size.height.into();
        if sw <= 1.0 || sh <= 1.0 {
            return None;
        }
        let lx: f32 = f32::from(pos.x) - ox;
        let ly: f32 = f32::from(pos.y) - oy;
        if lx < 0.0 || ly < 0.0 || lx > sw || ly > sh {
            return None;
        }
        let (left, top, dw, dh) = Self::kobo_image_disp_rect(kobo);
        if dw <= 1.0 || dh <= 1.0 {
            return None;
        }
        let (x0, y0, x1, y1) = kobo.crop_rect;
        let rx0 = left + x0 * dw;
        let ry0 = top + y0 * dh;
        let rx1 = left + x1 * dw;
        let ry1 = top + y1 * dh;
        let corner_tol = 14.0;
        let edge_tol = 10.0;
        let near_l = (lx - rx0).abs() <= corner_tol;
        let near_r = (lx - rx1).abs() <= corner_tol;
        let near_t = (ly - ry0).abs() <= corner_tol;
        let near_b = (ly - ry1).abs() <= corner_tol;
        if near_l && near_t {
            Some(CropDragHandle::NW)
        } else if near_r && near_t {
            Some(CropDragHandle::NE)
        } else if near_l && near_b {
            Some(CropDragHandle::SW)
        } else if near_r && near_b {
            Some(CropDragHandle::SE)
        } else if (lx - rx0).abs() <= edge_tol && ly >= ry0 - edge_tol && ly <= ry1 + edge_tol {
            Some(CropDragHandle::W)
        } else if (lx - rx1).abs() <= edge_tol && ly >= ry0 - edge_tol && ly <= ry1 + edge_tol {
            Some(CropDragHandle::E)
        } else if (ly - ry0).abs() <= edge_tol && lx >= rx0 - edge_tol && lx <= rx1 + edge_tol {
            Some(CropDragHandle::N)
        } else if (ly - ry1).abs() <= edge_tol && lx >= rx0 - edge_tol && lx <= rx1 + edge_tol {
            Some(CropDragHandle::S)
        } else if lx >= rx0 && lx <= rx1 && ly >= ry0 && ly <= ry1 {
            Some(CropDragHandle::Move)
        } else {
            None
        }
    }

    pub(crate) fn kobo_crop_hover_move(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        let hit = Self::kobo_crop_hit_test(&self.kobo, pos);
        if self.kobo.crop_hover_handle != hit {
            self.kobo.crop_hover_handle = hit;
            cx.notify();
        }
    }

    pub(crate) fn kobo_crop_pointer_down(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        let bounds = self.kobo.stage_bounds.get();
        let ox: f32 = bounds.origin.x.into();
        let oy: f32 = bounds.origin.y.into();
        let lx: f32 = f32::from(pos.x) - ox;
        let ly: f32 = f32::from(pos.y) - oy;
        let (left, top, dw, dh) = Self::kobo_image_disp_rect(&self.kobo);
        if dw <= 1.0 || dh <= 1.0 {
            return;
        }
        if let Some(h) = Self::kobo_crop_hit_test(&self.kobo, pos) {
            self.kobo.crop_hover_handle = Some(h);
            self.kobo.crop_drag = Some(CropDragState {
                handle: h,
                start_pos: pos,
                start_rect: self.kobo.crop_rect,
                anchor_uv: (0.0, 0.0),
            });
            cx.notify();
        } else if lx >= left - 8.0
            && lx <= left + dw + 8.0
            && ly >= top - 8.0
            && ly <= top + dh + 8.0
        {
            // Clicking outside the existing crop frame starts drawing a fresh crop marquee!
            let u = ((lx - left) / dw).clamp(0.0, 1.0);
            let v = ((ly - top) / dh).clamp(0.0, 1.0);
            self.kobo.crop_hover_handle = Some(CropDragHandle::NewMarquee);
            self.kobo.crop_drag = Some(CropDragState {
                handle: CropDragHandle::NewMarquee,
                start_pos: pos,
                start_rect: self.kobo.crop_rect,
                anchor_uv: (u, v),
            });
            cx.notify();
        }
    }

    pub(crate) fn kobo_crop_pointer_move(
        &mut self,
        pos: Point<Pixels>,
        modifiers: gpui_kit::Modifiers,
        cx: &mut Context<Self>,
    ) {
        let Some(drag) = self.kobo.crop_drag else {
            return;
        };
        let bounds = self.kobo.stage_bounds.get();
        let ox: f32 = bounds.origin.x.into();
        let oy: f32 = bounds.origin.y.into();
        let (left, top, dw, dh) = Self::kobo_image_disp_rect(&self.kobo);
        if dw <= 1.0 || dh <= 1.0 {
            return;
        }
        let du = f32::from(pos.x - drag.start_pos.x) / dw;
        let dv = f32::from(pos.y - drag.start_pos.y) / dh;
        let min_span = 0.04_f32;
        let orig = drag.start_rect;
        let (nw, nh) = self.kobo.natural_size.unwrap_or((1024, 1024));
        let img_ar = (nw.max(1) as f32) / (nh.max(1) as f32);

        // Effective normalized aspect ratio (`w_norm / h_norm`):
        // Uses locked `crop_aspect` OR dynamically locks to starting box when holding `Shift`!
        let locked_norm_ar: Option<f32> = if let Some((aw, ah)) = self.kobo.crop_aspect {
            Some(((aw / ah).max(0.05)) / img_ar)
        } else if modifiers.shift && drag.handle != CropDragHandle::Move {
            let ow = (orig.2 - orig.0).max(min_span);
            let oh = (orig.3 - orig.1).max(min_span);
            Some((ow / oh).max(0.05))
        } else {
            None
        };

        let (mut x0, mut y0, mut x1, mut y1) = orig;
        match drag.handle {
            CropDragHandle::Move => {
                let w = orig.2 - orig.0;
                let h = orig.3 - orig.1;
                x0 = (orig.0 + du).clamp(0.0, (1.0 - w).max(0.0));
                y0 = (orig.1 + dv).clamp(0.0, (1.0 - h).max(0.0));
                x1 = x0 + w;
                y1 = y0 + h;
            }
            CropDragHandle::NewMarquee => {
                let (au, av) = drag.anchor_uv;
                let cu = ((f32::from(pos.x) - ox - left) / dw).clamp(0.0, 1.0);
                let cv = ((f32::from(pos.y) - oy - top) / dh).clamp(0.0, 1.0);
                if (cu - au).abs() < 0.008 && (cv - av).abs() < 0.008 {
                    return;
                }
                let sx = if cu >= au { 1.0_f32 } else { -1.0_f32 };
                let sy = if cv >= av { 1.0_f32 } else { -1.0_f32 };
                let mut w = (cu - au).abs().max(min_span);
                let mut h = (cv - av).abs().max(min_span);
                let max_w = if sx > 0.0 { 1.0 - au } else { au }.max(min_span);
                let max_h = if sy > 0.0 { 1.0 - av } else { av }.max(min_span);
                if let Some(nar) = locked_norm_ar {
                    if w / nar > h {
                        h = w / nar;
                    } else {
                        w = h * nar;
                    }
                    if w > max_w {
                        w = max_w;
                        h = w / nar;
                    }
                    if h > max_h {
                        h = max_h;
                        w = h * nar;
                    }
                } else {
                    w = w.min(max_w);
                    h = h.min(max_h);
                }
                let ex = (au + sx * w).clamp(0.0, 1.0);
                let ey = (av + sy * h).clamp(0.0, 1.0);
                x0 = au.min(ex);
                x1 = au.max(ex);
                y0 = av.min(ey);
                y1 = av.max(ey);
            }
            CropDragHandle::W | CropDragHandle::E | CropDragHandle::N | CropDragHandle::S => {
                let sym = modifiers.alt;
                let cx_c = (orig.0 + orig.2) * 0.5;
                let cy_c = (orig.1 + orig.3) * 0.5;
                if let Some(nar) = locked_norm_ar {
                    match drag.handle {
                        CropDragHandle::W | CropDragHandle::E => {
                            let (nx0, nx1) = if sym {
                                let half = if drag.handle == CropDragHandle::W {
                                    (cx_c - (orig.0 + du)).max(min_span * 0.5)
                                } else {
                                    ((orig.2 + du) - cx_c).max(min_span * 0.5)
                                };
                                let max_half = cx_c.min(1.0 - cx_c);
                                let h_clamped = half.min(max_half);
                                (cx_c - h_clamped, cx_c + h_clamped)
                            } else if drag.handle == CropDragHandle::W {
                                ((orig.0 + du).clamp(0.0, orig.2 - min_span), orig.2)
                            } else {
                                (orig.0, (orig.2 + du).clamp(orig.0 + min_span, 1.0))
                            };
                            let mut w = (nx1 - nx0).max(min_span);
                            let mut h = w / nar;
                            let max_h = 2.0 * cy_c.min(1.0 - cy_c);
                            if h > max_h.max(min_span) {
                                h = max_h.max(min_span);
                                w = h * nar;
                            }
                            if sym {
                                x0 = cx_c - w * 0.5;
                                x1 = cx_c + w * 0.5;
                            } else if drag.handle == CropDragHandle::W {
                                x1 = orig.2;
                                x0 = (x1 - w).clamp(0.0, x1 - min_span);
                            } else {
                                x0 = orig.0;
                                x1 = (x0 + w).clamp(x0 + min_span, 1.0);
                            }
                            y0 = (cy_c - h * 0.5).clamp(0.0, 1.0 - h);
                            y1 = (y0 + h).clamp(y0 + min_span, 1.0);
                        }
                        CropDragHandle::N | CropDragHandle::S => {
                            let (ny0, ny1) = if sym {
                                let half = if drag.handle == CropDragHandle::N {
                                    (cy_c - (orig.1 + dv)).max(min_span * 0.5)
                                } else {
                                    ((orig.3 + dv) - cy_c).max(min_span * 0.5)
                                };
                                let max_half = cy_c.min(1.0 - cy_c);
                                let h_clamped = half.min(max_half);
                                (cy_c - h_clamped, cy_c + h_clamped)
                            } else if drag.handle == CropDragHandle::N {
                                ((orig.1 + dv).clamp(0.0, orig.3 - min_span), orig.3)
                            } else {
                                (orig.1, (orig.3 + dv).clamp(orig.1 + min_span, 1.0))
                            };
                            let mut h = (ny1 - ny0).max(min_span);
                            let mut w = h * nar;
                            let max_w = 2.0 * cx_c.min(1.0 - cx_c);
                            if w > max_w.max(min_span) {
                                w = max_w.max(min_span);
                                h = w / nar;
                            }
                            if sym {
                                y0 = cy_c - h * 0.5;
                                y1 = cy_c + h * 0.5;
                            } else if drag.handle == CropDragHandle::N {
                                y1 = orig.3;
                                y0 = (y1 - h).clamp(0.0, y1 - min_span);
                            } else {
                                y0 = orig.1;
                                y1 = (y0 + h).clamp(y0 + min_span, 1.0);
                            }
                            x0 = (cx_c - w * 0.5).clamp(0.0, 1.0 - w);
                            x1 = (x0 + w).clamp(x0 + min_span, 1.0);
                        }
                        _ => {}
                    }
                } else {
                    match drag.handle {
                        CropDragHandle::W => {
                            if sym {
                                let half = (cx_c - (orig.0 + du))
                                    .clamp(min_span * 0.5, cx_c.min(1.0 - cx_c));
                                x0 = cx_c - half;
                                x1 = cx_c + half;
                            } else {
                                x0 = (orig.0 + du).clamp(0.0, orig.2 - min_span);
                            }
                        }
                        CropDragHandle::E => {
                            if sym {
                                let half = ((orig.2 + du) - cx_c)
                                    .clamp(min_span * 0.5, cx_c.min(1.0 - cx_c));
                                x0 = cx_c - half;
                                x1 = cx_c + half;
                            } else {
                                x1 = (orig.2 + du).clamp(orig.0 + min_span, 1.0);
                            }
                        }
                        CropDragHandle::N => {
                            if sym {
                                let half = (cy_c - (orig.1 + dv))
                                    .clamp(min_span * 0.5, cy_c.min(1.0 - cy_c));
                                y0 = cy_c - half;
                                y1 = cy_c + half;
                            } else {
                                y0 = (orig.1 + dv).clamp(0.0, orig.3 - min_span);
                            }
                        }
                        CropDragHandle::S => {
                            if sym {
                                let half = ((orig.3 + dv) - cy_c)
                                    .clamp(min_span * 0.5, cy_c.min(1.0 - cy_c));
                                y0 = cy_c - half;
                                y1 = cy_c + half;
                            } else {
                                y1 = (orig.3 + dv).clamp(orig.1 + min_span, 1.0);
                            }
                        }
                        _ => {}
                    }
                }
            }
            CropDragHandle::NW | CropDragHandle::NE | CropDragHandle::SW | CropDragHandle::SE => {
                let sym = modifiers.alt;
                let (ax, ay) = if sym {
                    ((orig.0 + orig.2) * 0.5, (orig.1 + orig.3) * 0.5)
                } else {
                    match drag.handle {
                        CropDragHandle::NW => (orig.2, orig.3),
                        CropDragHandle::NE => (orig.0, orig.3),
                        CropDragHandle::SW => (orig.2, orig.1),
                        CropDragHandle::SE => (orig.0, orig.1),
                        _ => (orig.0, orig.1),
                    }
                };
                let (mx, my) = match drag.handle {
                    CropDragHandle::NW => (orig.0 + du, orig.1 + dv),
                    CropDragHandle::NE => (orig.2 + du, orig.1 + dv),
                    CropDragHandle::SW => (orig.0 + du, orig.3 + dv),
                    CropDragHandle::SE => (orig.2 + du, orig.3 + dv),
                    _ => (orig.2 + du, orig.3 + dv),
                };
                let sx = match drag.handle {
                    CropDragHandle::NW | CropDragHandle::SW => -1.0_f32,
                    _ => 1.0_f32,
                };
                let sy = match drag.handle {
                    CropDragHandle::NW | CropDragHandle::NE => -1.0_f32,
                    _ => 1.0_f32,
                };
                let mult = if sym { 2.0_f32 } else { 1.0_f32 };
                let max_w = if sym {
                    2.0 * ax.min(1.0 - ax)
                } else if sx < 0.0 {
                    ax
                } else {
                    1.0 - ax
                }
                .max(min_span);
                let max_h = if sym {
                    2.0 * ay.min(1.0 - ay)
                } else if sy < 0.0 {
                    ay
                } else {
                    1.0 - ay
                }
                .max(min_span);
                let mut w = (sx * (mx - ax) * mult).max(min_span);
                let mut h = (sy * (my - ay) * mult).max(min_span);
                if let Some(nar) = locked_norm_ar {
                    // Pick dominant drag axis, then clamp BOTH dimensions together so locked
                    // aspect ratio NEVER distorts at image edges!
                    if (w / nar) >= h {
                        h = w / nar;
                    } else {
                        w = h * nar;
                    }
                    if w > max_w {
                        w = max_w;
                        h = w / nar;
                    }
                    if h > max_h {
                        h = max_h;
                        w = h * nar;
                    }
                } else {
                    w = w.min(max_w);
                    h = h.min(max_h);
                }
                if sym {
                    x0 = (ax - w * 0.5).clamp(0.0, 1.0 - min_span);
                    x1 = (ax + w * 0.5).clamp(x0 + min_span, 1.0);
                    y0 = (ay - h * 0.5).clamp(0.0, 1.0 - min_span);
                    y1 = (ay + h * 0.5).clamp(y0 + min_span, 1.0);
                } else {
                    if sx < 0.0 {
                        x1 = ax;
                        x0 = (ax - w).clamp(0.0, ax - min_span);
                    } else {
                        x0 = ax;
                        x1 = (ax + w).clamp(ax + min_span, 1.0);
                    }
                    if sy < 0.0 {
                        y1 = ay;
                        y0 = (ay - h).clamp(0.0, ay - min_span);
                    } else {
                        y0 = ay;
                        y1 = (ay + h).clamp(ay + min_span, 1.0);
                    }
                }
            }
        }
        self.kobo.crop_rect = (x0, y0, x1, y1);
        cx.notify();
    }

    pub(crate) fn kobo_crop_pointer_up(&mut self, cx: &mut Context<Self>) {
        if self.kobo.crop_drag.take().is_some() {
            cx.notify();
        }
    }

    pub(crate) fn kobo_crop_dimensions_px(&self) -> Option<(u32, u32)> {
        let (nw, nh) = self.kobo.natural_size?;
        let (x0, y0, x1, y1) = self.kobo.crop_rect;
        let cw = (((x1 - x0) * nw as f32).round() as u32).clamp(1, nw);
        let ch = (((y1 - y0) * nh as f32).round() as u32).clamp(1, nh);
        Some((cw, ch))
    }

    pub(crate) fn kobo_commit_crop(
        &mut self,
        follow_up: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(src_path) = self.kobo.path.clone() else {
            return;
        };
        let (x0, y0, x1, y1) = self.kobo.crop_rect;
        let Some((nw, nh)) = self
            .kobo
            .natural_size
            .or_else(|| jinrai_core::thumbs::read_image_dimensions(&src_path))
        else {
            self.status_text = SharedString::from("Cannot determine image dimensions for crop");
            cx.notify();
            return;
        };
        let cx_px = ((x0 * nw as f32).round() as u32).min(nw.saturating_sub(1));
        let cy_px = ((y0 * nh as f32).round() as u32).min(nh.saturating_sub(1));
        let cw_px = (((x1 - x0) * nw as f32).round() as u32).clamp(1, nw - cx_px);
        let ch_px = (((y1 - y0) * nh as f32).round() as u32).clamp(1, nh - cy_px);
        let crop_rect_px = CropRectPx {
            x: cx_px,
            y: cy_px,
            width: cw_px,
            height: ch_px,
        };
        let dst_path = next_non_destructive_sibling_path(&src_path, "crop");
        match crop_image_to_png(&src_path, crop_rect_px, &dst_path) {
            Ok((out_w, out_h)) => {
                let dst_name = dst_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("crop.png")
                    .to_string();
                self.comfy.active_image = Some(dst_path.clone());
                self.refresh_deck_items();
                self.notify_kobo_stage_result_with_milestone(
                    &src_path,
                    dst_path.clone(),
                    None,
                    MilestoneOp::Crop { rect: crop_rect_px },
                    cx,
                );
                self.kobo.crop_rect = (0.05, 0.05, 0.95, 0.95);
                self.status_text = SharedString::from(format!(
                    "Saved crop: {dst_name} ({out_w}×{out_h})"
                ));
                match follow_up {
                    Some("cutout") => {
                        self.set_kobo_tool(KoboTool::Cutout, window, cx);
                        self.cutout_image_in_comfy(dst_path, None, cx);
                    }
                    Some("copy") => {
                        self.copy_image_file_to_clipboard(&dst_path, cx);
                    }
                    Some("edit") => {
                        self.comfy.editing_source_image = Some(dst_path);
                        self.comfy.editing_extra_images.clear();
                        self.set_kobo_tool(KoboTool::Edit, window, cx);
                    }
                    Some("upscale") => {
                        self.upscale_image_in_comfy(dst_path, None, None, cx);
                    }
                    _ => {}
                }
                cx.notify();
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Crop failed: {err}"));
                cx.notify();
            }
        }
    }

    // -------------------------------------------------------------------------
    // In-Place Execution (NEVER leaves Kōbō Mode!)
    // -------------------------------------------------------------------------

    pub(crate) fn kobo_undo_enhanced_prompt(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(prev) = self.kobo.pre_enhance_prompt.take() {
            self.kobo.prompt_input.update(cx, |inp, cx| {
                inp.set_value(prev, window, cx);
            });
            self.status_text = SharedString::from("Kōbō: restored prompt before rewrite");
            cx.notify();
        }
    }

    /// Rewrites Kōbō's current Inspector prompt in-place using the active Vision LLM inspecting
    /// the active canvas image(s) (plus active Skill), preserving the user's original phrasing
    /// for 1-click undo (`kobo_undo_enhanced_prompt`).
    pub(crate) fn kobo_enhance_prompt_with_vision(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.kobo.enhancing_prompt {
            return;
        }
        let Some(src_path) = self.kobo.path.clone() else {
            self.status_text = SharedString::from("Pick or import an image in Kōbō first");
            cx.notify();
            return;
        };
        let tool = self.kobo.tool;
        let mode_hint = match tool {
            KoboTool::Mask => "inpaint",
            KoboTool::Outpaint => "outpaint",
            KoboTool::Pose => "pose",
            KoboTool::Edit => "edit",
            _ => return,
        };
        let draft = self.kobo.prompt_input.read(cx).value().trim().to_string();
        if draft.is_empty() && tool != KoboTool::Outpaint {
            self.status_text = SharedString::from(
                "Type a rough edit or scene idea first, then click Enhance (Wand)",
            );
            cx.notify();
            return;
        }
        let model = self.llm.selected_model.trim().to_string();
        if model.is_empty() {
            self.status_text = SharedString::from("Select an LLM model first to enhance prompts");
            cx.notify();
            return;
        }
        let prov = self.active_llm_provider();
        let api_key = self.active_llm_api_key(&prov);
        let global_online = self.config.providers.global_online;
        if let Err(err) = enforce_global_online_gate(&prov.base_url, global_online, &prov.name) {
            self.status_text = SharedString::from(err.to_string());
            cx.notify();
            return;
        }
        let chat_opts = self.effective_chat_options(&prov);

        let mut img_paths: Vec<String> = Vec::new();
        if tool == KoboTool::Edit {
            for p in self.all_staged_edit_images().into_iter().take(4) {
                if p.is_file() {
                    img_paths.push(p.to_string_lossy().to_string());
                }
            }
        } else if tool == KoboTool::Pose {
            for p in self.comfy.posing_source_images.iter().take(4) {
                if p.is_file() {
                    img_paths.push(p.to_string_lossy().to_string());
                }
            }
        }
        if img_paths.is_empty() && src_path.is_file() {
            img_paths.push(src_path.to_string_lossy().to_string());
        }

        let user_request = if draft.is_empty() {
            "Extend the scene naturally matching the surrounding environment, lighting, perspective, and textures.".to_string()
        } else {
            draft.clone()
        };
        let sys_rewrite =
            build_vision_edit_rewrite_system_prompt(mode_hint, img_paths.len(), false);
        let preferred_skill = match tool {
            KoboTool::Edit | KoboTool::Pose => Some("qwen-image"),
            _ => None,
        };
        let mut msgs: Vec<ChatMessage> = Vec::new();
        if let Some((skill_msg, _)) = build_effective_skill_system_message_for_turn(
            &self.overlays.manual_skills,
            false,
            true,
            false,
            true,
            preferred_skill,
        ) {
            msgs.push(ChatMessage::text("system", skill_msg));
        }
        msgs.push(ChatMessage::text("system", sys_rewrite));
        msgs.push(ChatMessage::with_images("user", user_request, img_paths));

        self.kobo.pre_enhance_prompt = Some(draft);
        self.kobo.enhancing_prompt = true;
        self.status_text = SharedString::from(format!(
            "Kōbō: rewriting prompt with {model} inspecting image…"
        ));
        cx.notify();

        let rt = self.rt.clone();
        let wfs = self.comfy.workflows.clone();
        let win_handle = window.window_handle();
        cx.spawn(async move |this, cx| {
            let model_for_net = model.clone();
            let res = rt
                .spawn(async move {
                    chat_once_provider(
                        &prov,
                        api_key.as_deref(),
                        global_online,
                        model_for_net,
                        msgs,
                        Some(false),
                        chat_opts,
                    )
                    .await
                })
                .await;
            let _ = cx.update_window(win_handle, |_, window, cx| {
                let _ = this.update(cx, |app, cx| {
                    app.kobo.enhancing_prompt = false;
                    match res {
                        Ok(Ok(reply)) => {
                            let rewritten =
                                jinrai_core::extract_rewritten_prompt_text(&reply, &wfs);
                            if rewritten.is_empty() {
                                app.status_text = SharedString::from(
                                    "Kōbō: model returned an empty rewrite",
                                );
                            } else {
                                app.kobo.prompt_input.update(cx, |inp, cx| {
                                    inp.set_value(rewritten, window, cx);
                                });
                                app.status_text = SharedString::from(
                                    "Kōbō: prompt rewritten with Vision LLM (click ↩ to restore original)",
                                );
                            }
                        }
                        Ok(Err(err)) => {
                            app.status_text = SharedString::from(format!(
                                "Kōbō prompt rewrite failed: {err}"
                            ));
                        }
                        Err(err) => {
                            app.status_text = SharedString::from(format!(
                                "Kōbō prompt rewrite task failed: {err}"
                            ));
                        }
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }

    /// Records a submitted Kōbō prompt into the session's recall ring so stopped, failed,
    /// in-flight, or deleted Tips NEVER lose what the user typed.
    pub(crate) fn kobo_record_submitted_prompt(&mut self, op_label: &str, prompt: &str) {
        let trimmed = prompt.trim();
        if trimmed.is_empty() {
            return;
        }
        if self
            .kobo
            .prompt_history
            .last()
            .is_some_and(|(_, prev)| prev == trimmed)
        {
            self.kobo.prompt_history_idx = None;
            return;
        }
        self.kobo
            .prompt_history
            .push((op_label.to_string(), trimmed.to_string()));
        if self.kobo.prompt_history.len() > 50 {
            let excess = self.kobo.prompt_history.len() - 50;
            self.kobo.prompt_history.drain(0..excess);
        }
        self.kobo.prompt_history_idx = None;
    }

    /// Steps backward (`prev = true`, `Ctrl+↑`) or forward (`prev = false`, `Ctrl+↓`) through
    /// previously submitted Kōbō prompts while preserving any unsent draft.
    pub(crate) fn kobo_step_prompt_history(
        &mut self,
        prev: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.kobo.tool_uses_prompt() || self.kobo.prompt_history.is_empty() {
            return;
        }
        let len = self.kobo.prompt_history.len();
        if prev {
            let next_idx = match self.kobo.prompt_history_idx {
                None => {
                    self.kobo.prompt_history_draft =
                        self.kobo.prompt_input.read(cx).value().to_string();
                    len - 1
                }
                Some(0) => 0,
                Some(i) => i - 1,
            };
            self.kobo.prompt_history_idx = Some(next_idx);
            let txt = self.kobo.prompt_history[next_idx].1.clone();
            self.kobo.prompt_input.update(cx, |ed, cx| {
                ed.set_value(txt, window, cx);
                ed.focus(window, cx);
            });
            cx.notify();
        } else if let Some(cur) = self.kobo.prompt_history_idx {
            if cur + 1 < len {
                let next_idx = cur + 1;
                self.kobo.prompt_history_idx = Some(next_idx);
                let txt = self.kobo.prompt_history[next_idx].1.clone();
                self.kobo.prompt_input.update(cx, |ed, cx| {
                    ed.set_value(txt, window, cx);
                    ed.focus(window, cx);
                });
            } else {
                self.kobo.prompt_history_idx = None;
                let draft = std::mem::take(&mut self.kobo.prompt_history_draft);
                self.kobo.prompt_input.update(cx, |ed, cx| {
                    ed.set_value(draft, window, cx);
                    ed.focus(window, cx);
                });
            }
            cx.notify();
        }
    }

    /// Restores the most recently deleted Tip's full tool, mask strokes, outpaint padding,
    /// crop rect, refs, and prompt onto the currently active parent image!
    pub(crate) fn kobo_restore_deleted_tip(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((parent_p, op)) = self.kobo.last_deleted_tip_op.take() else {
            return;
        };
        if self.kobo.path.as_ref() != Some(&parent_p) && parent_p.is_file() {
            self.kobo_load_image(parent_p, false, cx);
        }
        let label = op.short_label();
        self.kobo_restore_op_as_live_draft(&op, window, cx);
        self.status_text = SharedString::from(format!(
            "Restored deleted {label} (tool, mask & prompt) — tweak & run"
        ));
        cx.notify();
    }

    /// Returns `(source_label, prompt_text, can_restore_deleted_tip)` for Kōbō's read-only
    /// provenance / recall strip above the empty prompt box:
    /// 1. Just-deleted Tip on the current image (with 1-click Restore Tool/Mask & Prompt!)
    /// 2. Currently running Kōbō render's submitted prompt
    /// 3. Active image's own milestone or Origin PNG prompt
    /// 4. Fallback to the most recent submitted Kōbō prompt (survives stopped/failed renders & Crop/Erase)
    pub(crate) fn kobo_active_image_prompt(&self) -> Option<(String, String, bool)> {
        if let Some((ref parent_p, ref del_op)) = self.kobo.last_deleted_tip_op
            && self.kobo.path.as_ref() == Some(parent_p)
        {
            let lbl = format!("Deleted {}", del_op.short_label());
            let txt = del_op
                .prompt_text()
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| del_op.detail_summary());
            return Some((lbl, txt, true));
        }
        if self.comfy.busy
            && let Some((lbl, txt)) = self.kobo.prompt_history.last()
        {
            return Some((format!("Running {lbl}"), txt.clone(), false));
        }
        if let Some(ref tl) = self.kobo.timeline
            && let Some(active) = tl.active_node()
            && active.parent_id.is_some()
            && let Some(t) = active
                .op
                .prompt_text()
                .map(str::trim)
                .filter(|t| !t.is_empty())
        {
            return Some((active.op.short_label().to_string(), t.to_string(), false));
        }
        if let Some(active_path) = self.kobo.path.as_ref() {
            let is_origin = self
                .kobo
                .timeline
                .as_ref()
                .and_then(|tl| tl.active_node())
                .is_none_or(|n| n.parent_id.is_none());
            if is_origin {
                if let Some(item) = self.resolve_deck_item_by_path(active_path) {
                    let trimmed = item.meta.prompt_text.trim();
                    if !trimmed.is_empty() {
                        return Some(("Origin".to_string(), trimmed.to_string(), false));
                    }
                }
                let p_str = active_path.to_string_lossy();
                if let Some(desc) = self
                    .prompt
                    .session_images
                    .iter()
                    .find(|d| d.path == p_str.as_ref())
                {
                    let trimmed = desc.prompt_text.trim();
                    if !trimmed.is_empty() {
                        return Some(("Origin".to_string(), trimmed.to_string(), false));
                    }
                }
            }
        }
        if let Some((lbl, txt)) = self.kobo.prompt_history.last() {
            return Some((format!("Last {lbl}"), txt.clone(), false));
        }
        None
    }

    pub(crate) fn kobo_set_prompt_text(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.kobo.pre_enhance_prompt = None;
        self.kobo.prompt_history_idx = None;
        self.kobo.prompt_history_draft.clear();
        let val = text.to_string();
        self.kobo
            .prompt_input
            .update(cx, |inp, cx| inp.set_value(val, window, cx));
    }

    pub(crate) fn kobo_clear_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.kobo.pre_enhance_prompt = None;
        self.kobo.prompt_history_idx = None;
        self.kobo.prompt_history_draft.clear();
        self.kobo
            .prompt_input
            .update(cx, |inp, cx| inp.set_value("", window, cx));
    }

    pub(crate) fn kobo_run_active_tool(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(src_path) = self.kobo.path.clone() else {
            self.status_text = SharedString::from("Pick or import an image in Kōbō first");
            cx.notify();
            return;
        };
        let tool = self.kobo.tool;
        let prompt_txt = self.kobo.prompt_input.read(cx).value().trim().to_string();

        match tool {
            KoboTool::Mask | KoboTool::Erase => {
                let is_erase_tool = tool == KoboTool::Erase;
                let invert_mask = !is_erase_tool && self.kobo.mask_invert;
                if self.kobo.mask_strokes.is_empty() && !invert_mask {
                    self.status_text = SharedString::from(if is_erase_tool {
                        "Paint over the object to erase first"
                    } else {
                        "Paint over the region to change first (or toggle Invert Mask)"
                    });
                    cx.notify();
                    return;
                }
                if self.kobo.prep_busy {
                    return;
                }
                let nonce = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0);
                let tmp_work_img =
                    std::env::temp_dir().join(format!("jinrai-kobo-inpaint-crop-{nonce}.png"));
                let tmp_work_mask =
                    std::env::temp_dir().join(format!("jinrai-kobo-inpaint-mask-{nonce}.png"));
                let tmp_full_mask =
                    std::env::temp_dir().join(format!("jinrai-kobo-inpaint-fullmask-{nonce}.png"));
                let (wf_ov, effective_prompt) = if is_erase_tool {
                    (self.kobo_effective_erase_workflow_stem(), String::new())
                } else {
                    (self.kobo.workflow_override.clone(), prompt_txt.clone())
                };
                let strokes_snap = self.kobo.mask_strokes.clone();
                let wf_for_ms = wf_ov
                    .clone()
                    .or_else(|| self.active_comfy_inpaint_workflow_stem());
                let neg_for_ms = if is_erase_tool {
                    None
                } else {
                    self.comfy.active_negative.clone()
                };
                if !is_erase_tool {
                    self.kobo_record_submitted_prompt("Inpaint", &effective_prompt);
                }
                self.kobo_clear_prompt(window, cx);
                self.kobo.focus_handle.focus(window, cx);
                self.kobo.prep_busy = true;
                self.status_text = SharedString::from("Preparing high-res mask crop…");
                cx.notify();

                let src_bg = src_path.clone();
                let strokes_bg = strokes_snap.clone();
                let twi = tmp_work_img.clone();
                let twm = tmp_work_mask.clone();
                let tfm = tmp_full_mask.clone();
                cx.spawn(async move |this, cx| {
                    let prep = cx
                        .background_executor()
                        .spawn(async move {
                            prepare_inpaint_crop_and_mask(
                                &src_bg,
                                &strokes_bg,
                                invert_mask,
                                &twi,
                                &twm,
                                &tfm,
                            )
                        })
                        .await;
                    let _ = cx.update(|cx| {
                        if let Some(app) = this.upgrade() {
                            app.update(cx, |app, cx| {
                                app.kobo.prep_busy = false;
                                match prep {
                                    Ok((_, _, plan)) => {
                                        app.kobo.staged_milestone_op = Some(MilestoneOp::Inpaint {
                                            prompt: effective_prompt.clone(),
                                            workflow: wf_for_ms,
                                            seed: None,
                                            strokes: strokes_snap,
                                            invert: invert_mask,
                                            negative_prompt: neg_for_ms,
                                        });
                                        app.inpaint_image_in_comfy(
                                            tmp_work_img.clone(),
                                            tmp_work_mask.clone(),
                                            effective_prompt,
                                            wf_ov,
                                            false,
                                            src_path,
                                            Some(plan),
                                            vec![tmp_work_img, tmp_work_mask, tmp_full_mask],
                                            cx,
                                        );
                                    }
                                    Err(err) => {
                                        app.status_text = SharedString::from(format!(
                                            "Mask crop prep failed: {err}"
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
            KoboTool::Outpaint => {
                if self.kobo.outpaint_pad.is_empty() {
                    self.status_text = SharedString::from(
                        "Pick an Aspect Ratio or drag any anchor outward first",
                    );
                    cx.notify();
                    return;
                }
                if self.kobo.prep_busy {
                    return;
                }
                let nonce = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0);
                let tmp_canvas =
                    std::env::temp_dir().join(format!("jinrai-kobo-outpaint-img-{nonce}.png"));
                let tmp_mask =
                    std::env::temp_dir().join(format!("jinrai-kobo-outpaint-mask-{nonce}.png"));
                let pad_snap = self.kobo.outpaint_pad;
                let wf_ov = self.kobo.workflow_override.clone();
                let wf_for_ms = wf_ov
                    .clone()
                    .or_else(|| self.active_comfy_outpaint_workflow_stem());
                let neg_for_ms = self.comfy.active_negative.clone();
                self.kobo_record_submitted_prompt("Outpaint", &prompt_txt);
                self.kobo_clear_prompt(window, cx);
                self.kobo.focus_handle.focus(window, cx);
                self.kobo.prep_busy = true;
                self.status_text = SharedString::from("Preparing outpaint canvas & mask…");
                cx.notify();

                let src_bg = src_path.clone();
                let tc = tmp_canvas.clone();
                let tm = tmp_mask.clone();
                cx.spawn(async move |this, cx| {
                    let prep = cx
                        .background_executor()
                        .spawn(async move {
                            build_outpaint_canvas_and_mask_with_plan(&src_bg, pad_snap, 12, &tc, &tm)
                        })
                        .await;
                    let _ = cx.update(|cx| {
                        if let Some(app) = this.upgrade() {
                            app.update(cx, |app, cx| {
                                app.kobo.prep_busy = false;
                                match prep {
                                    Ok((_, _, plan)) => {
                                        app.kobo.staged_milestone_op =
                                            Some(MilestoneOp::Outpaint {
                                                prompt: prompt_txt.clone(),
                                                workflow: wf_for_ms,
                                                seed: None,
                                                pad: pad_snap,
                                                negative_prompt: neg_for_ms,
                                            });
                                        app.inpaint_image_in_comfy(
                                            tmp_canvas.clone(),
                                            tmp_mask.clone(),
                                            prompt_txt,
                                            wf_ov,
                                            true,
                                            src_path,
                                            Some(plan),
                                            vec![tmp_canvas, tmp_mask],
                                            cx,
                                        );
                                    }
                                    Err(err) => {
                                        app.status_text = SharedString::from(format!(
                                            "Outpaint prep failed: {err}"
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
            KoboTool::Crop => {
                self.kobo_commit_crop(None, window, cx);
                self.kobo_clear_prompt(window, cx);
            }
            KoboTool::Edit => {
                if prompt_txt.is_empty() {
                    self.status_text =
                        SharedString::from("Enter an edit instruction in the Kōbō Inspector");
                    cx.notify();
                    return;
                }
                let mut all_refs = self.all_staged_edit_images();
                if all_refs.is_empty() {
                    all_refs.push(src_path.clone());
                } else if all_refs[0] != src_path {
                    all_refs.retain(|p| p != &src_path);
                    all_refs.insert(0, src_path.clone());
                    all_refs.truncate(4);
                }
                let primary = all_refs.remove(0);
                self.comfy.editing_source_image = None;
                self.comfy.editing_extra_images = all_refs;
                self.kobo_record_submitted_prompt("Edit", &prompt_txt);
                self.edit_image_in_comfy(primary, prompt_txt, None, None, None, cx);
                self.kobo_clear_prompt(window, cx);
                self.kobo.focus_handle.focus(window, cx);
            }
            KoboTool::Pose => {
                if prompt_txt.is_empty() {
                    self.status_text = SharedString::from(
                        "Describe the scene (use {SUBJECT} for the reference image)",
                    );
                    cx.notify();
                    return;
                }
                let mut refs = self.comfy.posing_source_images.clone();
                if refs.is_empty() {
                    refs.push(src_path.clone());
                }
                self.kobo_record_submitted_prompt("Pose", &prompt_txt);
                self.pose_image_in_comfy(refs, prompt_txt, RenderOverrides::default(), cx);
                self.kobo_clear_prompt(window, cx);
                self.kobo.focus_handle.focus(window, cx);
            }
            KoboTool::Cutout => {
                let wf_ov = self.kobo.workflow_override.clone();
                self.cutout_image_in_comfy(src_path, wf_ov, cx);
                self.kobo_clear_prompt(window, cx);
                self.kobo.focus_handle.focus(window, cx);
            }
            KoboTool::Upscale => {
                self.upscale_image_in_comfy(src_path, None, None, cx);
                self.kobo_clear_prompt(window, cx);
                self.kobo.focus_handle.focus(window, cx);
            }
            KoboTool::Vision => {
                self.kobo_run_vision_action(KoboVisionAction::Critique, window, cx);
            }
            KoboTool::ToneColor
            | KoboTool::DetailOptics
            | KoboTool::Geometry
            | KoboTool::CloneStamp
            | KoboTool::DodgeBurn
            | KoboTool::SoftenSharpen => {
                self.kobo_apply_finish(cx);
            }
            KoboTool::Pan => {}
        }
    }

    // -------------------------------------------------------------------------
    // Keyboard Dispatch inside Kōbō Mode (Esc NEVER nukes Kōbō!)
    //
    // Architectural invariant (strict positive focus allowlist, ZERO single-letter
    // shortcuts):
    // - Jinr.ai is a typing-focused app; bare single-letter / printable-character
    //   shortcuts are NEVER bound in Kōbō.
    // - Canvas shortcuts ONLY run when `self.kobo.focus_handle.is_focused(window)`
    //   is strictly `true` (meaning NO child `Textarea`/`Input`—such as
    //   `prompt_input`, `milestone_prompt_input`, or any future input—has focus).
    // -------------------------------------------------------------------------

    pub(crate) fn handle_kobo_keydown(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let ks = &ev.keystroke;

        // Strict positive allowlist: if any child input (`prompt_input`,
        // `milestone_prompt_input`, picker search, or any future text widget) has focus,
        // `self.kobo.focus_handle.is_focused(window)` is automatically `false`.
        // Only plain `Escape` returns focus to the Kōbō canvas; EVERY other key
        // (including typing, arrows, and text Ctrl+Z/Ctrl+Y) is left untouched.
        if !self.kobo.focus_handle.is_focused(window) {
            if ks.key == "escape"
                && !ks.modifiers.control
                && !ks.modifiers.alt
                && !ks.modifiers.platform
                && !ks.modifiers.shift
            {
                self.kobo.focus_handle.focus(window, cx);
                cx.notify();
                return true;
            }
            return false;
        }

        // Non-typing canvas navigation & drag-cancel keys (when canvas itself has focus)
        if !ks.modifiers.control && !ks.modifiers.alt && !ks.modifiers.platform {
            match ks.key.as_str() {
                "backspace"
                    if ks.modifiers.shift
                        && self.kobo.is_mask_tool()
                        && (!self.kobo.mask_strokes.is_empty() || self.kobo.mask_invert) =>
                {
                    self.kobo_mask_clear(cx);
                    return true;
                }
                "enter"
                    if !ks.modifiers.shift
                        && self.kobo.tool == KoboTool::Crop
                        && self.kobo.path.is_some()
                        && !self.kobo.prep_busy =>
                {
                    self.kobo_commit_crop(None, window, cx);
                    return true;
                }
                "left" if !ks.modifiers.shift => {
                    return self.kobo_step_gallery(-1, cx);
                }
                "right" if !ks.modifiers.shift => {
                    return self.kobo_step_gallery(1, cx);
                }
                "escape" if !ks.modifiers.shift => {
                    // Cancel active in-progress drag only — NEVER closes persistent Kōbō Mode!
                    if self.kobo.mask_painting
                        || self.kobo.outpaint_drag.is_some()
                        || self.kobo.cutout_drag.is_some()
                        || self.kobo.crop_drag.is_some()
                        || self.kobo.transform_drag.is_some()
                        || self.kobo.drag.is_some()
                    {
                        self.kobo.mask_painting = false;
                        self.kobo.outpaint_drag = None;
                        self.kobo.cutout_drag = None;
                        self.kobo.crop_drag = None;
                        self.kobo.crop_hover_handle = None;
                        if let Some(tdrag) = self.kobo.transform_drag.take() {
                            self.kobo.finish_recipe = tdrag.start_recipe;
                            self.kobo_recompute_finish_preview(cx);
                        }
                        self.kobo.transform_hover_handle = None;
                        self.kobo.drag = None;
                        cx.notify();
                    }
                    return true;
                }
                _ => {}
            }
        }
        // Two-tier Kōbō canvas/timeline Undo & Redo (only when canvas itself has focus;
        // text inputs handle their own native Ctrl+Z / Ctrl+Shift+Z / Ctrl+Y!).
        if ks.modifiers.control || ks.modifiers.platform {
            if ks.key == "z" && ks.modifiers.shift {
                self.kobo_redo(window, cx);
                return true;
            }
            if ks.key == "z" {
                self.kobo_undo(window, cx);
                return true;
            }
            if ks.key == "y" {
                self.kobo_redo(window, cx);
                return true;
            }
        }
        false
    }
}
