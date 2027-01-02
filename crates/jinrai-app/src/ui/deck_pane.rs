use std::f32::consts::PI;

use crate::*;

const DECK_PAGE_SIZE: usize = 24;

const DECK_MATRIX_AR_OPTIONS: &[&str] = &[
    "1:1", "3:2", "2:3", "16:9", "9:16", "4:3", "3:4", "21:9",
];

impl JinraiApp {
    /// Synchronizes the Deck's View, Scope (including live `Trash (N)` count), and Matrix Axis
    /// dropdowns whenever `self.deck.selects_dirty` is flagged.
    pub(crate) fn sync_deck_selects(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.deck.selects_dirty {
            return;
        }
        self.deck.selects_dirty = false;

        let view_idx = match self.deck.view {
            DeckViewMode::Grid => 0,
            DeckViewMode::Inspect => 1,
            DeckViewMode::Compare => 2,
            DeckViewMode::Matrix => 3,
            DeckViewMode::WordWeb => 4,
            DeckViewMode::Spark => 5,
        };
        self.deck.view_select.update(cx, |st, cx| {
            st.set_selected_index(Some(IndexPath::new(view_idx)), window, cx);
        });

        let trash_label = if self.deck.trash_count > 0 {
            SharedString::from(format!("Trash ({})", self.deck.trash_count))
        } else {
            SharedString::from("Trash")
        };
        let scope_items = SearchableVec::new(vec![
            SharedString::from("Session"),
            SharedString::from("Favorites"),
            SharedString::from("All"),
            trash_label,
        ]);
        let scope_idx = match self.deck.scope {
            DeckScope::Session => 0,
            DeckScope::Starred => 1,
            DeckScope::All => 2,
            DeckScope::Trash => 3,
        };
        self.deck.scope_select.update(cx, |st, cx| {
            st.set_items(scope_items, window, cx);
            st.set_selected_index(Some(IndexPath::new(scope_idx)), window, cx);
        });

        let axis_idx = match self.deck.matrix_axis {
            MatrixAxis::Seeds => 0,
            MatrixAxis::Workflows => 1,
            MatrixAxis::AspectRatios => 2,
        };
        self.deck.matrix_axis_select.update(cx, |st, cx| {
            st.set_selected_index(Some(IndexPath::new(axis_idx)), window, cx);
        });
    }

    /// Fast synchronous scan (pure `stat` + disk cache lookup only; NEVER decodes images!).
    /// Used on initial load and in deterministic unit tests.
    pub(crate) fn refresh_deck_items(&mut self) {
        let prev_selected_path = self
            .deck
            .selected_idx
            .and_then(|i| self.deck.items.get(i))
            .map(|it| it.path.clone());

        let sess_name = self.active_session_name();
        let out_dir = self.config.comfyui.output_dir.clone();
        let thumb_px = self.config.comfyui.thumb_px.clamp(160, 480);
        self.refresh_kobo_timelines_cache();
        let thumbs_dir = self.thumbs_dir.as_deref();

        self.deck.scan_seq = self.deck.scan_seq.wrapping_add(1);
        self.deck.loading = false;
        self.deck.visible_limit = DECK_PAGE_SIZE;
        self.deck.trash_count = count_deck_trash_for_session(&out_dir, &sess_name);
        self.deck.items = scan_deck_items(
            &out_dir,
            &sess_name,
            self.deck.scope,
            &self.deck.stars,
            thumbs_dir,
            thumb_px,
            &mut self.deck.meta_cache,
        );
        self.reconcile_deck_selections(prev_selected_path);
    }

    fn reconcile_deck_selections(&mut self, prev_selected_path: Option<PathBuf>) {
        // Preserve Inspect selection by path if still present; otherwise clamp cleanly.
        self.deck.selected_idx = prev_selected_path
            .and_then(|p| self.deck.items.iter().position(|it| it.path == p))
            .or_else(|| (!self.deck.items.is_empty()).then_some(0));

        // Drop compare slots that no longer exist on disk.
        if let Some(ref p) = self.deck.compare_a
            && !p.is_file()
        {
            self.deck.compare_a = None;
        }
        if let Some(ref p) = self.deck.compare_b
            && !p.is_file()
        {
            self.deck.compare_b = None;
        }
        self.deck.confirm_empty_trash = false;
        self.deck.confirm_delete_trash_path = None;
        self.deck.selects_dirty = true;
    }

    /// Non-blocking Deck refresh: runs directory traversal & initial PNG header scan off the
    /// GPUI UI thread, then lazily generates missing thumbnails ONLY for the visible page
    /// (`0..visible_limit`) in tiny batches of 4 so even thousands of renders in `All` stay instant.
    pub(crate) fn refresh_deck_items_async(&mut self, cx: &mut Context<Self>) {
        if cfg!(test) {
            self.refresh_deck_items();
            cx.notify();
            return;
        }

        let prev_selected_path = self
            .deck
            .selected_idx
            .and_then(|i| self.deck.items.get(i))
            .map(|it| it.path.clone());
        self.deck.scan_seq = self.deck.scan_seq.wrapping_add(1);
        self.refresh_kobo_timelines_cache();
        let seq = self.deck.scan_seq;
        self.deck.loading = true;
        self.deck.visible_limit = DECK_PAGE_SIZE;
        self.deck.confirm_empty_trash = false;
        self.deck.confirm_delete_trash_path = None;
        self.deck.selects_dirty = true;

        let sess_name = self.active_session_name();
        let out_dir = self.config.comfyui.output_dir.clone();
        let scope = self.deck.scope;
        let stars = self.deck.stars.clone();
        let thumbs_dir = self.thumbs_dir.clone();
        let thumb_px = self.config.comfyui.thumb_px.clamp(160, 480);
        let mut meta_cache_snapshot = self.deck.meta_cache.clone();
        let rt = self.rt.clone();

        let handle = rt.spawn_blocking(move || {
            let trash_count = count_deck_trash_for_session(&out_dir, &sess_name);
            let items = scan_deck_items(
                &out_dir,
                &sess_name,
                scope,
                &stars,
                thumbs_dir.as_deref(),
                thumb_px,
                &mut meta_cache_snapshot,
            );
            (trash_count, items, meta_cache_snapshot)
        });

        cx.spawn(async move |this, cx| {
            let Ok((trash_count, items, updated_cache)) = handle.await else {
                return;
            };
            let _ = this.update(cx, |app, cx| {
                if app.deck.scan_seq != seq {
                    return;
                }
                app.deck.loading = false;
                app.deck.trash_count = trash_count;
                app.deck.items = items;
                app.deck.meta_cache = updated_cache;
                app.reconcile_deck_selections(prev_selected_path);
                app.status_text = SharedString::from(format!(
                    "Deck · {} ({} {})",
                    app.deck.scope.label(),
                    app.deck.items.len(),
                    if app.deck.items.len() == 1 { "render" } else { "renders" }
                ));
                app.hydrate_visible_deck_items(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Lazily hydrates missing thumbnails and PNG metadata ONLY for the currently visible
    /// paginated slice (`0..visible_limit`), streaming updates in batches of 4 from a background
    /// thread so the UI thread never stalls or triggers an OS unresponsive-app kill.
    pub(crate) fn hydrate_visible_deck_items(&mut self, cx: &mut Context<Self>) {
        if cfg!(test) {
            return;
        }
        let Some(thumbs_dir) = self.thumbs_dir.clone() else {
            return;
        };
        let thumb_px = self.config.comfyui.thumb_px.clamp(160, 480);
        let visible_end = self.deck.items.len().min(self.deck.visible_limit);
        let mut work: Vec<(PathBuf, u64, u64, bool, bool)> = Vec::new();
        for item in &self.deck.items[..visible_end] {
            let need_thumb = item.thumb_path.is_none();
            let need_meta = !item.meta_loaded;
            if need_thumb || need_meta {
                work.push((
                    item.path.clone(),
                    item.mtime_secs,
                    item.size_bytes,
                    need_thumb,
                    need_meta,
                ));
            }
        }
        if work.is_empty() {
            return;
        }

        let seq = self.deck.scan_seq;
        let rt = self.rt.clone();
        let (tx, mut rx) =
            mpsc::unbounded_channel::<Vec<(PathBuf, u64, u64, Option<PathBuf>, Option<PngComfyMeta>)>>();

        rt.spawn_blocking(move || {
            for chunk in work.chunks(4) {
                let mut batch = Vec::with_capacity(chunk.len());
                for (path, mtime, size, need_thumb, need_meta) in chunk {
                    let thumb = if *need_thumb {
                        ensure_thumbnail(path, &thumbs_dir, thumb_px).ok()
                    } else {
                        None
                    };
                    let meta = if *need_meta {
                        Some(extract_png_comfy_meta(path))
                    } else {
                        None
                    };
                    batch.push((path.clone(), *mtime, *size, thumb, meta));
                }
                if tx.send(batch).is_err() {
                    break;
                }
            }
        });

        cx.spawn(async move |this, cx| {
            while let Some(batch) = rx.recv().await {
                let keep_going = this
                    .update(cx, |app, cx| {
                        if app.deck.scan_seq != seq {
                            return false;
                        }
                        let mut changed = false;
                        for (path, mtime, size, thumb, meta) in batch {
                            if let Some(m) = meta.clone() {
                                app.deck.meta_cache.insert((path.clone(), mtime, size), m);
                            }
                            if let Some(item) = app.deck.items.iter_mut().find(|it| it.path == path) {
                                if let Some(tp) = thumb {
                                    item.thumb_path = Some(tp);
                                    changed = true;
                                }
                                if let Some(m) = meta {
                                    item.meta = m;
                                    item.meta_loaded = true;
                                    changed = true;
                                }
                            }
                        }
                        if changed {
                            cx.notify();
                        }
                        true
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        })
        .detach();
    }

    pub(crate) fn deck_grid_cols(&self) -> usize {
        let gw = self.deck.grid_viewport_w.get();
        let w = if gw > 120.0 { gw } else { self.layout.doc_width };
        ((w / 210.0).floor() as usize).clamp(2, 6)
    }

    /// Computes the right-justified `[first_visible-last_visible]/<total>` indicator shown in
    /// the Deck header. In Grid mode this tracks the visible card range in the viewport so
    /// scrolling to the bottom displays `[...-<total>]/<total>`.
    pub(crate) fn deck_visible_counter_label(&self) -> Option<String> {
        match self.deck.view {
            DeckViewMode::WordWeb => {
                let seed = self.lexicon.web_constellation.seed.trim();
                if !seed.is_empty() {
                    return Some(format!("✦ {seed}"));
                }
                return None;
            }
            DeckViewMode::Spark => {
                let pinned = self.lexicon.spark_pinned.iter().filter(|&&p| p).count();
                return Some(if pinned > 0 {
                    format!("{pinned} pinned")
                } else {
                    "4-up".to_string()
                });
            }
            _ => {}
        }
        let total = self.deck.items.len();
        if total == 0 {
            return None;
        }
        if self.deck.view == DeckViewMode::Inspect {
            let cur = (self.deck.selected_idx.unwrap_or(0) + 1).min(total);
            return Some(format!("[{cur}]/{total}"));
        }
        let cols = self.deck_grid_cols();
        let loaded = total.min(self.deck.visible_limit);
        let max_y: f32 = self.deck.scroll.max_offset().y.into();
        let off_y: f32 = self.deck.scroll.offset().y.into();
        let scrolled_down = (-off_y).max(0.0);
        let dist_from_bottom = (max_y - scrolled_down).max(0.0);
        let viewport_h = self.deck.grid_viewport_h.get();

        let (first_visible, last_visible) = if max_y <= 1.0 {
            (1usize, loaded)
        } else if viewport_h > 10.0 {
            let loaded_rows = loaded.div_ceil(cols).max(1);
            let row_h = ((max_y + viewport_h - 16.0).max(1.0)) / (loaded_rows as f32);
            let top_y = (scrolled_down - 8.0).max(0.0);
            let first_row = ((top_y / row_h).floor() as usize).min(loaded_rows - 1);
            let first = (first_row * cols + 1).min(loaded);
            let last = if dist_from_bottom <= 4.0 {
                loaded
            } else {
                let bottom_y = (scrolled_down + viewport_h - 8.0).max(0.0);
                let last_row = ((bottom_y / row_h).ceil() as usize).clamp(first_row + 1, loaded_rows);
                (last_row * cols).min(loaded)
            };
            (first, last)
        } else {
            (1usize, (cols * 2).min(loaded))
        };

        if first_visible == last_visible {
            Some(format!("[{first_visible}]/{total}"))
        } else {
            Some(format!("[{first_visible}-{last_visible}]/{total}"))
        }
    }

    /// Infinite-scroll trigger: automatically loads the next batch of renders & hydrates their
    /// background thumbnails as the user scrolls near the bottom of what is currently loaded.
    /// Returns `true` ONLY when `visible_limit` actually changed so scroll ticks don't force
    /// redundant full-app `render()` passes!
    pub(crate) fn sync_deck_scroll_state(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.layout.collage_mode || self.deck.view != DeckViewMode::Grid {
            return false;
        }
        let total = self.deck.items.len();
        if self.deck.visible_limit >= total {
            return false;
        }
        let viewport_h = self.deck.grid_viewport_h.get();
        if viewport_h <= 10.0 {
            return false;
        }
        let max_y: f32 = self.deck.scroll.max_offset().y.into();
        let off_y: f32 = self.deck.scroll.offset().y.into();
        let scrolled_down = (-off_y).max(0.0);
        let dist_from_bottom = (max_y - scrolled_down).max(0.0);

        if max_y <= 1.0 || dist_from_bottom <= 240.0 {
            let next = self
                .deck
                .visible_limit
                .saturating_add(DECK_PAGE_SIZE)
                .min(total);
            if next != self.deck.visible_limit {
                self.deck.visible_limit = next;
                self.hydrate_visible_deck_items(cx);
                return true;
            }
        }
        false
    }

    /// Ensures the currently selected Compare A/B slots have parsed PNG metadata and cached
    /// thumbnails (for items picked from below the initially visible Grid slice).
    pub(crate) fn hydrate_deck_compare_slots(&mut self, cx: &mut Context<Self>) {
        let paths: Vec<PathBuf> = [self.deck.compare_a.clone(), self.deck.compare_b.clone()]
            .into_iter()
            .flatten()
            .collect();
        let mut need_thumbs: Vec<PathBuf> = Vec::new();
        for p in paths {
            if let Some(item) = self.deck.items.iter_mut().find(|it| it.path == p) {
                if !item.meta_loaded {
                    let parsed = extract_png_comfy_meta(&item.path);
                    self.deck.meta_cache.insert(
                        (item.path.clone(), item.mtime_secs, item.size_bytes),
                        parsed.clone(),
                    );
                    item.meta = parsed;
                    item.meta_loaded = true;
                }
                if item.thumb_path.is_none() {
                    need_thumbs.push(p);
                }
            }
        }
        if cfg!(test) || need_thumbs.is_empty() {
            return;
        }
        let Some(thumbs_dir) = self.thumbs_dir.clone() else {
            return;
        };
        let thumb_px = self.config.comfyui.thumb_px.clamp(160, 480);
        let rt = self.rt.clone();
        let handle = rt.spawn_blocking(move || {
            need_thumbs
                .into_iter()
                .filter_map(|p| {
                    ensure_thumbnail(&p, &thumbs_dir, thumb_px)
                        .ok()
                        .map(|tp| (p, tp))
                })
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let Ok(done) = handle.await else { return };
            if done.is_empty() {
                return;
            }
            let _ = this.update(cx, |app, cx| {
                for (p, tp) in done {
                    if let Some(item) = app.deck.items.iter_mut().find(|it| it.path == p) {
                        item.thumb_path = Some(tp);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn set_deck_view(&mut self, view: DeckViewMode, cx: &mut Context<Self>) {
        self.deck.view = view;
        if view != DeckViewMode::Matrix {
            self.deck.matrix_menu_open = false;
        }
        if view == DeckViewMode::Inspect && self.deck.selected_idx.is_none() && !self.deck.items.is_empty() {
            self.deck.selected_idx = Some(0);
        }
        if view == DeckViewMode::Compare {
            self.ensure_default_compare_slots();
        }
        if view == DeckViewMode::Matrix {
            self.ensure_default_matrix_workflows();
        }
        if view == DeckViewMode::WordWeb {
            self.ensure_lexicon_loaded();
            if self.lexicon.web_constellation.spokes.is_empty()
                && self.active_lexicon_word().is_some()
            {
                self.refresh_lexicon_word_web();
            }
        }
        if view == DeckViewMode::Spark && self.lexicon.spark_board.len() < 4 {
            self.roll_lexicon_spark_board(self.lexicon.spark_category, false, cx);
            return;
        }
        self.deck.selects_dirty = true;
        cx.notify();
    }

    pub(crate) fn cycle_deck_view(&mut self, delta: i32, cx: &mut Context<Self>) {
        if !self.layout.collage_mode {
            self.set_collage_mode(true, cx);
        }
        let next = self.deck.view.cycle(delta);
        self.set_deck_view(next, cx);
        self.status_text = SharedString::from(sc_hint(&format!(
            "Deck: {} (Alt+Shift+[ / Alt+Shift+])",
            next.label()
        )));
        cx.notify();
    }

    pub(crate) fn show_deck_help_doc(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.overlays.help_modal = Some(HelpModalKind::Lexicon);
        self.overlays.about_modal_open = false;
        self.workspace.panel_open = false;
        self.comfy.modal_open = false;
        self.overlays.skills_modal_open = false;
        self.overlays.font_modal_open = false;
        self.overlays.help_search_input.update(cx, |inp, cx| {
            inp.set_value("", window, cx);
            inp.focus(window, cx);
        });
        cx.notify();
    }

    pub(crate) fn set_deck_scope(&mut self, scope: DeckScope, cx: &mut Context<Self>) {
        self.deck.scope = scope;
        self.deck.confirm_empty_trash = false;
        self.deck.confirm_delete_trash_path = None;
        if scope == DeckScope::Trash && self.deck.view == DeckViewMode::Matrix {
            self.deck.view = DeckViewMode::Grid;
        }
        self.deck.scroll.scroll_to_item(0);
        self.refresh_deck_items_async(cx);
    }

    pub(crate) fn ensure_default_compare_slots(&mut self) {
        if self.deck.compare_a.is_none()
            && let Some(first) = self.deck.items.first()
        {
            self.deck.compare_a = Some(first.path.clone());
        }
        if self.deck.compare_b.is_none()
            && let Some(second) = self
                .deck
                .items
                .iter()
                .find(|it| self.deck.compare_a.as_ref() != Some(&it.path))
        {
            self.deck.compare_b = Some(second.path.clone());
        }
    }

    pub(crate) fn ensure_default_matrix_workflows(&mut self) {
        if !self.deck.matrix_workflows.is_empty() || self.comfy.workflows.is_empty() {
            return;
        }
        if let Some(ref active) = self.comfy.active_workflow {
            self.deck.matrix_workflows.push(active.clone());
        }
        for wf in &self.comfy.workflows {
            if self.deck.matrix_workflows.len() >= 2 {
                break;
            }
            if !self
                .deck
                .matrix_workflows
                .iter()
                .any(|w| w.eq_ignore_ascii_case(&wf.stem))
            {
                self.deck.matrix_workflows.push(wf.stem.clone());
            }
        }
    }

    pub(crate) fn toggle_deck_star_by_key(&mut self, rel_key: &str, cx: &mut Context<Self>) {
        let next = !self.deck.stars.contains(rel_key);
        if let Err(err) = self.store.set_deck_star(rel_key, next) {
            self.status_text = SharedString::from(format!("Star update failed: {err}"));
            cx.notify();
            return;
        }
        if next {
            self.deck.stars.insert(rel_key.to_string());
        } else {
            self.deck.stars.remove(rel_key);
        }
        self.refresh_deck_items();
        self.hydrate_visible_deck_items(cx);
        self.status_text = SharedString::from(if next {
            "Added to Favorites ★"
        } else {
            "Removed from Favorites"
        });
        cx.notify();
    }

    pub(crate) fn select_deck_item_inspect(&mut self, idx: usize, cx: &mut Context<Self>) {
        let inspect_path = if let Some(item) = self.deck.items.get_mut(idx) {
            if !item.meta_loaded {
                let parsed = extract_png_comfy_meta(&item.path);
                self.deck
                    .meta_cache
                    .insert((item.path.clone(), item.mtime_secs, item.size_bytes), parsed.clone());
                item.meta = parsed;
                item.meta_loaded = true;
            }
            Some(item.path.clone())
        } else {
            None
        };
        if let Some(path) = inspect_path {
            self.deck.selected_idx = Some(idx);
            self.deck.view = DeckViewMode::Inspect;
            self.deck.selects_dirty = true;
            self.deck.inspect_zoom_path = None;
            self.deck.inspect_zoom = 1.0;
            self.deck.inspect_pan = (0.0, 0.0);
            self.deck.inspect_drag = None;
            self.deck.inspect_natural_size = None;
            self.deck.inspect_checkerboard = None;
            let _ = self.image_has_alpha_cached(&path);
            cx.notify();
        }
    }

    pub(crate) fn set_deck_compare_slot(
        &mut self,
        is_b: bool,
        path: PathBuf,
        open_compare: bool,
        cx: &mut Context<Self>,
    ) {
        if is_b {
            self.deck.compare_b = Some(path);
        } else {
            self.deck.compare_a = Some(path);
        }
        self.sync_session_image_slots();
        let slot = if is_b { "B" } else { "A" };
        if open_compare && self.deck.compare_a.is_some() && self.deck.compare_b.is_some() {
            self.deck.view = DeckViewMode::Compare;
            self.deck.selects_dirty = true;
        }
        self.status_text = SharedString::from(format!("Assigned render to Compare slot {slot}"));
        cx.notify();
    }

    pub(crate) fn clear_deck_compare_slot(&mut self, is_b: bool, cx: &mut Context<Self>) {
        if is_b {
            self.deck.compare_b = None;
        } else {
            self.deck.compare_a = None;
        }
        self.sync_session_image_slots();
        let slot = if is_b { "B" } else { "A" };
        self.status_text = SharedString::from(format!("Unassigned Compare slot {slot}"));
        cx.notify();
    }

    pub(crate) fn toggle_deck_compare_slot(
        &mut self,
        is_b: bool,
        path: PathBuf,
        open_compare: bool,
        cx: &mut Context<Self>,
    ) {
        let already = if is_b {
            self.deck.compare_b.as_ref() == Some(&path)
        } else {
            self.deck.compare_a.as_ref() == Some(&path)
        };
        if already {
            self.clear_deck_compare_slot(is_b, cx);
        } else {
            self.set_deck_compare_slot(is_b, path, open_compare, cx);
        }
    }

    pub(crate) fn swap_deck_compare(&mut self, cx: &mut Context<Self>) {
        std::mem::swap(&mut self.deck.compare_a, &mut self.deck.compare_b);
        self.status_text = SharedString::from("Swapped Compare A ↔ B");
        cx.notify();
    }

    pub(crate) fn trash_deck_item_path(&mut self, path: &std::path::Path, cx: &mut Context<Self>) {
        let out_dir = self.config.comfyui.output_dir.clone();
        match trash_deck_image(&out_dir, path) {
            Ok(_) => {
                if self.deck.compare_a.as_deref() == Some(path) {
                    self.deck.compare_a = None;
                }
                if self.deck.compare_b.as_deref() == Some(path) {
                    self.deck.compare_b = None;
                }
                self.refresh_deck_items();
                self.hydrate_visible_deck_items(cx);
                self.kobo_sync_image_trashed(path, cx);
                self.sync_results_views(None, cx);
                if self.deck.items.is_empty() && self.deck.view == DeckViewMode::Inspect {
                    self.deck.view = DeckViewMode::Grid;
                    self.deck.selects_dirty = true;
                }
                self.status_text = SharedString::from(format!(
                    "Moved render to Deck Trash ({} in Trash — recoverable)",
                    self.deck.trash_count
                ));
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Trash failed: {err}"));
            }
        }
        cx.notify();
    }

    pub(crate) fn restore_deck_item_path(&mut self, path: &std::path::Path, cx: &mut Context<Self>) {
        let out_dir = self.config.comfyui.output_dir.clone();
        match restore_trashed_deck_image(&out_dir, path) {
            Ok(restored) => {
                let name = restored
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("image");
                self.refresh_deck_items();
                self.hydrate_visible_deck_items(cx);
                self.kobo_sync_image_restored(&restored, cx);
                self.sync_results_views(None, cx);
                if self.deck.items.is_empty() && self.deck.view == DeckViewMode::Inspect {
                    self.deck.view = DeckViewMode::Grid;
                    self.deck.selects_dirty = true;
                }
                self.status_text = SharedString::from(format!("Restored `{name}` from Trash"));
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Restore failed: {err}"));
            }
        }
        cx.notify();
    }

    pub(crate) fn delete_trashed_deck_item_path(
        &mut self,
        path: &std::path::Path,
        cx: &mut Context<Self>,
    ) {
        let out_dir = self.config.comfyui.output_dir.clone();
        match delete_trashed_deck_image(&out_dir, path) {
            Ok(name) => {
                self.deck.confirm_delete_trash_path = None;
                self.deck.confirm_empty_trash = false;
                if self
                    .overlays
                    .image_lightbox
                    .as_ref()
                    .is_some_and(|lb| lb.path == path)
                {
                    self.overlays.image_lightbox = None;
                }
                if self.deck.compare_a.as_deref() == Some(path) {
                    self.deck.compare_a = None;
                }
                if self.deck.compare_b.as_deref() == Some(path) {
                    self.deck.compare_b = None;
                }
                self.refresh_deck_items();
                self.hydrate_visible_deck_items(cx);
                self.kobo_sync_image_deleted(Some(path), cx);
                self.prune_orphaned_comfy_render_turns(Some(path), cx);
                if self.deck.items.is_empty() && self.deck.view == DeckViewMode::Inspect {
                    self.deck.view = DeckViewMode::Grid;
                    self.deck.selects_dirty = true;
                }
                self.status_text = SharedString::from(format!(
                    "Permanently deleted `{name}` from Trash"
                ));
            }
            Err(err) => {
                self.deck.confirm_delete_trash_path = None;
                self.status_text = SharedString::from(format!("Permanent delete failed: {err}"));
            }
        }
        cx.notify();
    }

    pub(crate) fn empty_deck_trash_confirmed(&mut self, cx: &mut Context<Self>) {
        let out_dir = self.config.comfyui.output_dir.clone();
        let sess_name = self.active_session_name();
        match empty_deck_trash_for_session(&out_dir, &sess_name) {
            Ok(n) => {
                self.deck.confirm_empty_trash = false;
                self.deck.confirm_delete_trash_path = None;
                self.refresh_deck_items();
                self.hydrate_visible_deck_items(cx);
                self.kobo_sync_image_deleted(None, cx);
                self.prune_orphaned_comfy_render_turns(None, cx);
                if self.deck.items.is_empty() && self.deck.view == DeckViewMode::Inspect {
                    self.deck.view = DeckViewMode::Grid;
                    self.deck.selects_dirty = true;
                }
                self.status_text = SharedString::from(format!(
                    "Emptied session Trash ({n} {} permanently deleted)",
                    if n == 1 { "render" } else { "renders" }
                ));
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Empty Trash failed: {err}"));
            }
        }
        cx.notify();
    }

    pub(crate) fn pull_deck_item_prompt(
        &mut self,
        item: &DeckItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let prompt = item.meta.prompt_text.trim().to_string();
        if prompt.is_empty() {
            self.status_text =
                SharedString::from("No embedded prompt metadata found in this PNG");
            cx.notify();
            return;
        }
        self.pull_text_into_prompt(
            prompt,
            format!("Pulled prompt from `{}` into Prompt", item.filename),
            window,
            cx,
        );
    }

    pub(crate) fn add_deck_item_to_moodboard(
        &mut self,
        item: &DeckItem,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.workspace.dir.clone() else {
            self.status_text = SharedString::from(
                sc_hint("Attach a Workspace folder first (Alt+W) to save visuals to moodboard.md"),
            );
            cx.notify();
            return;
        };
        let caption = item.summary_line();
        match append_moodboard_visual(&root, &item.path, &caption, &item.meta.prompt_text) {
            Ok(_) => {
                self.refresh_workspace_files();
                if self.workspace.active_doc.as_deref() == Some(MOODBOARD_FILENAME) {
                    self.open_workspace_doc(MOODBOARD_FILENAME, window, cx);
                }
                self.status_text =
                    SharedString::from(format!("Added `{}` to {MOODBOARD_FILENAME}", item.filename));
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Moodboard update failed: {err}"));
            }
        }
        cx.notify();
    }

    pub(crate) fn rerender_deck_item(
        &mut self,
        item: &DeckItem,
        cx: &mut Context<Self>,
    ) {
        let prompt = item.meta.prompt_text.trim().to_string();
        let wf = (!item.meta.workflow.trim().is_empty()).then(|| item.meta.workflow.clone());
        let role = self.resolve_comfy_rerender_role(None, wf.as_deref(), &prompt);
        if role != WorkflowRole::Upscale && prompt.is_empty() {
            self.status_text =
                SharedString::from("No embedded prompt metadata found to re-render");
            cx.notify();
            return;
        }
        // Inherit the current top-row workflow & settings for this role rather than forcing the
        // image's historical workflow override.
        self.dispatch_mode_aware_comfy_rerender(
            prompt,
            RenderOverrides::default(),
            Some(role),
            Some(item.path.clone()),
            None,
            cx,
        );
    }

    /// Resolves a Compare slot path into a full [`DeckItem`] (even if the image belongs to another
    /// scope than the current Deck filter), using a short-TTL cache so `render()` never parses PNG
    /// headers or calls `fs::metadata` repeatedly on every frame.
    pub(crate) fn resolve_deck_item_by_path(&self, path: &std::path::Path) -> Option<DeckItem> {
        static OUT_OF_SCOPE_CACHE: std::sync::OnceLock<
            std::sync::Mutex<HashMap<PathBuf, (Instant, Option<DeckItem>)>>,
        > = std::sync::OnceLock::new();

        if let Some(found) = self.deck.items.iter().find(|it| it.path == path) {
            let mut cloned = found.clone();
            if !cloned.meta_loaded
                && let Some(cached) = self.deck.meta_cache.get(&(
                    cloned.path.clone(),
                    cloned.mtime_secs,
                    cloned.size_bytes,
                ))
            {
                cloned.meta = cached.clone();
                cloned.meta_loaded = true;
            }
            return Some(cloned);
        }
        let cache = OUT_OF_SCOPE_CACHE.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
        if let Ok(map) = cache.lock()
            && let Some((ts, cached)) = map.get(path)
            && ts.elapsed() < Duration::from_secs(3)
        {
            return cached.clone().map(|mut it| {
                it.starred = self.deck.stars.contains(&it.rel_key);
                it
            });
        }
        if !path.is_file() {
            if let Ok(mut map) = cache.lock() {
                map.insert(path.to_path_buf(), (Instant::now(), None));
            }
            return None;
        }
        let fs_meta = std::fs::metadata(path).ok()?;
        let mtime_secs = fs_meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let size_bytes = fs_meta.len();
        let meta = self
            .deck
            .meta_cache
            .get(&(path.to_path_buf(), mtime_secs, size_bytes))
            .cloned()
            .unwrap_or_else(|| extract_png_comfy_meta(path));
        let filename = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        let sess_folder = path
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or("Default")
            .to_string();
        let rel_key = format!("{sess_folder}/{filename}");
        let starred = self.deck.stars.contains(&rel_key);
        let in_trash = sess_folder == DECK_TRASH_DIR_NAME;
        let thumb_path = self
            .thumbs_dir
            .as_deref()
            .and_then(|td| lookup_cached_thumbnail(path, td, self.config.comfyui.thumb_px))
            .or_else(|| (size_bytes <= 150_000).then(|| path.to_path_buf()));
        let item = DeckItem {
            path: path.to_path_buf(),
            thumb_path,
            rel_key,
            session_folder: sess_folder,
            filename,
            mtime_secs,
            size_bytes,
            starred,
            in_trash,
            meta_loaded: true,
            meta,
        };
        if let Ok(mut map) = cache.lock() {
            if map.len() > 64 {
                map.clear();
            }
            map.insert(path.to_path_buf(), (Instant::now(), Some(item.clone())));
        }
        Some(item)
    }

    /// Returns the fallback prompt source when Matrix's dedicated prompt box is blank:
    /// Active Image Prompt first, then main Prompt text if non-empty, otherwise the latest Prompt Card.
    pub(crate) fn deck_matrix_fallback_prompt_source(
        &self,
        cx: &Context<Self>,
    ) -> Option<(String, &'static str)> {
        if let Some(ref active) = self.comfy.active_prompt
            && !active.trim().is_empty()
        {
            return Some((active.trim().to_string(), "Active Prompt"));
        }
        let draft = self.prompt.input.read(cx).value().trim().to_string();
        if !draft.is_empty() && !draft.starts_with('/') {
            return Some((draft, "Prompt"));
        }
        if let Some(card) = extract_latest_prompt_card(&self.turns) {
            return Some((card, "Latest Prompt Card"));
        }
        None
    }

    /// Returns the prompt text used for Matrix sweeps: custom Matrix prompt if non-empty,
    /// otherwise main Prompt text, otherwise the latest Prompt Card from the active session.
    pub(crate) fn deck_matrix_prompt_source(&self, cx: &Context<Self>) -> Option<(String, &'static str)> {
        let custom = self.deck.matrix_prompt_input.read(cx).value().trim().to_string();
        if !custom.is_empty() {
            return Some((custom, "Matrix Prompt"));
        }
        self.deck_matrix_fallback_prompt_source(cx)
    }

    /// Builds a [`MatrixRunSpec`] from the current Deck → Matrix UI selections.
    pub(crate) fn current_deck_matrix_spec(&self) -> Result<MatrixRunSpec, String> {
        match self.deck.matrix_axis {
            MatrixAxis::Seeds => Ok(MatrixRunSpec {
                axis: MatrixAxis::Seeds,
                values: Vec::new(),
                seed_count: self.deck.matrix_seed_count.clamp(2, 4),
            }),
            MatrixAxis::Workflows => {
                if self.deck.matrix_workflows.len() < 2 {
                    Err("Select at least 2 workflows to compare in Matrix".to_string())
                } else {
                    Ok(MatrixRunSpec {
                        axis: MatrixAxis::Workflows,
                        values: self.deck.matrix_workflows.clone(),
                        seed_count: 1,
                    })
                }
            }
            MatrixAxis::AspectRatios => {
                if self.deck.matrix_ars.len() < 2 {
                    Err("Select at least 2 aspect ratios to compare in Matrix".to_string())
                } else {
                    let resolved: Vec<String> = self
                        .deck
                        .matrix_ars
                        .iter()
                        .map(|tok| {
                            COMFY_DEFAULT_ASPECT_RATIOS
                                .iter()
                                .find(|r| r.starts_with(tok.as_str()))
                                .map(|r| (*r).to_string())
                                .unwrap_or_else(|| tok.clone())
                        })
                        .collect();
                    Ok(MatrixRunSpec {
                        axis: MatrixAxis::AspectRatios,
                        values: resolved,
                        seed_count: 1,
                    })
                }
            }
        }
    }

    /// Handles `/deck [grid | inspect | compare | matrix ... | trash | starred | all | session]`.
    pub(crate) fn handle_deck_slash_command(
        &mut self,
        raw_arg: &str,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let trimmed = raw_arg.trim();
        if !self.layout.collage_mode {
            self.set_collage_mode(true, cx);
        } else {
            self.refresh_deck_items_async(cx);
        }
        if trimmed.is_empty() {
            self.set_deck_view(DeckViewMode::Grid, cx);
            self.status_text = SharedString::from(format!(
                "Deck: Gallery ({} renders)",
                self.deck.items.len()
            ));
            cx.notify();
            return;
        }
        let mut parts = trimmed.splitn(2, char::is_whitespace);
        let sub = parts.next().unwrap_or("").trim().to_ascii_lowercase();
        let rest = parts.next().unwrap_or("").trim();

        match sub.as_str() {
            "gallery" | "grid" => {
                self.set_deck_view(DeckViewMode::Grid, cx);
                self.status_text = SharedString::from("Deck: Gallery");
            }
            "inspect" => {
                self.set_deck_view(DeckViewMode::Inspect, cx);
                self.status_text = SharedString::from("Deck: Inspect");
            }
            "compare" | "ab" | "a/b" => {
                self.set_deck_view(DeckViewMode::Compare, cx);
                self.status_text = SharedString::from("Deck: A/B Compare");
            }
            "web" | "word-web" | "constellation" => {
                self.open_word_in_deck_web(rest.to_string(), window, cx);
                return;
            }
            "spark" | "sparks" => {
                let cat = if rest.is_empty() {
                    self.lexicon.spark_category
                } else {
                    SparkCategory::parse(rest)
                };
                self.set_deck_view(DeckViewMode::Spark, cx);
                self.roll_lexicon_spark_board(cat, false, cx);
                return;
            }
            "trash" => {
                self.set_deck_scope(DeckScope::Trash, cx);
                self.set_deck_view(DeckViewMode::Grid, cx);
            }
            "favorites" | "favorite" | "fav" | "favs" | "starred" | "stars" => {
                self.set_deck_scope(DeckScope::Starred, cx);
                self.set_deck_view(DeckViewMode::Grid, cx);
            }
            "all" => {
                self.set_deck_scope(DeckScope::All, cx);
                self.set_deck_view(DeckViewMode::Grid, cx);
            }
            "session" => {
                self.set_deck_scope(DeckScope::Session, cx);
                self.set_deck_view(DeckViewMode::Grid, cx);
            }
            "matrix" | "batch" => {
                self.set_deck_view(DeckViewMode::Matrix, cx);
                if rest.is_empty() {
                    self.status_text = SharedString::from(
                        "Deck: Matrix — pick axis & run, or use /deck matrix seeds 3 | workflows 1,2 | ar 1:1,3:2",
                    );
                } else if let Some(spec) = parse_deck_matrix_args(rest) {
                    self.deck.matrix_axis = spec.axis;
                    match spec.axis {
                        MatrixAxis::Seeds => self.deck.matrix_seed_count = spec.seed_count,
                        MatrixAxis::Workflows => {
                            self.deck.matrix_workflows = spec
                                .values
                                .iter()
                                .map(|tok| {
                                    self.resolve_matrix_workflow_token(tok)
                                        .map(|w| w.stem)
                                        .unwrap_or_else(|| tok.clone())
                                })
                                .collect();
                        }
                        MatrixAxis::AspectRatios => self.deck.matrix_ars = spec.values.clone(),
                    }
                    self.deck.selects_dirty = true;
                    self.run_deck_matrix(spec, window, cx);
                    return;
                } else {
                    self.status_text = SharedString::from(
                        "Usage: /deck matrix seeds <2-4> | workflows <1,2> | ar <1:1,3:2>",
                    );
                }
            }
            _ => {
                self.status_text = SharedString::from(
                    "Usage: /deck [gallery | inspect | compare | matrix ... | trash | favorites | all | session]",
                );
            }
        }
        cx.notify();
    }

    /// Imports one or more external image files (or folders of images) into the current
    /// session's Deck Gallery folder, refreshes the Deck, updates the session's Active Image
    /// to the last imported image, and optionally arms chained Image Edit mode when a single
    /// image is dropped directly onto the Prompt pane.
    pub(crate) fn import_images_to_gallery_paths(
        &mut self,
        paths: &[PathBuf],
        arm_edit_if_single: bool,
        switch_to_gallery: bool,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> Vec<PathBuf> {
        let sess_name = self.active_session_name();
        let out_dir = self.config.comfyui.output_dir.clone();
        match import_images_into_session_gallery(&out_dir, &sess_name, paths) {
            Ok(imported) if imported.is_empty() => {
                self.status_text = SharedString::from(
                    "No supported images found (.png, .jpg, .jpeg, .webp)",
                );
                cx.notify();
                Vec::new()
            }
            Ok(imported) => {
                if self.deck.scope == DeckScope::Trash {
                    self.deck.scope = DeckScope::Session;
                }
                if switch_to_gallery && !self.deck.view.is_image_view() {
                    self.deck.view = DeckViewMode::Grid;
                }
                self.deck.selects_dirty = true;
                self.refresh_deck_items();
                self.refresh_predictive_sources();
                if !cfg!(test) {
                    self.refresh_deck_items_async(cx);
                }
                if let Some(last) = imported.last().cloned() {
                    self.set_active_comfy_image(Some(last.clone()), cx);
                    if let Some(idx) = self.deck.items.iter().position(|it| it.path == last) {
                        self.deck.selected_idx = Some(idx);
                    }
                    let fname = last
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("image")
                        .to_string();
                    if arm_edit_if_single
                        && imported.len() == 1
                        && let Some(w) = window
                    {
                        self.start_edit_image_from_path(last, w, cx);
                        self.status_text = SharedString::from(format!(
                            "Imported {fname} into Gallery — Image Edit primed"
                        ));
                    } else if imported.len() == 1 {
                        self.status_text = SharedString::from(format!(
                            "Imported {fname} into Gallery (Active Image)"
                        ));
                    } else {
                        self.status_text = SharedString::from(format!(
                            "Imported {} images into Gallery (Active Image: {fname})",
                            imported.len()
                        ));
                    }
                }
                cx.notify();
                imported
            }
            Err(err) => {
                self.status_text =
                    SharedString::from(format!("Could not import images into Gallery: {err}"));
                cx.notify();
                Vec::new()
            }
        }
    }

    /// Opens a native multi-file OS dialog to import one or more images into the current
    /// session's Deck Gallery.
    pub(crate) fn prompt_import_images_to_gallery(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(SharedString::from("Import Images into Deck Gallery")),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let _ = this.update_in(cx, |app, window, cx| {
                app.import_images_to_gallery_paths(&paths, false, true, Some(window), cx);
            });
        })
        .detach();
    }

    /// Handles OS file drops onto the Deck pane (Gallery / Inspect / Compare / Matrix).
    pub(crate) fn handle_external_drop_on_deck(
        &mut self,
        paths: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() {
            return;
        }
        self.import_images_to_gallery_paths(paths, false, true, Some(window), cx);
    }

    /// Handles OS file drops onto the Prompt pane:
    /// - Mode-aware image drop:
    ///   - When top bar is on `ModelBarMode::ComfyEdit` and a single image is dropped → imports
    ///     into session Gallery, sets Active Image, & arms chained ComfyUI Image Edit mode.
    ///   - Otherwise (LLM / Create / Upscale, or multi-image drop) → persists into session Gallery
    ///     & attaches image(s) to the Prompt's multimodal Vision strip (with 1-click Edit flip).
    /// - Non-image files → if inside attached Workspace, inserts relative path into Prompt;
    ///   if outside while a Workspace is attached, copies safely into Workspace & inserts path.
    pub(crate) fn handle_external_drop_on_prompt(
        &mut self,
        paths: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() {
            return;
        }
        let mut img_paths: Vec<PathBuf> = Vec::new();
        let mut other_paths: Vec<PathBuf> = Vec::new();
        for p in paths {
            if p.is_file() && is_supported_image_ext(p) {
                img_paths.push(p.clone());
            } else if p.is_dir() {
                let has_imgs = std::fs::read_dir(p)
                    .ok()
                    .into_iter()
                    .flatten()
                    .flatten()
                    .any(|e| e.path().is_file() && is_supported_image_ext(&e.path()));
                if has_imgs {
                    img_paths.push(p.clone());
                } else {
                    other_paths.push(p.clone());
                }
            } else if p.is_file() {
                other_paths.push(p.clone());
            }
        }

        if !img_paths.is_empty() {
            if self.layout.model_bar_mode == ModelBarMode::ComfyPose && other_paths.is_empty() {
                let mut combined = self.comfy.posing_source_images.clone();
                for p in &img_paths {
                    if combined.len() >= 4 {
                        break;
                    }
                    if !combined.contains(p) {
                        combined.push(p.clone());
                    }
                }
                self.start_pose_images_from_paths(&combined, window, cx);
            } else {
                let arm_comfy_edit = self.layout.model_bar_mode == ModelBarMode::ComfyEdit
                    && img_paths.len() == 1
                    && other_paths.is_empty()
                    && img_paths[0].is_file();
                if arm_comfy_edit {
                    self.import_images_to_gallery_paths(
                        &img_paths,
                        true,
                        false,
                        Some(window),
                        cx,
                    );
                } else {
                    self.attach_vision_images(&img_paths, Some(window), cx);
                }
            }
        }

        if !other_paths.is_empty() {
            let mut inserted_rels: Vec<String> = Vec::new();
            let ws_root = self.workspace.dir.clone();
            if let Some(root) = ws_root {
                let canon_root = std::fs::canonicalize(&root).unwrap_or(root.clone());
                let mut copied_any = false;
                for src in &other_paths {
                    if !src.is_file() {
                        continue;
                    }
                    if let Ok(canon_src) = std::fs::canonicalize(src)
                        && let Ok(rel) = canon_src.strip_prefix(&canon_root)
                    {
                        inserted_rels.push(rel.to_string_lossy().replace('\\', "/"));
                        continue;
                    }
                    if let Some(fname) = src.file_name().and_then(|s| s.to_str()) {
                        let stem = src
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("dropped");
                        let ext = src.extension().and_then(|s| s.to_str());
                        let mut dst = canon_root.join(fname);
                        let mut suffix = 2u32;
                        while dst.exists() {
                            dst = match ext {
                                Some(e) => canon_root.join(format!("{stem}_{suffix}.{e}")),
                                None => canon_root.join(format!("{stem}_{suffix}")),
                            };
                            suffix += 1;
                        }
                        if std::fs::copy(src, &dst).is_ok()
                            && let Ok(rel) = dst.strip_prefix(&canon_root)
                        {
                            copied_any = true;
                            inserted_rels.push(rel.to_string_lossy().replace('\\', "/"));
                        }
                    }
                }
                if copied_any {
                    self.refresh_workspace_files();
                    self.trigger_workspace_index_sync(cx);
                }
            }
            if !inserted_rels.is_empty() {
                let insert_str = inserted_rels.join(" ");
                self.prompt.input.update(cx, |ed, cx| {
                    let cur = ed.value().to_string();
                    let next = if cur.is_empty() || cur.ends_with([' ', '\n']) {
                        format!("{cur}{insert_str} ")
                    } else {
                        format!("{cur} {insert_str} ")
                    };
                    ed.set_value(next, window, cx);
                    ed.focus(window, cx);
                });
                self.status_text = SharedString::from(format!(
                    "Inserted {} file reference{} into Prompt",
                    inserted_rels.len(),
                    if inserted_rels.len() == 1 { "" } else { "s" }
                ));
                cx.notify();
            } else if img_paths.is_empty() {
                // No workspace attached: handle as Document drop so dropping a folder/file still works!
                self.handle_external_drop_on_doc(&other_paths, window, cx);
            }
        }
    }

    /// Handles OS file/folder drops onto the Document / Workspace pane:
    /// - Folder → attaches as the session's Workspace directory.
    /// - Images only (when no Workspace is attached) → imports into Deck Gallery & opens Deck.
    /// - Document/data files → opens directly if inside Workspace, or imports safely into the
    ///   attached Workspace (or attaches parent folder if no Workspace yet) and opens it.
    pub(crate) fn handle_external_drop_on_doc(
        &mut self,
        paths: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() {
            return;
        }
        // Single directory drop -> attach as Workspace directly
        if paths.len() == 1 && paths[0].is_dir() {
            let dir_str = paths[0].to_string_lossy().to_string();
            self.workspace.dir_input.update(cx, |inp, cx| {
                inp.set_value(dir_str, window, cx);
            });
            self.attach_workspace_from_input(window, cx);
            return;
        }

        // All images & no workspace attached -> import to Deck Gallery
        if self.workspace.dir.is_none()
            && paths.iter().all(|p| p.is_file() && is_supported_image_ext(p))
        {
            self.layout.collage_mode = true;
            self.persist_session_layout();
            self.import_images_to_gallery_paths(paths, false, true, Some(window), cx);
            return;
        }

        let files: Vec<PathBuf> = paths.iter().filter(|p| p.is_file()).cloned().collect();
        if files.is_empty() {
            return;
        }

        if self.workspace.dir.is_none() {
            // Attach the parent folder of the dropped file and open it
            if let Some(parent) = files[0].parent() {
                let dir_str = parent.to_string_lossy().to_string();
                self.workspace.dir_input.update(cx, |inp, cx| {
                    inp.set_value(dir_str, window, cx);
                });
                self.attach_workspace_from_input(window, cx);
                if let Some(fname) = files[0].file_name().and_then(|s| s.to_str()) {
                    self.open_workspace_doc(fname, Some(window), cx);
                }
            }
            return;
        }

        let Some(root) = self.workspace.dir.clone() else {
            return;
        };
        let canon_root = std::fs::canonicalize(&root).unwrap_or(root);
        let mut last_rel: Option<String> = None;
        let mut imported_count = 0usize;
        for src in &files {
            if let Ok(canon_src) = std::fs::canonicalize(src)
                && let Ok(rel) = canon_src.strip_prefix(&canon_root)
            {
                last_rel = Some(rel.to_string_lossy().replace('\\', "/"));
                continue;
            }
            if let Some(fname) = src.file_name().and_then(|s| s.to_str()) {
                let stem = src
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("imported");
                let ext = src.extension().and_then(|s| s.to_str());
                let mut dst = canon_root.join(fname);
                let mut suffix = 2u32;
                while dst.exists() {
                    dst = match ext {
                        Some(e) => canon_root.join(format!("{stem}_{suffix}.{e}")),
                        None => canon_root.join(format!("{stem}_{suffix}")),
                    };
                    suffix += 1;
                }
                if std::fs::copy(src, &dst).is_ok()
                    && let Ok(rel) = dst.strip_prefix(&canon_root)
                {
                    imported_count += 1;
                    last_rel = Some(rel.to_string_lossy().replace('\\', "/"));
                }
            }
        }
        if imported_count > 0 {
            self.refresh_workspace_files();
            self.trigger_workspace_index_sync(cx);
        }
        if let Some(rel) = last_rel {
            self.layout.doc_col_open = true;
            self.open_workspace_doc(&rel, Some(window), cx);
            self.persist_session_layout();
            if imported_count > 0 {
                self.status_text = SharedString::from(format!(
                    "Imported {imported_count} file{} into Workspace (opened {rel})",
                    if imported_count == 1 { "" } else { "s" }
                ));
            }
            cx.notify();
        }
    }

    /// Top-level Deck pane renderer (top-right quadrant of Collage layout).
    pub(crate) fn render_deck_pane(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let bg = theme.background;
        let border = theme.border;
        let drop_primary = theme.primary;

        let body = match self.deck.view {
            DeckViewMode::Grid => self.render_deck_grid(cx).into_any_element(),
            DeckViewMode::Inspect => self.render_deck_inspect(cx).into_any_element(),
            DeckViewMode::Compare => self.render_deck_compare(cx).into_any_element(),
            DeckViewMode::Matrix => self.render_deck_matrix(cx).into_any_element(),
            DeckViewMode::WordWeb => self.render_deck_word_web(cx).into_any_element(),
            DeckViewMode::Spark => self.render_deck_spark(cx).into_any_element(),
        };

        let show_floating_help = self.deck.view != DeckViewMode::WordWeb;

        div()
            .id("jinrai-deck-pane")
            .test_support()
            .track_focus(&self.deck.focus_handle)
            .capture_any_mouse_down(cx.listener(|this, _, _, _| {
                this.layout.active_pane = ActivePane::Deck;
            }))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(bg)
            .border_l_1()
            .border_color(border)
            .drag_over::<ExternalPaths>(move |style, _, _, _| {
                style
                    .border_2()
                    .border_color(drop_primary)
                    .bg(drop_primary.opacity(0.08))
            })
            .on_drop::<ExternalPaths>(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                this.handle_external_drop_on_deck(paths.paths(), window, cx);
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    if !this.deck.matrix_prompt_input.read(cx).focus_handle(cx).is_focused(window)
                        && !this.deck.web_search_input.read(cx).focus_handle(cx).is_focused(window)
                    {
                        this.deck.focus_handle.focus(window, cx);
                    }
                }),
            )
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                if this.handle_deck_keydown(ev, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .child(body)
            .when(show_floating_help, |el| {
                el.child(
                    div()
                        .absolute()
                        .bottom_2()
                        .right_3()
                        .rounded_md()
                        .bg(bg)
                        .child(
                            Button::new("deck-help-btn")
                                .outline()
                                .xsmall()
                                .icon(Icon::new(IconName::CircleQuestionMark))
                                .tooltip(sc_hint("Deck & Creative Views Guide (F1 • Alt+Shift+[ / Alt+Shift+])"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.show_deck_help_doc(window, cx);
                                })),
                        ),
                )
            })
    }

    fn render_deck_grid(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let border = theme.border;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let primary = theme.primary;
        let secondary = theme.secondary;
        let danger = theme.danger;
        let warning = theme.warning;
        let is_trash = self.deck.scope == DeckScope::Trash;

        let mut root = div()
            .id("jinrai-deck-grid")
            .test_support()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col();

        // Contextual Trash management bar — ONLY visible when Scope == Trash!
        if is_trash {
            let trash_bar = div()
                .id("jinrai-deck-trash-bar")
                .test_support()
                .px_3()
                .py_1p5()
                .bg(danger.opacity(0.08))
                .border_b_1()
                .border_color(danger.opacity(0.30))
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .text_base()
                        .text_color(fg)
                        .child(format!(
                            "Trash ({}) — recoverable until emptied",
                            self.deck.trash_count
                        )),
                )
                .when(self.deck.trash_count > 0, |row| {
                    if self.deck.confirm_empty_trash {
                        row.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    Button::new("deck-confirm-empty-trash")
                                        .danger()
                                        .large()
                                        .h(px(28.))
                                        .px_2()
                                        .icon(Icon::new(IconName::Flame))
                                        .label("Confirm Empty")
                                        .tooltip("Permanently delete all renders in Deck Trash")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.empty_deck_trash_confirmed(cx);
                                        })),
                                )
                                .child(
                                    Button::new("deck-cancel-empty-trash")
                                        .ghost()
                                        .large()
                                        .h(px(28.))
                                        .px_2()
                                        .label("Cancel")
                                        .tooltip("Keep renders in Deck Trash")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.deck.confirm_empty_trash = false;
                                            cx.notify();
                                        })),
                                ),
                        )
                    } else {
                        row.child(
                            Button::new("deck-empty-trash-btn")
                                .outline()
                                .large()
                                .h(px(28.))
                                .px_2()
                                .icon(Icon::new(IconName::Flame))
                                .label("Empty Trash")
                                .tooltip("Permanently delete all renders in Trash")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.deck.confirm_empty_trash = true;
                                    cx.notify();
                                })),
                        )
                    }
                });
            root = root.child(trash_bar);
        }

        if self.deck.loading && self.deck.items.is_empty() {
            return root.child(
                div()
                    .flex_1()
                    .p_4()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_base()
                    .text_color(muted_fg)
                    .child("Scanning renders…"),
            );
        }

        if self.deck.items.is_empty() {
            let empty_msg = match self.deck.scope {
                DeckScope::Session => "No renders in this session yet — render with /create-image, /render, or Deck → Matrix.",
                DeckScope::Starred => "No favorites in this session yet — click ★ on any render to save it here.",
                DeckScope::All => "No rendered images found in your ComfyUI output folder.",
                DeckScope::Trash => "Trash is empty for this session.",
            };
            return root.child(
                div()
                    .flex_1()
                    .p_4()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(
                        Icon::new(IconName::Images)
                            .large()
                            .text_color(muted_fg.opacity(0.6)),
                    )
                    .child(
                        div()
                            .text_base()
                            .text_color(muted_fg)
                            .child(empty_msg),
                    )
                    .when(!is_trash, |col| {
                        col.child(
                            Button::new("deck-empty-import-btn")
                                .outline()
                                .large()
                                .h(px(28.))
                                .px_2()
                                .icon(Icon::new(IconName::FilePlus))
                                .label("Import Images…")
                                .tooltip("Import one or more images into this session's Gallery\nOr drag & drop image files here")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.prompt_import_images_to_gallery(window, cx);
                                })),
                        )
                        .child(
                            div()
                                .text_base()
                                .text_color(muted_fg.opacity(0.8))
                                .child("or drag & drop PNG / JPG / WebP files here"),
                        )
                    }),
            );
        }

        let cols = self.deck_grid_cols();
        let stacked_entries = self.build_stacked_gallery_entries(&self.deck.items);
        let total_items = stacked_entries.len();
        let visible_count = total_items.min(self.deck.visible_limit);
        let visible_entries = &stacked_entries[..visible_count];
        let vp_cell = self.deck.grid_viewport_h.clone();
        let vw_cell = self.deck.grid_viewport_w.clone();
        let mut grid_rows = div()
            .id("jinrai-deck-grid-scroll")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.deck.scroll)
            .on_prepaint(move |bounds, window, _cx| {
                let prev_w = vw_cell.get();
                let new_w = f32::from(bounds.size.width);
                vp_cell.set(f32::from(bounds.size.height));
                vw_cell.set(new_w);
                let prev_cols = ((prev_w / 210.0).floor() as usize).clamp(2, 6);
                let new_cols = ((new_w / 210.0).floor() as usize).clamp(2, 6);
                if prev_w > 10.0 && prev_cols != new_cols {
                    window.refresh();
                }
            })
            .on_scroll(cx.listener(|this, _ev: &ScrollEvent, _, cx| {
                if this.sync_deck_scroll_state(cx) {
                    cx.notify();
                }
            }))
            .p_2()
            .pr_3()
            .flex()
            .flex_col()
            .gap_2();

        for (row_idx, chunk) in visible_entries.chunks(cols).enumerate() {
            let mut row = div().w_full().flex().flex_row().gap_2();
            for (col_idx, entry) in chunk.iter().enumerate() {
                let item = &entry.item;
                let stack_count = entry.stack_count;
                let has_forks = entry.has_forks;
                let is_expanded = entry.is_expanded;
                let is_stack_child = entry.is_stack_child;
                let item_path_stack = item.path.clone();
                let idx = row_idx * cols + col_idx;
                let is_a = self.deck.compare_a.as_ref() == Some(&item.path);
                let is_b = self.deck.compare_b.as_ref() == Some(&item.path);
                let is_selected = self.deck.selected_idx == Some(idx);
                let rel_key = item.rel_key.clone();
                let item_path_a = item.path.clone();
                let item_path_b = item.path.clone();
                let item_path_lb = item.path.clone();
                let item_path_ctx = item.path.clone();
                let item_path_restore = item.path.clone();
                let item_path_perm_del = item.path.clone();
                let item_path_trash = item.path.clone();
                let is_confirming_perm_del =
                    self.deck.confirm_delete_trash_path.as_ref() == Some(&item.path);
                let caption = if !item.meta.workflow.is_empty() {
                    item.meta.workflow.clone()
                } else {
                    item.filename.clone()
                };
                let dims = if item.meta.width > 0 && item.meta.height > 0 {
                    format!("{}×{}", item.meta.width, item.meta.height)
                } else {
                    String::new()
                };
                let card_border = if is_a || is_b {
                    primary
                } else if is_selected {
                    primary.opacity(0.65)
                } else if is_stack_child {
                    primary.opacity(0.42)
                } else {
                    border
                };

                let card = div()
                    .id(SharedString::from(format!("deck-card-{idx}")))
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .rounded_md()
                    .overflow_hidden()
                    .bg(secondary.opacity(0.55))
                    .border_1()
                    .border_color(card_border)
                    .hover(|s| s.border_color(primary))
                    .flex()
                    .flex_col()
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            this.open_image_context_menu(
                                item_path_ctx.clone(),
                                ev.position,
                                false,
                                window,
                                cx,
                            );
                            cx.stop_propagation();
                        }),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("deck-card-img-{idx}")))
                            .test_support()
                            .relative()
                            .w_full()
                            .h(px(136.))
                            .bg(theme.background)
                            .cursor_pointer()
                            .overflow_hidden()
                            .flex()
                            .items_center()
                            .justify_center()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                    // Single left-click is intentionally a no-op so it never
                                    // conflicts with double-click; double-click opens lightbox.
                                    if ev.click_count >= 2 {
                                        this.open_image_lightbox(item_path_lb.clone(), window, cx);
                                        cx.stop_propagation();
                                    }
                                }),
                            )
                            .child(if let Some(ref thumb) = item.thumb_path {
                                img(thumb.clone())
                                    .w_full()
                                    .h_full()
                                    .object_fit(gpui_kit::gpui::ObjectFit::Cover)
                                    .into_any_element()
                            } else {
                                div()
                                    .size_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        Icon::new(IconName::Image)
                                            .large()
                                            .text_color(muted_fg.opacity(0.4)),
                                    )
                                    .into_any_element()
                            })
                            .when(is_a || is_b, |el| {
                                let badge = match (is_a, is_b) {
                                    (true, true) => "A/B",
                                    (true, false) => "A",
                                    (false, true) => "B",
                                    _ => "",
                                };
                                el.child(
                                    div()
                                        .absolute()
                                        .top_1()
                                        .left_1()
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded_sm()
                                        .bg(primary)
                                        .text_base()
                                        .font_bold()
                                        .text_color(theme.primary_foreground)
                                        .child(badge),
                                )
                            })
                            .when(!is_trash && stack_count > 1, |el| {
                                let stack_tip = if is_expanded {
                                    format!("Collapse {stack_count}-step edit stack")
                                } else if has_forks {
                                    format!("Expand {stack_count}-step forked branch stack")
                                } else {
                                    format!("Expand {stack_count}-step edit stack")
                                };
                                el.child(
                                    div()
                                        .id(SharedString::from(format!("deck-stack-badge-{idx}")))
                                        .test_support()
                                        .absolute()
                                        .bottom_1()
                                        .left_1()
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded_sm()
                                        .bg(if is_expanded {
                                            primary
                                        } else {
                                            theme.background.opacity(0.86)
                                        })
                                        .border_1()
                                        .border_color(if is_expanded { primary } else { border })
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .gap_0p5()
                                        .tooltip(move |window, cx| {
                                            gpui_kit::component::tooltip::Tooltip::new(
                                                stack_tip.clone(),
                                            )
                                            .build(window, cx)
                                        })
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _, _, cx| {
                                                this.toggle_gallery_stack_expand(
                                                    item_path_stack.clone(),
                                                    cx,
                                                );
                                                cx.stop_propagation();
                                            }),
                                        )
                                        .child(
                                            Icon::new(if has_forks {
                                                IconName::GitBranch
                                            } else {
                                                IconName::Layers
                                            })
                                            .size(px(12.))
                                            .text_color(if is_expanded {
                                                theme.primary_foreground
                                            } else {
                                                primary
                                            }),
                                        )
                                        .child(
                                            div()
                                                .text_base()
                                                .font_semibold()
                                                .text_color(if is_expanded {
                                                    theme.primary_foreground
                                                } else {
                                                    fg
                                                })
                                                .child(format!("{stack_count}")),
                                        ),
                                )
                            })
                            .when(is_stack_child, |el| {
                                el.child(
                                    div()
                                        .absolute()
                                        .top_1()
                                        .left_1()
                                        .p_0p5()
                                        .rounded_sm()
                                        .bg(theme.background.opacity(0.82))
                                        .child(
                                            Icon::new(IconName::CornerDownRight)
                                                .size(px(12.))
                                                .text_color(primary),
                                        ),
                                )
                            }),
                    )
                    .child(
                        div()
                            .px_2()
                            .py_1()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_1()
                            .child(
                                div()
                                    .id(SharedString::from(format!("deck-card-inspect-{idx}")))
                                    .test_support()
                                    .flex_1()
                                    .min_w_0()
                                    .text_base()
                                    .text_color(fg)
                                    .truncate()
                                    .child(if dims.is_empty() {
                                        caption
                                    } else {
                                        format!("{caption} • {dims}")
                                    }),
                            )
                            .child(if item.in_trash {
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .gap_0p5()
                                    .child(
                                        Button::new(SharedString::from(format!("deck-restore-{idx}")))
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::RotateCcw))
                                            .tooltip("Restore render from Trash")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.restore_deck_item_path(&item_path_restore, cx);
                                            })),
                                    )
                                    .child({
                                        let btn = Button::new(SharedString::from(format!(
                                            "deck-perm-delete-{idx}"
                                        )))
                                        .xsmall()
                                        .icon(Icon::new(IconName::Flame))
                                        .tooltip(if is_confirming_perm_del {
                                            "Click again to permanently delete (cannot be undone)"
                                        } else {
                                            "Delete permanently from Trash (click twice to confirm)"
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if this.deck.confirm_delete_trash_path.as_ref()
                                                == Some(&item_path_perm_del)
                                            {
                                                this.delete_trashed_deck_item_path(
                                                    &item_path_perm_del,
                                                    cx,
                                                );
                                            } else {
                                                this.deck.confirm_empty_trash = false;
                                                this.deck.confirm_delete_trash_path =
                                                    Some(item_path_perm_del.clone());
                                                this.status_text = SharedString::from(
                                                    "Click the flame icon again to permanently delete this render",
                                                );
                                                cx.notify();
                                            }
                                        }));
                                        if is_confirming_perm_del {
                                            btn.danger()
                                        } else {
                                            btn.outline()
                                        }
                                    })
                                    .into_any_element()
                            } else {
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .gap_0p5()
                                    .child({
                                        let btn = Button::new(SharedString::from(format!("deck-star-{idx}")))
                                            .outline()
                                            .xsmall()
                                            .icon(
                                                Icon::new(if item.starred {
                                                    IconName::StarFill
                                                } else {
                                                    IconName::Star
                                                })
                                                .text_color(if item.starred {
                                                    warning
                                                } else {
                                                    muted_fg
                                                }),
                                            )
                                            .tooltip(if item.starred {
                                                "Remove from Favorites"
                                            } else {
                                                "Favorite render"
                                            })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.toggle_deck_star_by_key(&rel_key, cx);
                                            }));
                                        btn
                                    })
                                    .child({
                                        let is_a = self.deck.compare_a.as_ref() == Some(&item.path);
                                        let btn = Button::new(SharedString::from(format!(
                                            "deck-set-a-{idx}"
                                        )))
                                        .outline()
                                        .xsmall()
                                        .compact()
                                        .w_5()
                                        .p_0()
                                        .child(div().text_base().line_height(px(16.)).child("a"))
                                        .tooltip(if is_a {
                                            "Unassign Compare slot A"
                                        } else {
                                            "Assign as Compare slot A"
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.toggle_deck_compare_slot(
                                                false,
                                                item_path_a.clone(),
                                                false,
                                                cx,
                                            );
                                        }));
                                        if is_a { btn.primary() } else { btn }
                                    })
                                    .child({
                                        let is_b = self.deck.compare_b.as_ref() == Some(&item.path);
                                        let btn = Button::new(SharedString::from(format!(
                                            "deck-set-b-{idx}"
                                        )))
                                        .outline()
                                        .xsmall()
                                        .compact()
                                        .w_5()
                                        .p_0()
                                        .child(div().text_base().line_height(px(16.)).child("b"))
                                        .tooltip(if is_b {
                                            "Unassign Compare slot B"
                                        } else {
                                            "Assign as Compare slot B & open Compare"
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.toggle_deck_compare_slot(
                                                true,
                                                item_path_b.clone(),
                                                true,
                                                cx,
                                            );
                                        }));
                                        if is_b { btn.primary() } else { btn }
                                    })
                                    .child(
                                        Button::new(SharedString::from(format!("deck-trash-{idx}")))
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::Trash))
                                            .tooltip("Move render to Deck Trash (recoverable)")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.trash_deck_item_path(&item_path_trash, cx);
                                            })),
                                    )
                                    .into_any_element()
                            }),
                    );
                row = row.child(card);
            }
            // Pad incomplete final row so grid tiles stay equal width.
            for _ in chunk.len()..cols {
                row = row.child(div().flex_1().min_w_0());
            }
            grid_rows = grid_rows.child(row);
        }

        root.child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .w_full()
                .child(grid_rows)
                .child(Scrollbar::vertical(&self.deck.scroll)),
        )
    }

    fn render_deck_inspect(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let border = theme.border;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let secondary = theme.secondary;
        let warning = theme.warning;

        let Some(item) = self
            .deck
            .selected_idx
            .and_then(|i| self.deck.items.get(i))
            .or_else(|| self.deck.items.first())
            .cloned()
        else {
            return div()
                .id("jinrai-deck-inspect")
                .test_support()
                .flex_1()
                .p_4()
                .flex()
                .items_center()
                .justify_center()
                .text_base()
                .text_color(muted_fg)
                .child("Select any render in Gallery to inspect it.");
        };

        let rel_key = item.rel_key.clone();
        let path_lb = item.path.clone();
        let path_kobo = item.path.clone();
        let path_ctx = item.path.clone();
        let path_more = item.path.clone();
        let path_z_in = item.path.clone();
        let path_z_out = item.path.clone();
        let path_z_wheel = item.path.clone();
        let path_restore = item.path.clone();
        let path_perm_del = item.path.clone();
        let inspect_has_alpha = self
            .deck
            .alpha_cache
            .get(&item.path)
            .copied()
            .unwrap_or(false);
        let inspect_checkerboard = self
            .deck
            .inspect_checkerboard
            .unwrap_or(inspect_has_alpha);
        let is_confirming_inspect_del =
            self.deck.confirm_delete_trash_path.as_ref() == Some(&item.path);
        let item_for_pull = item.clone();
        let summary = item.summary_line();
        let prompt_text = item.meta.prompt_text.clone();
        let same_inspect_target =
            self.deck.inspect_zoom_path.as_deref() == Some(item.path.as_path());
        let inspect_natural = if item.meta.width > 0 && item.meta.height > 0 {
            Some((item.meta.width, item.meta.height))
        } else if same_inspect_target {
            self.deck.inspect_natural_size
        } else {
            None
        };
        let preview_src = if item.path.is_file() {
            Some(item.path.clone())
        } else {
            item.thumb_path.clone()
        };
        let inspect_zoom = if same_inspect_target {
            self.deck.inspect_zoom
        } else {
            1.0
        };
        let inspect_pan = if same_inspect_target {
            self.deck.inspect_pan
        } else {
            (0.0, 0.0)
        };
        let inspect_dragging = same_inspect_target && self.deck.inspect_drag.is_some();
        let inspect_zoom_label = if inspect_zoom <= 1.001 {
            "Fit".to_string()
        } else {
            format!("{}%", (inspect_zoom * 100.0).round() as u32)
        };
        let inspect_bounds_cell = self.deck.inspect_stage_bounds.clone();
        let inspect_bounds = self.deck.inspect_stage_bounds.get();
        let inspect_sw: f32 = inspect_bounds.size.width.into();
        let inspect_sh: f32 = inspect_bounds.size.height.into();
        let ctx_menu_open = self
            .overlays
            .image_context_menu
            .as_ref()
            .is_some_and(|m| m.from_inspect && m.path == item.path);

        div()
            .id("jinrai-deck-inspect")
            .test_support()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                if this.deck.inspect_drag.is_some() {
                    this.inspect_drag_move(ev, cx);
                    cx.stop_propagation();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.inspect_end_drag(cx);
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.inspect_end_drag(cx);
                }),
            )
            .child(
                // Streamlined Inspect action bar — core essentials + unified ⋯ menu
                div()
                    .px_2()
                    .py_1p5()
                    .bg(secondary.opacity(0.6))
                    .border_b_1()
                    .border_color(border)
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_1p5()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                Button::new("deck-inspect-back")
                                    .ghost()
                                    .large()
                                    .h(px(28.))
                                    .px_2()
                                    .label("← Gallery")
                                    .tooltip(sc_hint("Return to Deck Gallery (i • Alt+Shift+[ / Alt+Shift+])"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.set_deck_view(DeckViewMode::Grid, cx);
                                    })),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(fg)
                                    .truncate()
                                    .child(item.filename.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_1()
                            .when(!item.in_trash, |row| {
                                row.child(
                                    Button::new("deck-inspect-star")
                                        .outline()
                                        .xsmall()
                                        .icon(
                                            Icon::new(if item.starred {
                                                IconName::StarFill
                                            } else {
                                                IconName::Star
                                            })
                                            .text_color(if item.starred {
                                                warning
                                            } else {
                                                muted_fg
                                            }),
                                        )
                                        .tooltip(if item.starred {
                                            "Remove from Favorites (f)"
                                        } else {
                                            "Favorite render (f)"
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.toggle_deck_star_by_key(&rel_key, cx);
                                        })),
                                )
                                .child(
                                    Button::new("deck-inspect-pull")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Hand))
                                        .tooltip("Yank this render's ComfyUI prompt into Prompt (y)")
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.pull_deck_item_prompt(&item_for_pull, window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("deck-inspect-kobo-btn")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::PencilSparkles))
                                        .tooltip("Open in Kōbō (Inpaint Mask, Outpaint, Crop)")
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.open_kobo_studio(
                                                path_kobo.clone(),
                                                KoboTool::Mask,
                                                None,
                                                None,
                                                None,
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                                .child({
                                    let btn = Button::new("deck-inspect-more")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Ellipsis))
                                        .tooltip("Image actions (or right-click image)\nCopy, Active Directive, Edit, Inpaint, Cutout, Upscale, Compare, Trash")
                                        .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                                            this.open_image_context_menu(
                                                path_more.clone(),
                                                ev.position(),
                                                true,
                                                window,
                                                cx,
                                            );
                                        }));
                                    if ctx_menu_open { btn.primary() } else { btn }
                                })
                            })
                            .when(item.in_trash, |row| {
                                let row = row.child(
                                    Button::new("deck-inspect-restore")
                                        .primary()
                                        .large()
                                        .h(px(28.))
                                        .px_2()
                                        .icon(Icon::new(IconName::RotateCcw))
                                        .label("Restore")
                                        .tooltip("Restore this render from Deck Trash back to Gallery")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.restore_deck_item_path(&path_restore, cx);
                                        })),
                                );
                                if is_confirming_inspect_del {
                                    row.child(
                                        Button::new("deck-inspect-confirm-perm-delete")
                                            .danger()
                                            .large()
                                            .h(px(28.))
                                            .px_2()
                                            .icon(Icon::new(IconName::Flame))
                                            .label("Confirm Delete")
                                            .tooltip("Permanently delete this render from disk (cannot be undone)")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.delete_trashed_deck_item_path(
                                                    &path_perm_del,
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child(
                                        Button::new("deck-inspect-cancel-perm-delete")
                                            .ghost()
                                            .large()
                                            .h(px(28.))
                                            .px_2()
                                            .label("Cancel")
                                            .tooltip("Keep this render in Deck Trash")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.deck.confirm_delete_trash_path = None;
                                                cx.notify();
                                            })),
                                    )
                                } else {
                                    row.child(
                                        Button::new("deck-inspect-perm-delete")
                                            .outline()
                                            .large()
                                            .h(px(28.))
                                            .px_2()
                                            .icon(Icon::new(IconName::Flame))
                                            .label("Delete")
                                            .tooltip("Permanently delete this render from Deck Trash")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.deck.confirm_empty_trash = false;
                                                this.deck.confirm_delete_trash_path =
                                                    Some(path_perm_del.clone());
                                                cx.notify();
                                            })),
                                    )
                                }
                            }),
                    ),
            )
            .child(
                div()
                    .id("jinrai-deck-inspect-body")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .p_2()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child({
                        let is_zoomed =
                            inspect_zoom > 1.001 && inspect_sw > 20.0 && inspect_sh > 20.0;
                        let inspect_img_el = if let Some(src) = preview_src {
                            if is_zoomed {
                                let fit = Self::lightbox_fit_size(
                                    inspect_sw,
                                    inspect_sh,
                                    inspect_natural,
                                );
                                let disp_w = fit.0 * inspect_zoom;
                                let disp_h = fit.1 * inspect_zoom;
                                let pan = Self::lightbox_clamp_pan(
                                    inspect_pan,
                                    fit,
                                    (inspect_sw, inspect_sh),
                                    inspect_zoom,
                                );
                                let left = (inspect_sw - disp_w) * 0.5 + pan.0;
                                let top = (inspect_sh - disp_h) * 0.5 + pan.1;
                                img(src)
                                    .absolute()
                                    .left(px(left))
                                    .top(px(top))
                                    .w(px(disp_w))
                                    .h(px(disp_h))
                                    .object_fit(gpui_kit::gpui::ObjectFit::Contain)
                                    .into_any_element()
                            } else {
                                img(src)
                                    .size_full()
                                    .object_fit(gpui_kit::gpui::ObjectFit::Contain)
                                    .into_any_element()
                            }
                        } else {
                            div()
                                .text_base()
                                .text_color(muted_fg)
                                .child("Generating preview…")
                                .into_any_element()
                        };

                        div()
                            .id("deck-inspect-img")
                            .test_support()
                            .relative()
                            .flex_1()
                            .min_h(px(160.))
                            .w_full()
                            .when(!is_zoomed, |d| {
                                d.p_2().flex().items_center().justify_center()
                            })
                            .rounded_md()
                            .overflow_hidden()
                            .border_1()
                            .border_color(border)
                            .bg(theme.background)
                            .map(|d| {
                                if inspect_dragging {
                                    d.cursor_grabbing()
                                } else if inspect_zoom > 1.001 {
                                    d.cursor_grab()
                                } else {
                                    d.cursor_pointer()
                                }
                            })
                            .on_prepaint(move |b, window, _cx| {
                                let prev = inspect_bounds_cell.get();
                                inspect_bounds_cell.set(b);
                                if inspect_zoom > 1.001 {
                                    let dw: f32 = (b.size.width - prev.size.width).abs().into();
                                    let dh: f32 = (b.size.height - prev.size.height).abs().into();
                                    if dw > 1.0 || dh > 1.0 {
                                        window.refresh();
                                    }
                                }
                            })
                            .on_scroll(cx.listener(move |this, ev: &ScrollEvent, window, cx| {
                                let dy: f32 =
                                    ev.delta.pixel_delta(window.line_height()).y.into();
                                if dy.abs() > 0.01 {
                                    let factor = 1.004_f32.powf(dy.clamp(-160.0, 160.0));
                                    this.inspect_zoom_at(
                                        &path_z_wheel,
                                        inspect_natural,
                                        factor,
                                        Some(ev.position),
                                        cx,
                                    );
                                }
                                cx.stop_propagation();
                            }))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                    if ev.click_count >= 2 {
                                        this.open_image_lightbox(path_lb.clone(), window, cx);
                                        cx.stop_propagation();
                                    } else if this.deck.inspect_zoom > 1.001
                                        && this.deck.inspect_zoom_path.as_deref()
                                            == Some(path_lb.as_path())
                                    {
                                        this.inspect_start_drag(ev.position, cx);
                                        cx.stop_propagation();
                                    }
                                }),
                            )
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                    this.open_image_context_menu(
                                        path_ctx.clone(),
                                        ev.position,
                                        true,
                                        window,
                                        cx,
                                    );
                                    cx.stop_propagation();
                                }),
                            )
                            .when(inspect_checkerboard, |d| {
                                let tile_a: Hsla = rgb(0x2a2d34).into();
                                let tile_b: Hsla = rgb(0x3a3f4a).into();
                                d.child(
                                    gpui_kit::canvas(
                                        |_, _, _| (),
                                        move |bounds, (), window, _cx| {
                                            let cell = 14.0_f32;
                                            let x0: f32 = bounds.origin.x.into();
                                            let y0: f32 = bounds.origin.y.into();
                                            let w: f32 = bounds.size.width.into();
                                            let h: f32 = bounds.size.height.into();
                                            let cols = (w / cell).ceil().max(1.0) as usize;
                                            let rows = (h / cell).ceil().max(1.0) as usize;
                                            for r in 0..rows {
                                                let ry = y0 + (r as f32) * cell;
                                                let rh = ((y0 + h) - ry).min(cell).max(0.0);
                                                for c in 0..cols {
                                                    let rx = x0 + (c as f32) * cell;
                                                    let rw = ((x0 + w) - rx).min(cell).max(0.0);
                                                    let col = if (r + c) % 2 == 0 {
                                                        tile_a
                                                    } else {
                                                        tile_b
                                                    };
                                                    window.paint_quad(gpui_kit::fill(
                                                        gpui_kit::Bounds::new(
                                                            gpui_kit::point(px(rx), px(ry)),
                                                            gpui_kit::size(px(rw), px(rh)),
                                                        ),
                                                        col,
                                                    ));
                                                }
                                            }
                                        },
                                    )
                                    .absolute()
                                    .inset_0(),
                                )
                            })
                            .child(inspect_img_el)
                    })
                    .child(
                        div()
                            .id("deck-inspect-info-bar")
                            .test_support()
                            .flex_shrink_0()
                            .px_2p5()
                            .py_1p5()
                            .rounded_md()
                            .bg(secondary.opacity(0.65))
                            .border_1()
                            .border_color(border)
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_base()
                                    .text_color(fg)
                                    .child(summary),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child({
                                        let btn = Button::new("deck-inspect-checkerboard-btn")
                                            .xsmall()
                                            .icon(Icon::new(IconName::Grid2x2Plus))
                                            .tooltip(if inspect_checkerboard {
                                                "Hide transparency checkerboard backdrop"
                                            } else {
                                                "Show transparency checkerboard backdrop"
                                            })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.deck.inspect_checkerboard =
                                                    Some(!inspect_checkerboard);
                                                cx.notify();
                                            }));
                                        if inspect_checkerboard {
                                            btn.primary()
                                        } else {
                                            btn.outline()
                                        }
                                    })
                                    .child(
                                        Button::new("deck-inspect-zoom-out")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::ZoomOut))
                                            .tooltip("Zoom Out (Scroll Down • -)")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.inspect_zoom_at(
                                                    &path_z_out,
                                                    inspect_natural,
                                                    1.0 / 1.25,
                                                    None,
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child(
                                        Button::new("deck-inspect-zoom-in")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::ZoomIn))
                                            .tooltip("Zoom In (Scroll Up • +)")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.inspect_zoom_at(
                                                    &path_z_in,
                                                    inspect_natural,
                                                    1.25,
                                                    None,
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child(
                                        Button::new("deck-inspect-fit")
                                            .outline()
                                            .xsmall()
                                            .icon(Icon::new(IconName::Frame))
                                            .tooltip("Fit to Frame (0)")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.reset_inspect_zoom(cx);
                                            })),
                                    )
                                    .child(
                                        div()
                                            .id("deck-inspect-zoom-label")
                                            .test_support()
                                            .flex_shrink_0()
                                            .px_2()
                                            .py_0p5()
                                            .rounded_sm()
                                            .bg(theme.background)
                                            .border_1()
                                            .border_color(border)
                                            .text_base()
                                            .text_color(fg)
                                            .child(inspect_zoom_label),
                                    ),
                            ),
                    )
                    .when(!prompt_text.trim().is_empty(), |col| {
                        col.child(
                            div()
                                .relative()
                                .flex_shrink_0()
                                .w_full()
                                .child(
                                    div()
                                        .id("deck-inspect-prompt-scroll")
                                        .w_full()
                                        .max_h(px(120.))
                                        .overflow_y_scroll()
                                        .track_scroll(&self.deck.view_scroll)
                                        .px_2p5()
                                        .py_1p5()
                                        .pr_4()
                                        .rounded_md()
                                        .bg(secondary.opacity(0.35))
                                        .border_l_2()
                                        .border_color(theme.primary)
                                        .text_base()
                                        .text_color(fg.opacity(0.92))
                                        .child(prompt_text),
                                )
                                .child(Scrollbar::vertical(&self.deck.view_scroll)),
                        )
                    }),
            )
    }

    fn render_deck_compare(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let border = theme.border;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let primary = theme.primary;
        let secondary = theme.secondary;
        let warning = theme.warning;

        let item_a = self
            .deck
            .compare_a
            .as_deref()
            .and_then(|p| self.resolve_deck_item_by_path(p));
        let item_b = self
            .deck
            .compare_b
            .as_deref()
            .and_then(|p| self.resolve_deck_item_by_path(p));

        let diffs: Vec<DeckMetaDiffEntry> = match (&item_a, &item_b) {
            (Some(a), Some(b)) => diff_deck_items(a, b),
            _ => Vec::new(),
        };

        let render_slot = |slot_lbl: &'static str,
                           picker_kind: PickerKind,
                           trigger_id: &'static str,
                           placeholder: &'static str,
                           item: Option<&DeckItem>| {
            let mut box_el = div()
                .flex_1()
                .min_w_0()
                .h_full()
                .min_h_0()
                .rounded_md()
                .overflow_hidden()
                .border_1()
                .border_color(border)
                .bg(secondary.opacity(0.45))
                .flex()
                .flex_col();

            let picker_el = div().flex_1().min_w_0().child(
                self.render_picker_trigger(picker_kind, trigger_id, placeholder, true, cx),
            );

            if let Some(it) = item {
                let rel_key = it.rel_key.clone();
                let it_pull = it.clone();
                // Always prefer the full-resolution image in A/B Compare so fine details stay
                // razor-sharp when scaling up or maximizing the Deck/window.
                let preview = if it.path.is_file() {
                    Some(it.path.clone())
                } else {
                    it.thumb_path.clone()
                };
                box_el = box_el
                    .child(
                        div()
                            .flex_shrink_0()
                            .px_2()
                            .py_1()
                            .border_b_1()
                            .border_color(border)
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_1()
                            .child(picker_el)
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        Button::new(SharedString::from(format!(
                                            "deck-cmp-star-{slot_lbl}"
                                        )))
                                        .outline()
                                        .xsmall()
                                        .icon(
                                            Icon::new(if it.starred {
                                                IconName::StarFill
                                            } else {
                                                IconName::Star
                                            })
                                            .text_color(if it.starred {
                                                warning
                                            } else {
                                                muted_fg
                                            }),
                                        )
                                        .tooltip(if it.starred {
                                            format!("Remove {slot_lbl} from Favorites")
                                        } else {
                                            format!("Favorite {slot_lbl}")
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.toggle_deck_star_by_key(&rel_key, cx);
                                        })),
                                    )
                                    .child(
                                        Button::new(SharedString::from(format!(
                                            "deck-cmp-pull-{slot_lbl}"
                                        )))
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Hand))
                                        .tooltip(format!("Yank slot {slot_lbl} prompt into Prompt"))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.pull_deck_item_prompt(&it_pull, window, cx);
                                        })),
                                    )
                                    .child({
                                        let is_slot_b = slot_lbl == "B";
                                        Button::new(SharedString::from(format!(
                                            "deck-cmp-clear-{slot_lbl}"
                                        )))
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::X))
                                        .tooltip(format!("Unassign Compare slot {slot_lbl}"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.clear_deck_compare_slot(is_slot_b, cx);
                                        }))
                                    }),
                            ),
                    )
                    .child({
                        let path_cmp_lb = it.path.clone();
                        let path_cmp_ctx = it.path.clone();
                        div()
                            .id(SharedString::from(format!("deck-cmp-img-{slot_lbl}")))
                            .test_support()
                            .flex_1()
                            .min_h(px(160.))
                            .w_full()
                            .overflow_hidden()
                            .bg(theme.background)
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_center()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                    if ev.click_count >= 2 {
                                        this.open_image_lightbox(path_cmp_lb.clone(), window, cx);
                                        cx.stop_propagation();
                                    }
                                }),
                            )
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                    this.open_image_context_menu(
                                        path_cmp_ctx.clone(),
                                        ev.position,
                                        false,
                                        window,
                                        cx,
                                    );
                                    cx.stop_propagation();
                                }),
                            )
                            .child(if let Some(src) = preview {
                                img(src)
                                    .size_full()
                                    .object_fit(gpui_kit::gpui::ObjectFit::Contain)
                                    .into_any_element()
                            } else {
                                div()
                                    .text_base()
                                    .text_color(muted_fg)
                                    .child("Generating preview…")
                                    .into_any_element()
                            })
                    });
            } else {
                box_el = box_el
                    .child(
                        div()
                            .flex_shrink_0()
                            .px_2()
                            .py_1()
                            .border_b_1()
                            .border_color(border)
                            .flex()
                            .items_center()
                            .child(picker_el),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_h(px(160.))
                            .w_full()
                            .p_3()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_base()
                            .text_color(muted_fg)
                            .child(format!("Pick {slot_lbl} from dropdown above or Gallery")),
                    );
            }
            box_el
        };

        div()
            .id("jinrai-deck-compare")
            .test_support()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .px_2()
                    .py_1p5()
                    .bg(secondary.opacity(0.6))
                    .border_b_1()
                    .border_color(border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .text_color(fg)
                            .child("A / B Compare"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new("deck-compare-vision-btn")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::Eye))
                                    .tooltip("Compare A & B with Vision LLM (/compare)")
                                    .disabled(item_a.is_none() || item_b.is_none())
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.run_deck_compare_in_vision(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("deck-compare-swap")
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::ArrowLeftRight))
                                    .tooltip("Swap Compare slots A ↔ B")
                                    .disabled(item_a.is_none() && item_b.is_none())
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.swap_deck_compare(cx);
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .id("jinrai-deck-compare-body")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .p_2()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_h(px(200.))
                            .w_full()
                            .flex()
                            .flex_row()
                            .gap_2()
                            .child(render_slot(
                                "A",
                                PickerKind::DeckCompareA,
                                "deck-cmp-pick-a",
                                "Pick A…",
                                item_a.as_ref(),
                            ))
                            .child(render_slot(
                                "B",
                                PickerKind::DeckCompareB,
                                "deck-cmp-pick-b",
                                "Pick B…",
                                item_b.as_ref(),
                            )),
                    )
                    .child({
                        let mut diff_box = div()
                            .id("jinrai-deck-compare-diff")
                            .test_support()
                            .w_full()
                            .max_h(px(164.))
                            .overflow_y_scroll()
                            .track_scroll(&self.deck.view_scroll)
                            .p_2()
                            .pr_4()
                            .rounded_md()
                            .bg(secondary.opacity(0.55))
                            .border_1()
                            .border_color(border)
                            .flex()
                            .flex_col()
                            .gap_1();

                        if item_a.is_none() || item_b.is_none() {
                            diff_box = diff_box.child(
                                div()
                                    .text_base()
                                    .text_color(muted_fg)
                                    .child("Pick both A and B from Gallery (or run a Matrix sweep) to diff parameters."),
                            );
                        } else if diffs.is_empty() {
                            diff_box = diff_box.child(
                                div()
                                    .text_base()
                                    .text_color(muted_fg)
                                    .child("All recorded workflow & sampler metadata matches."),
                            );
                        } else {
                            diff_box = diff_box.child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(primary)
                                    .child(format!("Differences ({})", diffs.len())),
                            );
                            for entry in &diffs {
                                diff_box = diff_box.child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .flex_row()
                                        .items_start()
                                        .gap_2()
                                        .text_base()
                                        .child(
                                            div()
                                                .w(px(90.))
                                                .flex_shrink_0()
                                                .font_semibold()
                                                .text_color(muted_fg)
                                                .child(entry.field),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .text_color(fg)
                                                .child(format!("A: {}", entry.left)),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .text_color(fg)
                                                .child(format!("B: {}", entry.right)),
                                        ),
                                );
                            }
                        }
                        div()
                            .relative()
                            .flex_shrink_0()
                            .w_full()
                            .child(diff_box)
                            .child(Scrollbar::vertical(&self.deck.view_scroll))
                    }),
            )
    }

    fn render_deck_matrix(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let border = theme.border;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let primary = theme.primary;
        let secondary = theme.secondary;
        let prompt_src = self.deck_matrix_prompt_source(cx);
        let comfy_busy = self.comfy.busy;
        let menu_open = self.deck.matrix_menu_open;
        let bounds_cell = self.deck.matrix_trigger_bounds.clone();

        let inline_axis_control = match self.deck.matrix_axis {
            MatrixAxis::Seeds => {
                let count = self.deck.matrix_seed_count.clamp(2, 4);
                let can_dec = count > 2;
                let can_inc = count < 4;
                div()
                    .id("deck-matrix-seed-stepper")
                    .test_support()
                    .h(px(28.))
                    .px_1()
                    .rounded_md()
                    .bg(theme.background)
                    .border_1()
                    .border_color(theme.input)
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .id("deck-mx-seed-dec")
                            .test_support()
                            .w(px(22.))
                            .h(px(22.))
                            .rounded_sm()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_base()
                            .font_semibold()
                            .text_color(if can_dec { fg } else { muted_fg.opacity(0.4) })
                            .when(can_dec, |el| {
                                el.cursor_pointer()
                                    .hover(|s| s.bg(theme.list_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.deck.matrix_seed_count =
                                            this.deck.matrix_seed_count.saturating_sub(1).max(2);
                                        cx.notify();
                                    }))
                            })
                            .child("−"),
                    )
                    .child(
                        div()
                            .id("deck-mx-seed-val")
                            .test_support()
                            .min_w(px(22.))
                            .text_base()
                            .font_semibold()
                            .text_color(fg)
                            .flex()
                            .justify_center()
                            .child(format!("{count}")),
                    )
                    .child(
                        div()
                            .id("deck-mx-seed-inc")
                            .test_support()
                            .w(px(22.))
                            .h(px(22.))
                            .rounded_sm()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_base()
                            .font_semibold()
                            .text_color(if can_inc { fg } else { muted_fg.opacity(0.4) })
                            .when(can_inc, |el| {
                                el.cursor_pointer()
                                    .hover(|s| s.bg(theme.list_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.deck.matrix_seed_count =
                                            (this.deck.matrix_seed_count + 1).min(4);
                                        cx.notify();
                                    }))
                            })
                            .child("+"),
                    )
                    .into_any_element()
            }
            MatrixAxis::Workflows | MatrixAxis::AspectRatios => {
                let (summary, is_empty) = match self.deck.matrix_axis {
                    MatrixAxis::Workflows => {
                        if self.comfy.workflows.is_empty() {
                            ("No workflows".to_string(), true)
                        } else if self.deck.matrix_workflows.is_empty() {
                            ("Select 2–4 workflows…".to_string(), true)
                        } else {
                            (self.deck.matrix_workflows.join(", "), false)
                        }
                    }
                    MatrixAxis::AspectRatios => {
                        if self.deck.matrix_ars.is_empty() {
                            ("Select 2–4 ratios…".to_string(), true)
                        } else {
                            (self.deck.matrix_ars.join(", "), false)
                        }
                    }
                    MatrixAxis::Seeds => unreachable!(),
                };
                div()
                    .id("deck-matrix-multiselect-trigger")
                    .test_support()
                    .flex_1()
                    .min_w(px(120.))
                    .h(px(28.))
                    .px_2()
                    .rounded_md()
                    .bg(theme.background)
                    .border_1()
                    .border_color(if menu_open { primary } else { theme.input })
                    .hover(|s| s.border_color(primary))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_1p5()
                    .on_prepaint(move |bounds, _window, _cx| {
                        bounds_cell.set(bounds);
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.deck.matrix_menu_open = !this.deck.matrix_menu_open;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_base()
                            .truncate()
                            .text_color(if is_empty { muted_fg } else { fg })
                            .child(summary),
                    )
                    .child(
                        Icon::new(IconName::ChevronDown)
                            .xsmall()
                            .text_color(if menu_open { primary } else { muted_fg }),
                    )
                    .into_any_element()
            }
        };

        let custom_matrix_prompt = !self
            .deck
            .matrix_prompt_input
            .read(cx)
            .value()
            .trim()
            .is_empty();
        let fallback_src = self.deck_matrix_fallback_prompt_source(cx);
        let source_badge = match &prompt_src {
            Some((_, src)) => format!("Using {src}"),
            None => "No prompt yet".to_string(),
        };
        let fallback_preview = if !custom_matrix_prompt {
            fallback_src.as_ref().map(|(text, source)| {
                let snippet: String = text.chars().take(140).collect();
                let suffix = if text.chars().count() > 140 { "…" } else { "" };
                format!("Fallback ({source}): {snippet}{suffix}")
            })
        } else {
            None
        };

        div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(
                div()
                    .id("jinrai-deck-matrix")
                    .test_support()
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.deck.view_scroll)
                    .p_3()
                    .pr_4()
                    .flex()
                    .flex_col()
                    .gap_3()
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_base()
                            .font_semibold()
                            .text_color(fg)
                            .child("Sweep"),
                    )
                    .child(
                        div()
                            .id("deck-matrix-axis-wrap")
                            .w(px(142.))
                            .flex_shrink_0()
                            .tooltip(|window, cx| {
                                build_tooltip(
                                    "Sweep axis: Seeds • Workflows • Aspect Ratios",
                                    window,
                                    cx,
                                )
                            })
                            .child(
                                Select::new(&self.deck.matrix_axis_select)
                                    .id("deck-matrix-axis-select")
                                    .small()
                                    .text_base()
                                    .accessibility_label("Matrix sweep axis")
                                    .menu_width(self.select_menu_width(176.)),
                            ),
                    )
                    .child(inline_axis_control)
                    .child(
                        div().flex_shrink_0().ml_auto().child(
                            Button::new("deck-matrix-run-btn")
                                .primary()
                                .large()
                                .h(px(28.))
                                .px_2()
                                .icon(Icon::new(IconName::Paintbrush))
                                .label(if comfy_busy {
                                    "Queue Matrix"
                                } else {
                                    "Run Matrix"
                                })
                                .tooltip(if comfy_busy {
                                    "Queue batch sweep after current render (/deck matrix)"
                                } else {
                                    "Run batch sweep for selected axis (/deck matrix)"
                                })
                                .disabled(prompt_src.is_none())
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.deck.matrix_menu_open = false;
                                    match this.current_deck_matrix_spec() {
                                        Ok(spec) => this.run_deck_matrix(spec, Some(window), cx),
                                        Err(msg) => {
                                            this.status_text = SharedString::from(msg);
                                            cx.notify();
                                        }
                                    }
                                })),
                        ),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_base()
                                            .font_semibold()
                                            .text_color(fg)
                                            .child("Prompt"),
                                    )
                                    .child(
                                        div()
                                            .id("deck-matrix-prompt-source")
                                            .test_support()
                                            .text_base()
                                            .text_color(if custom_matrix_prompt {
                                                primary
                                            } else {
                                                muted_fg
                                            })
                                            .child(source_badge),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        Button::new("deck-matrix-yank-btn")
                                            .outline()
                                            .xsmall()
                                            .disabled(fallback_src.is_none())
                                            .icon(Icon::new(IconName::Hand))
                                            .tooltip(if let Some((_, src)) = fallback_src.as_ref() {
                                                compact_tooltip(format!("Yank {src} into Matrix editor"))
                                            } else {
                                                "Yank Active Directive into Matrix editor (none yet)".to_string()
                                            })
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                if let Some((text, src)) =
                                                    this.deck_matrix_fallback_prompt_source(cx)
                                                {
                                                    this.deck.matrix_prompt_input.update(
                                                        cx,
                                                        |ta, cx| {
                                                            ta.set_value(text, window, cx);
                                                            ta.focus(window, cx);
                                                        },
                                                    );
                                                    this.status_text = SharedString::from(
                                                        format!("Yanked {src} into Matrix prompt"),
                                                    );
                                                    cx.notify();
                                                }
                                            })),
                                    )
                                    .when(custom_matrix_prompt, |row| {
                                        row.child(
                                            Button::new("deck-matrix-clear-btn")
                                                .outline()
                                                .xsmall()
                                                .icon(Icon::new(IconName::X))
                                                .tooltip("Clear custom Matrix prompt")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.deck.matrix_prompt_input.update(
                                                        cx,
                                                        |ta, cx| {
                                                            ta.set_value("", window, cx);
                                                        },
                                                    );
                                                    cx.notify();
                                                })),
                                        )
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .id("deck-matrix-prompt-wrap")
                            .test_support()
                            .w_full()
                            .h(px(108.))
                            .child(
                                Textarea::new(&self.deck.matrix_prompt_input)
                                    .aria_label("Matrix sweep prompt")
                                    .h_full()
                                    .w_full(),
                            ),
                    )
                    .when_some(fallback_preview, |col, fb| {
                        col.child(
                            div()
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .bg(secondary.opacity(0.45))
                                .border_1()
                                .border_color(border)
                                .text_base()
                                .text_color(muted_fg)
                                .child(fb),
                        )
                    }),
            )
            .child(
                div()
                    .text_base()
                    .text_color(muted_fg)
                    .child("CLI syntax: /deck matrix seeds 3  •  /deck matrix workflows 1,2  •  /deck matrix ar 1:1,3:2,16:9"),
            )
            .when_some(self.comfy.progress.as_ref(), |col, prog| {
                col.child(
                    div()
                        .px_2()
                        .py_1p5()
                        .rounded_md()
                        .bg(primary.opacity(0.12))
                        .border_1()
                        .border_color(primary.opacity(0.4))
                        .text_base()
                        .text_color(primary)
                        .child(if self.comfy.queue.is_empty() {
                            format!("Rendering: {}", prog.stage)
                        } else {
                            format!(
                                "Rendering: {} (+{} queued)",
                                prog.stage,
                                self.comfy.queue.len()
                            )
                        }),
                )
            })
            .when(
                self.deck.items.iter().any(|it| !it.in_trash),
                |col| {
                    let recent: Vec<DeckItem> = self
                        .deck
                        .items
                        .iter()
                        .filter(|it| !it.in_trash)
                        .take(6)
                        .cloned()
                        .collect();
                    let mut strip = div()
                        .id("deck-matrix-recent-strip")
                        .test_support()
                        .w_full()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5();
                    for (ri, item) in recent.into_iter().enumerate() {
                        let p_lb = item.path.clone();
                        let p_ctx = item.path.clone();
                        let src = item.thumb_path.clone().unwrap_or_else(|| item.path.clone());
                        strip = strip.child(
                            div()
                                .id(SharedString::from(format!("deck-matrix-recent-{ri}")))
                                .test_support()
                                .w(px(64.))
                                .h(px(64.))
                                .rounded_sm()
                                .overflow_hidden()
                                .border_1()
                                .border_color(border)
                                .hover(|s| s.border_color(primary))
                                .cursor_pointer()
                                .bg(theme.background)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                        if ev.click_count >= 2 {
                                            this.open_image_lightbox(p_lb.clone(), window, cx);
                                            cx.stop_propagation();
                                        }
                                    }),
                                )
                                .on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                        this.open_image_context_menu(
                                            p_ctx.clone(),
                                            ev.position,
                                            false,
                                            window,
                                            cx,
                                        );
                                        cx.stop_propagation();
                                    }),
                                )
                                .child(
                                    img(src)
                                        .size_full()
                                        .object_fit(gpui_kit::gpui::ObjectFit::Cover),
                                ),
                        );
                    }
                    col.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_base()
                                    .text_color(muted_fg)
                                    .child("Recent Renders (Double-click popover • Right-click menu)"),
                            )
                            .child(strip),
                    )
                },
            ),
            )
            .child(Scrollbar::vertical(&self.deck.view_scroll))
    }

    /// Floating multi-select checklist overlay anchored beneath the Deck → Matrix dropdown trigger
    /// for `Workflows` and `Aspect Ratios` (supports toggling 2–4 items without closing the menu).
    pub(crate) fn render_deck_matrix_multiselect_overlay(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let bounds = self.deck.matrix_trigger_bounds.get();
        let popup_w = f32::from(bounds.size.width).max(220.0).min(360.0);
        let anchor_pos = if bounds.size.width > px(0.) && bounds.size.height > px(0.) {
            point(bounds.origin.x, bounds.bottom() + px(4.))
        } else {
            point(px(640.), px(160.))
        };

        let is_workflows = self.deck.matrix_axis == MatrixAxis::Workflows;
        let selected_count = if is_workflows {
            self.deck.matrix_workflows.len()
        } else {
            self.deck.matrix_ars.len()
        };
        let header_text = if is_workflows {
            format!("Workflows ({selected_count}/4)")
        } else {
            format!("Aspect Ratios ({selected_count}/4)")
        };

        let mut list = div()
            .id("deck-matrix-multiselect-list")
            .w_full()
            .max_h(px(260.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_0p5();

        if is_workflows {
            if self.comfy.workflows.is_empty() {
                list = list.child(
                    div()
                        .px_2()
                        .py_2()
                        .text_base()
                        .text_color(theme.muted_foreground)
                        .child("No workflows installed"),
                );
            } else {
                for (i, wf) in self.comfy.workflows.iter().enumerate() {
                    let stem = wf.stem.clone();
                    let checked = self
                        .deck
                        .matrix_workflows
                        .iter()
                        .any(|w| w.eq_ignore_ascii_case(&stem));
                    let at_limit = !checked && self.deck.matrix_workflows.len() >= 4;
                    list = list.child(
                        div()
                            .id(SharedString::from(format!("deck-mx-opt-wf-{i}")))
                            .test_support()
                            .px_2()
                            .py_1()
                            .rounded_sm()
                            .flex()
                            .items_center()
                            .gap_2()
                            .when(!at_limit, |el| {
                                el.cursor_pointer()
                                    .hover(|s| s.bg(theme.list_hover))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(pos) = this
                                            .deck
                                            .matrix_workflows
                                            .iter()
                                            .position(|w| w.eq_ignore_ascii_case(&stem))
                                        {
                                            this.deck.matrix_workflows.remove(pos);
                                        } else if this.deck.matrix_workflows.len() < 4 {
                                            this.deck.matrix_workflows.push(stem.clone());
                                        }
                                        cx.notify();
                                    }))
                            })
                            .child(
                                div()
                                    .w(px(16.))
                                    .h(px(16.))
                                    .rounded_sm()
                                    .border_1()
                                    .border_color(if checked {
                                        theme.primary
                                    } else {
                                        theme.input
                                    })
                                    .bg(if checked {
                                        theme.primary
                                    } else {
                                        theme.background
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .when(checked, |el| {
                                        el.child(
                                            Icon::new(IconName::Check)
                                                .xsmall()
                                                .text_color(theme.primary_foreground),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_base()
                                    .truncate()
                                    .text_color(if at_limit {
                                        theme.muted_foreground.opacity(0.5)
                                    } else {
                                        theme.foreground
                                    })
                                    .child(format!("{}. {}", i + 1, wf.stem)),
                            ),
                    );
                }
            }
        } else {
            for (i, ar) in DECK_MATRIX_AR_OPTIONS.iter().enumerate() {
                let ar_s = (*ar).to_string();
                let checked = self
                    .deck
                    .matrix_ars
                    .iter()
                    .any(|a| a.eq_ignore_ascii_case(ar));
                let at_limit = !checked && self.deck.matrix_ars.len() >= 4;
                list = list.child(
                    div()
                        .id(SharedString::from(format!("deck-mx-opt-ar-{i}")))
                        .test_support()
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .flex()
                        .items_center()
                        .gap_2()
                        .when(!at_limit, |el| {
                            el.cursor_pointer()
                                .hover(|s| s.bg(theme.list_hover))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(pos) = this
                                        .deck
                                        .matrix_ars
                                        .iter()
                                        .position(|a| a.eq_ignore_ascii_case(&ar_s))
                                    {
                                        this.deck.matrix_ars.remove(pos);
                                    } else if this.deck.matrix_ars.len() < 4 {
                                        this.deck.matrix_ars.push(ar_s.clone());
                                    }
                                    cx.notify();
                                }))
                        })
                        .child(
                            div()
                                .w(px(16.))
                                .h(px(16.))
                                .rounded_sm()
                                .border_1()
                                .border_color(if checked { theme.primary } else { theme.input })
                                .bg(if checked {
                                    theme.primary
                                } else {
                                    theme.background
                                })
                                .flex()
                                .items_center()
                                .justify_center()
                                .when(checked, |el| {
                                    el.child(
                                        Icon::new(IconName::Check)
                                            .xsmall()
                                            .text_color(theme.primary_foreground),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_base()
                                .text_color(if at_limit {
                                    theme.muted_foreground.opacity(0.5)
                                } else {
                                    theme.foreground
                                })
                                .child(*ar),
                        ),
                );
            }
        }

        deferred(
            div()
                .id("deck-matrix-multiselect-backdrop")
                .test_support()
                .absolute()
                .inset_0()
                .occlude()
                .cursor_default()
                .on_scroll(|_, _, cx| cx.stop_propagation())
                .on_mouse_move(|_, _, cx| cx.stop_propagation())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.arm_pointer_release_shield(cx);
                        this.deck.matrix_menu_open = false;
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, _, _, cx| {
                        this.arm_pointer_release_shield(cx);
                        this.deck.matrix_menu_open = false;
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(|this, _, _, cx| {
                        this.arm_pointer_release_shield(cx);
                        this.deck.matrix_menu_open = false;
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.disarm_pointer_release_shield(cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_up(
                    MouseButton::Right,
                    cx.listener(|this, _, _, cx| {
                        this.disarm_pointer_release_shield(cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_up(
                    MouseButton::Middle,
                    cx.listener(|this, _, _, cx| {
                        this.disarm_pointer_release_shield(cx);
                        cx.stop_propagation();
                    }),
                )
                .child(
                    anchored()
                        .position(anchor_pos)
                        .anchor(Anchor::TopLeft)
                        .snap_to_window()
                        .child(
                            div()
                                .id("deck-matrix-multiselect-popover")
                                .test_support()
                                .occlude()
                                .w(px(popup_w))
                                .p_2()
                                .rounded_md()
                                .bg(theme.popover)
                                .border_1()
                                .border_color(theme.border)
                                .shadow_lg()
                                .flex()
                                .flex_col()
                                .gap_1p5()
                                .on_scroll(|_, _, cx| cx.stop_propagation())
                                .on_mouse_move(|_, _, cx| cx.stop_propagation())
                                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                    cx.stop_propagation();
                                })
                                .on_mouse_down(MouseButton::Right, |_, _, cx| {
                                    cx.stop_propagation();
                                })
                                .on_mouse_down(MouseButton::Middle, |_, _, cx| {
                                    cx.stop_propagation();
                                })
                                .on_mouse_up(MouseButton::Left, |_, _, cx| {
                                    cx.stop_propagation();
                                })
                                .on_mouse_up(MouseButton::Right, |_, _, cx| {
                                    cx.stop_propagation();
                                })
                                .on_mouse_up(MouseButton::Middle, |_, _, cx| {
                                    cx.stop_propagation();
                                })
                                .child(
                                    div()
                                        .px_1()
                                        .pb_1()
                                        .border_b_1()
                                        .border_color(theme.border)
                                        .text_base()
                                        .font_semibold()
                                        .text_color(theme.muted_foreground)
                                        .child(header_text),
                                )
                                .child(list),
                        ),
                ),
        )
        .with_priority(90)
    }

    /// Full-pane Interactive 2D Radial Constellation Word-Web inside the Deck (`Word-Web` view).
    pub(crate) fn render_deck_word_web(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let primary = theme.primary;
        let border_col = theme.border;
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let bg = theme.background;
        let secondary = theme.secondary;

        let has_store = self.lexicon.store.is_some();
        let constellation = &self.lexicon.web_constellation;
        let seed_word = constellation.seed.clone();

        // Top controls bar: inline seed search + Fresh leaps + Texture dropdown
        let top_bar = div()
            .flex_shrink_0()
            .w_full()
            .px_2p5()
            .py_1p5()
            .bg(secondary.opacity(0.45))
            .border_b_1()
            .border_color(border_col)
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .min_w(px(160.))
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(Icon::new(IconName::Search).xsmall().text_color(muted_fg))
                    .child(
                        div()
                            .id("deck-web-search-input")
                            .test_support()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.deck.web_search_input).text_base()),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_2p5()
                    .when(!constellation.spokes.is_empty(), |row| {
                        row.child(
                            div()
                                .id("deck-web-reshuffle")
                                .test_support()
                                .cursor_pointer()
                                .text_base()
                                .text_color(primary)
                                .hover(|s| s.underline())
                                .tooltip(|window, cx| {
                                    build_tooltip(
                                        "Sample fresh associative leaps (no alphabetical bias)",
                                        window,
                                        cx,
                                    )
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.reshuffle_lexicon_word_web(cx);
                                        cx.stop_propagation();
                                    }),
                                )
                                .child("↻ Fresh leaps"),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(div().text_base().text_color(muted_fg).child("Texture"))
                            .child(
                                div()
                                    .id("deck-web-texture-wrap")
                                    .w(px(126.))
                                    .tooltip(|window, cx| {
                                        build_tooltip(
                                            "Bias Word-Web constellation\nAll • Visual • Tactile • Atmospheric • Archaic",
                                            window,
                                            cx,
                                        )
                                    })
                                    .child(
                                        Select::new(&self.lexicon.texture_select)
                                            .id("deck-web-texture-select")
                                            .small()
                                            .text_base()
                                            .accessibility_label("Sensory texture")
                                            .menu_width(self.select_menu_width(172.)),
                                    ),
                            ),
                    ),
            );

        let mut root = div()
            .id("jinrai-deck-word-web")
            .test_support()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .child(top_bar);

        if !has_store {
            return root.child(
                div()
                    .flex_1()
                    .p_4()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .text_color(fg)
                            .child("Offline Lexicon not installed yet"),
                    )
                    .child(
                        div()
                            .text_base()
                            .text_color(muted_fg)
                            .child(sc_hint("Press Alt+L to install the Core or Full dictionary pack and unlock Word-Web.")),
                    ),
            );
        }

        if constellation.spokes.is_empty() {
            let starters = ["storm", "lantern", "velvet", "horizon", "ember", "echo"];
            return root.child(
                div()
                    .id("deck-web-empty")
                    .test_support()
                    .flex_1()
                    .p_4()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .text_color(fg)
                            .child("Associative Word-Web Constellation"),
                    )
                    .child(
                        div()
                            .text_base()
                            .text_color(muted_fg)
                            .child("Type any seed word above — or launch from a starter word:"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_center()
                            .gap_2()
                            .children(starters.into_iter().map(|w| {
                                let ws = w.to_string();
                                div()
                                    .id(SharedString::from(format!("deck-web-starter-{w}")))
                                    .cursor_pointer()
                                    .px_3()
                                    .py_1()
                                    .rounded_full()
                                    .bg(secondary.opacity(0.8))
                                    .border_1()
                                    .border_color(border_col)
                                    .hover(|s| s.border_color(primary).text_color(primary))
                                    .text_base()
                                    .font_semibold()
                                    .text_color(fg)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, window, cx| {
                                            this.open_word_in_deck_web(ws.clone(), Some(window), cx);
                                            cx.stop_propagation();
                                        }),
                                    )
                                    .child(w)
                            })),
                    ),
            );
        }

        // Clickable history breadcrumb row
        let mut trail_row = div()
            .id("deck-web-trail")
            .test_support()
            .flex_shrink_0()
            .w_full()
            .px_2p5()
            .py_1()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1();

        for (hist_i, past_word) in self.lexicon.history.iter().enumerate() {
            trail_row = trail_row
                .child(
                    div()
                        .id(SharedString::from(format!("deck-web-trail-{hist_i}")))
                        .cursor_pointer()
                        .text_base()
                        .text_color(muted_fg)
                        .hover(|s| s.text_color(primary).underline())
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                this.jump_lexicon_history(hist_i, window, cx);
                                if let Some(cur) = this.active_lexicon_word() {
                                    this.deck.web_search_input.update(cx, |inp, cx| {
                                        inp.set_value(cur, window, cx);
                                    });
                                }
                                this.refresh_lexicon_word_web();
                                cx.notify();
                                cx.stop_propagation();
                            }),
                        )
                        .child(past_word.clone()),
                )
                .child(div().text_base().text_color(muted_fg.opacity(0.6)).child("›"));
        }
        trail_row = trail_row.child(
            div()
                .text_base()
                .font_semibold()
                .text_color(primary)
                .child(seed_word.clone()),
        );

        // Adaptive canvas dimensions from measured Deck viewport (fallback to doc_width)
        let (meas_w, meas_h) = self.deck.web_viewport_size.get();
        let canvas_w = if meas_w > 120.0 {
            meas_w
        } else {
            (self.layout.doc_width - 24.0).clamp(360.0, 1600.0)
        };
        let canvas_h = if meas_h > 120.0 { meas_h } else { 320.0 };
        let ui_px: f32 = cx.theme().font_size.into();

        let layout = layout_word_web_constellation(&constellation, canvas_w, canvas_h, ui_px);
        let cx_p = layout.seed_x;
        let cy_p = layout.seed_y;
        let rx1 = layout.rx1;
        let ry1 = layout.ry1;
        let rx2 = layout.rx2;
        let ry2 = layout.ry2;

        let selected_word = self
            .lexicon
            .web_nodes
            .get(self.lexicon.selected_idx)
            .map(|n| n.word.clone());
        let hovered_word = self.lexicon.web_hover_word.as_ref().map(|(w, _, _)| w.clone());
        let focus_word = hovered_word.clone().or_else(|| selected_word.clone());

        struct SpokePos {
            word: String,
            gloss: Option<String>,
            texture_match: bool,
            flat_idx: usize,
            x: f32,
            y: f32,
            w: f32,
            h: f32,
            highlighted: bool,
            leaves: Vec<LeafPos>,
        }
        struct LeafPos {
            word: String,
            via: String,
            gloss: Option<String>,
            texture_match: bool,
            flat_idx: usize,
            x: f32,
            y: f32,
            w: f32,
            h: f32,
            highlighted: bool,
        }

        let positioned_spokes: Vec<SpokePos> = layout
            .spokes
            .into_iter()
            .map(|sp| {
                let mut any_leaf_focused = false;
                let leaves: Vec<LeafPos> = sp
                    .leaves
                    .into_iter()
                    .map(|lf| {
                        let leaf_hi = focus_word
                            .as_deref()
                            .is_some_and(|fw| fw.eq_ignore_ascii_case(&lf.word));
                        if leaf_hi {
                            any_leaf_focused = true;
                        }
                        LeafPos {
                            word: lf.word,
                            via: lf.via,
                            gloss: lf.gloss,
                            texture_match: lf.texture_match,
                            flat_idx: lf.flat_idx,
                            x: lf.x,
                            y: lf.y,
                            w: lf.w,
                            h: lf.h,
                            highlighted: leaf_hi,
                        }
                    })
                    .collect();
                let spoke_hi = any_leaf_focused
                    || focus_word
                        .as_deref()
                        .is_some_and(|fw| fw.eq_ignore_ascii_case(&sp.word));
                SpokePos {
                    word: sp.word,
                    gloss: sp.gloss,
                    texture_match: sp.texture_match,
                    flat_idx: sp.flat_idx,
                    x: sp.x,
                    y: sp.y,
                    w: sp.w,
                    h: sp.h,
                    highlighted: spoke_hi,
                    leaves,
                }
            })
            .collect();

        let edges: Vec<(f32, f32, f32, f32, bool, bool)> = {
            let mut v = Vec::new();
            for sp in &positioned_spokes {
                v.push((cx_p, cy_p, sp.x, sp.y, sp.highlighted, true));
                for lf in &sp.leaves {
                    v.push((sp.x, sp.y, lf.x, lf.y, lf.highlighted || sp.highlighted, false));
                }
            }
            v
        };

        let edge_layer = gpui_kit::canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let ox: f32 = bounds.origin.x.into();
                let oy: f32 = bounds.origin.y.into();

                for (rx, ry, alpha) in [(rx1, ry1, 0.22f32), (rx2, ry2, 0.14f32)] {
                    let mut ring = gpui_kit::PathBuilder::stroke(px(1.0));
                    let segs = 48usize;
                    for s in 0..=segs {
                        let a = (s as f32) * (2.0 * PI / segs as f32);
                        let p = point(px(ox + cx_p + rx * a.cos()), px(oy + cy_p + ry * a.sin()));
                        if s == 0 {
                            ring.move_to(p);
                        } else {
                            ring.line_to(p);
                        }
                    }
                    if let Ok(path) = ring.build() {
                        window.paint_path(path, border_col.opacity(alpha));
                    }
                }

                for &(x0, y0, x1, y1, hi, is_inner) in &edges {
                    let width = if hi {
                        if is_inner { 2.0 } else { 1.6 }
                    } else if is_inner {
                        1.4
                    } else {
                        1.0
                    };
                    let col = if hi {
                        primary.opacity(if is_inner { 0.85 } else { 0.72 })
                    } else {
                        border_col.opacity(if is_inner { 0.65 } else { 0.38 })
                    };
                    let mut pb = gpui_kit::PathBuilder::stroke(px(width));
                    pb.move_to(point(px(ox + x0), px(oy + y0)));
                    pb.line_to(point(px(ox + x1), px(oy + y1)));
                    if let Ok(path) = pb.build() {
                        window.paint_path(path, col);
                    }
                }
            },
        )
        .size_full();

        let vp_cell = self.deck.web_viewport_size.clone();
        let mut field = div()
            .id("deck-constellation-canvas")
            .test_support()
            .relative()
            .flex_1()
            .min_h(px(210.))
            .mx_2()
            .rounded_md()
            .bg(secondary.opacity(0.24))
            .border_1()
            .border_color(border_col.opacity(0.45))
            .overflow_hidden()
            .on_prepaint(move |bounds, window, _cx| {
                let w: f32 = bounds.size.width.into();
                let h: f32 = bounds.size.height.into();
                if w > 10.0 && h > 10.0 {
                    let (pw, ph) = vp_cell.get();
                    vp_cell.set((w, h));
                    if (w - pw).abs() > 2.0 || (h - ph).abs() > 2.0 {
                        window.refresh();
                    }
                }
            })
            .child(div().absolute().inset_0().child(edge_layer));

        // 2-hop outer leaf pills
        for sp in &positioned_spokes {
            for lf in &sp.leaves {
                let is_sel = lf.flat_idx == self.lexicon.selected_idx;
                let word_click = lf.word.clone();
                let word_ctx = lf.word.clone();
                let word_hover = lf.word.clone();
                let gloss_hover = lf.gloss.clone();
                let via_hover = lf.via.clone();
                let flat_idx = lf.flat_idx;
                field = field.child(
                    div()
                        .id(SharedString::from(format!("deck-web-node-{flat_idx}")))
                        .test_support()
                        .absolute()
                        .left(px(lf.x - lf.w * 0.5))
                        .top(px(lf.y - lf.h * 0.5))
                        .w(px(lf.w))
                        .h(px(lf.h))
                        .px_1p5()
                        .rounded_full()
                        .bg(if is_sel || lf.highlighted {
                            primary.opacity(0.20)
                        } else {
                            bg.opacity(0.94)
                        })
                        .border_1()
                        .border_color(if is_sel || lf.highlighted {
                            primary
                        } else if lf.texture_match {
                            primary.opacity(0.55)
                        } else {
                            border_col.opacity(0.70)
                        })
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                            if *hovered {
                                let gloss = gloss_hover
                                    .clone()
                                    .or_else(|| this.lookup_lexicon_gloss_cached(&word_hover));
                                this.lexicon.web_hover_word =
                                    Some((word_hover.clone(), gloss, Some(via_hover.clone())));
                                cx.notify();
                            }
                        }))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                if ev.click_count >= 2 {
                                    this.lexicon.replace_span = false;
                                    this.apply_lexicon_word(&word_click, window, cx);
                                } else {
                                    this.open_word_in_deck_web(
                                        word_click.clone(),
                                        Some(window),
                                        cx,
                                    );
                                }
                                cx.stop_propagation();
                            }),
                        )
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                                this.open_word_web_context_menu(
                                    word_ctx.clone(),
                                    false,
                                    ev.position,
                                    window,
                                    cx,
                                );
                                cx.stop_propagation();
                            }),
                        )
                        .child(
                            div()
                                .text_base()
                                .text_color(if lf.texture_match || is_sel || lf.highlighted {
                                    primary
                                } else {
                                    fg.opacity(0.88)
                                })
                                .truncate()
                                .child(lf.word.clone()),
                        ),
                );
            }
        }

        // 1-hop inner spoke pills
        for sp in &positioned_spokes {
            let is_sel = sp.flat_idx == self.lexicon.selected_idx;
            let word_click = sp.word.clone();
            let word_ctx = sp.word.clone();
            let word_hover = sp.word.clone();
            let gloss_hover = sp.gloss.clone();
            let flat_idx = sp.flat_idx;
            field = field.child(
                div()
                    .id(SharedString::from(format!("deck-web-node-{flat_idx}")))
                    .test_support()
                    .absolute()
                    .left(px(sp.x - sp.w * 0.5))
                    .top(px(sp.y - sp.h * 0.5))
                    .w(px(sp.w))
                    .h(px(sp.h))
                    .px_2()
                    .rounded_full()
                    .bg(if is_sel || sp.highlighted {
                        primary.opacity(0.24)
                    } else {
                        secondary.opacity(0.95)
                    })
                    .border_1()
                    .border_color(if is_sel || sp.highlighted {
                        primary
                    } else if sp.texture_match {
                        primary.opacity(0.75)
                    } else {
                        border_col
                    })
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        if *hovered {
                            let gloss = gloss_hover
                                .clone()
                                .or_else(|| this.lookup_lexicon_gloss_cached(&word_hover));
                            this.lexicon.web_hover_word = Some((word_hover.clone(), gloss, None));
                            cx.notify();
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            if ev.click_count >= 2 {
                                this.lexicon.replace_span = false;
                                this.apply_lexicon_word(&word_click, window, cx);
                            } else {
                                this.open_word_in_deck_web(word_click.clone(), Some(window), cx);
                            }
                            cx.stop_propagation();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            this.open_word_web_context_menu(
                                word_ctx.clone(),
                                false,
                                ev.position,
                                window,
                                cx,
                            );
                            cx.stop_propagation();
                        }),
                    )
                    .child(
                        div()
                            .text_base()
                            .font_semibold()
                            .text_color(if sp.texture_match || is_sel || sp.highlighted {
                                primary
                            } else {
                                fg
                            })
                            .truncate()
                            .child(sp.word.clone()),
                    ),
            );
        }

        // Center seed node
        let seed_w = layout.seed_w;
        let seed_h = layout.seed_h;
        let seed_insert = seed_word.clone();
        let seed_ctx = seed_word.clone();
        let seed_gloss = constellation.seed_gloss.clone();
        field = field.child(
            div()
                .id("deck-web-seed-node")
                .test_support()
                .absolute()
                .left(px(cx_p - seed_w * 0.5))
                .top(px(cy_p - seed_h * 0.5))
                .w(px(seed_w))
                .h(px(seed_h))
                .px_2p5()
                .rounded_full()
                .bg(primary.opacity(0.20))
                .border_2()
                .border_color(primary)
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_center()
                .tooltip(|window, cx| {
                    build_tooltip("Click to insert into Prompt", window, cx)
                })
                .on_hover(cx.listener({
                    let sw = seed_word.clone();
                    let sg = seed_gloss.clone();
                    move |this, hovered: &bool, _, cx| {
                        if *hovered {
                            this.lexicon.web_hover_word = Some((sw.clone(), sg.clone(), None));
                            cx.notify();
                        }
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.lexicon.replace_span = false;
                        this.apply_lexicon_word(&seed_insert, window, cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                        this.open_word_web_context_menu(
                            seed_ctx.clone(),
                            true,
                            ev.position,
                            window,
                            cx,
                        );
                        cx.stop_propagation();
                    }),
                )
                .child(
                    div()
                        .text_base()
                        .font_bold()
                        .text_color(fg)
                        .truncate()
                        .child(seed_word.clone()),
                ),
        );

        // Inspector strip at bottom: hovered/selected word + gloss
        let (insp_word, insp_gloss, insp_rel) =
            if let Some((ref w, ref g, ref via)) = self.lexicon.web_hover_word {
                (
                    w.clone(),
                    g.clone(),
                    via.as_ref()
                        .map(|v| format!("via {v}"))
                        .unwrap_or_else(|| {
                            if w.eq_ignore_ascii_case(&seed_word) {
                                "center".to_string()
                            } else {
                                "direct".to_string()
                            }
                        }),
                )
            } else if let Some(sel) = self.lexicon.web_nodes.get(self.lexicon.selected_idx) {
                (
                    sel.word.clone(),
                    sel.gloss_hint.clone(),
                    sel.via
                        .as_ref()
                        .map(|v| format!("via {v}"))
                        .unwrap_or_else(|| "direct".to_string()),
                )
            } else {
                (seed_word.clone(), seed_gloss, "center".to_string())
            };

        let inspector = div()
            .id("deck-web-inspector")
            .test_support()
            .flex_shrink_0()
            .w_full()
            .px_2p5()
            .py_1p5()
            .mt_1p5()
            .bg(secondary.opacity(0.45))
            .border_t_1()
            .border_color(border_col)
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_base()
                            .font_semibold()
                            .text_color(fg)
                            .child(insp_word),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_base()
                            .text_color(primary)
                            .child(format!("({insp_rel})")),
                    )
                    .when_some(insp_gloss, |row, g| {
                        row.child(
                            div()
                                .min_w_0()
                                .text_base()
                                .text_color(muted_fg)
                                .truncate()
                                .child(format!("— {g}")),
                        )
                    }),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_base()
                            .text_color(muted_fg)
                            .child("Click re-center · 2× insert"),
                    )
                    .child(
                        Button::new("deck-help-btn")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::CircleQuestionMark))
                            .tooltip(sc_hint("Deck & Word-Web Guide (F1 • Alt+Shift+[ / Alt+Shift+])"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.show_deck_help_doc(window, cx);
                            })),
                    ),
            );

        root = root.child(trail_row).child(field).child(inspector);
        root
    }

    /// Full-pane 2×2 Multi-Category Creative Spark Board inside the Deck (`Spark` view).
    pub(crate) fn render_deck_spark(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let primary = theme.primary;
        let border = theme.border;
        let secondary = theme.secondary;
        let mono_font = theme.mono_font_family.clone();

        let spark_cat = self.lexicon.spark_category;
        let pinned_count = self.lexicon.spark_pinned.iter().filter(|&&p| p).count();
        let pull_all_tip = if pinned_count > 0 {
            format!("Yank pinned Spark cards ({pinned_count}) into Prompt")
        } else {
            "Yank all 4 Spark cards into Prompt".to_string()
        };

        let header = div()
            .flex_shrink_0()
            .w_full()
            .px_2p5()
            .py_1p5()
            .bg(secondary.opacity(0.45))
            .border_b_1()
            .border_color(border)
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(div().text_base().text_color(muted_fg).child("Category"))
                    .child(
                        div()
                            .id("deck-spark-cat-wrap")
                            .w(px(142.))
                            .tooltip(|window, cx| {
                                build_tooltip(
                                    "Show all 4 Spark categories or filter to one",
                                    window,
                                    cx,
                                )
                            })
                            .child(
                                Select::new(&self.lexicon.spark_cat_select)
                                    .id("deck-spark-cat-select")
                                    .small()
                                    .text_base()
                                    .accessibility_label("Spark category")
                                    .menu_width(self.select_menu_width(176.)),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(
                        Button::new("deck-spark-reroll")
                            .outline()
                            .xsmall()
                            .icon(Icon::new(IconName::RefreshCw))
                            .tooltip("Roll fresh ideas for all unpinned Spark cards")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.roll_lexicon_spark_board(spark_cat, true, cx);
                            })),
                    )
                    .when(!self.lexicon.spark_board.is_empty(), |row| {
                        row.child(
                            Button::new("deck-spark-pull")
                                .outline()
                                .xsmall()
                                .icon(Icon::new(IconName::Hand))
                                .tooltip(pull_all_tip)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.pull_lexicon_spark_selection(window, cx);
                                })),
                        )
                    }),
            );

        let parse_hex = |hex: &str| -> Option<u32> {
            let trimmed = hex.trim().trim_start_matches('#');
            if trimmed.len() == 6 {
                u32::from_str_radix(trimmed, 16).ok()
            } else {
                None
            }
        };

        let render_card = |idx: usize, spark: &CreativeSpark| {
            let pinned = *self.lexicon.spark_pinned.get(idx).unwrap_or(&false);
            let pull_txt = spark.prompt_text();
            let hexes = spark.hex_colors.clone();
            div()
                .id(SharedString::from(format!("deck-spark-card-{idx}")))
                .test_support()
                .flex_1()
                .min_w_0()
                .p_3()
                .rounded_md()
                .bg(if pinned {
                    primary.opacity(0.10)
                } else {
                    secondary.opacity(0.58)
                })
                .border_1()
                .border_color(if pinned {
                    primary.opacity(0.85)
                } else {
                    border.opacity(0.75)
                })
                .border_l_2()
                .flex()
                .flex_col()
                .gap_1p5()
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                        this.open_spark_context_menu(idx, ev.position, window, cx);
                        cx.stop_propagation();
                    }),
                )
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_1p5()
                        .child(
                            div()
                                .min_w_0()
                                .text_base()
                                .font_semibold()
                                .text_color(primary)
                                .truncate()
                                .child(format!("✦ {}", spark.category.label())),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .child({
                                    let pin_btn = Button::new(SharedString::from(format!(
                                        "deck-spark-pin-{idx}"
                                    )))
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(if pinned {
                                        IconName::PinOff
                                    } else {
                                        IconName::Pin
                                    }))
                                    .tooltip(if pinned {
                                        "Unpin card"
                                    } else {
                                        "Pin card while rolling"
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.toggle_lexicon_spark_pin(idx, cx);
                                    }));
                                    if pinned { pin_btn.primary() } else { pin_btn }
                                })
                                .child(
                                    Button::new(SharedString::from(format!(
                                        "deck-spark-roll-{idx}"
                                    )))
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::RefreshCw))
                                    .tooltip("Re-roll this card")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.reroll_lexicon_spark_slot(idx, cx);
                                    })),
                                )
                                .child(
                                    Button::new(SharedString::from(format!(
                                        "deck-spark-pull-{idx}"
                                    )))
                                    .outline()
                                    .xsmall()
                                    .icon(Icon::new(IconName::Hand))
                                    .tooltip("Yank just this card into Prompt")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.pull_text_into_prompt(
                                            pull_txt.clone(),
                                            "Yanked Spark into Prompt",
                                            window,
                                            cx,
                                        );
                                    })),
                                ),
                        ),
                )
                .child(
                    div()
                        .text_base()
                        .font_semibold()
                        .text_color(fg)
                        .child(spark.title.clone()),
                )
                .child(
                    div()
                        .text_base()
                        .text_color(fg.opacity(0.88))
                        .child(spark.body.clone()),
                )
                .when(!hexes.is_empty(), |col| {
                    col.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .children(hexes.into_iter().map(|hx| {
                                let swatch_rgb = parse_hex(&hx);
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .when_some(swatch_rgb, |r, c| {
                                        r.child(
                                            div()
                                                .w(px(12.))
                                                .h(px(12.))
                                                .rounded_full()
                                                .bg(rgb(c))
                                                .border_1()
                                                .border_color(border),
                                        )
                                    })
                                    .child(
                                        div()
                                            .text_base()
                                            .font_family(mono_font.clone())
                                            .text_color(muted_fg)
                                            .child(hx),
                                    )
                            })),
                    )
                })
        };

        let mut grid = div()
            .id("jinrai-deck-spark-grid")
            .test_support()
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.deck.collage_scroll)
            .p_2p5()
            .pr_3()
            .flex()
            .flex_col()
            .gap_2();

        for (row_idx, pair) in self.lexicon.spark_board.chunks(2).enumerate() {
            let mut row = div().w_full().flex().flex_row().items_stretch().gap_2();
            for (col_idx, spark) in pair.iter().enumerate() {
                let idx = row_idx * 2 + col_idx;
                row = row.child(render_card(idx, spark));
            }
            grid = grid.child(row);
        }

        div()
            .id("jinrai-deck-spark")
            .test_support()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .child(header)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(grid)
                    .child(Scrollbar::vertical(&self.deck.collage_scroll)),
            )
    }

}
