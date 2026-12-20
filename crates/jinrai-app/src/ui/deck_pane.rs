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
            DeckViewMode::Collage => 6,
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
            SharedString::from("Starred"),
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
        let thumbs_dir = self.thumbs_dir.as_deref();

        self.deck.scan_seq = self.deck.scan_seq.wrapping_add(1);
        self.deck.loading = false;
        self.deck.visible_limit = DECK_PAGE_SIZE;
        self.deck.trash_count = count_deck_trash(&out_dir);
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
        let seq = self.deck.scan_seq;
        self.deck.loading = true;
        self.deck.visible_limit = DECK_PAGE_SIZE;
        self.deck.confirm_empty_trash = false;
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
            let trash_count = count_deck_trash(&out_dir);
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
        if self.layout.doc_width >= 600.0 { 3 } else { 2 }
    }

    /// Computes the right-justified `[first_visible-last_visible]/<total>` indicator shown in
    /// the Deck header. In Grid mode this tracks the visible card range in the viewport so
    /// scrolling to the bottom displays `[...-<total>]/<total>`.
    pub(crate) fn deck_visible_counter_label(&self) -> Option<String> {
        match self.deck.view {
            DeckViewMode::Collage => {
                let n = self.deck.collage_cards.len();
                let sel = self.deck.collage_selected.len();
                if sel > 0 {
                    return Some(format!("{sel}/{n} sel"));
                }
                return Some(if n == 1 {
                    "1 card".to_string()
                } else {
                    format!("{n} cards")
                });
            }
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
    pub(crate) fn sync_deck_scroll_state(&mut self, cx: &mut Context<Self>) {
        if !self.layout.collage_mode || self.deck.view != DeckViewMode::Grid {
            return;
        }
        let total = self.deck.items.len();
        if self.deck.visible_limit >= total {
            return;
        }
        let viewport_h = self.deck.grid_viewport_h.get();
        if viewport_h <= 10.0 {
            return;
        }
        let max_y: f32 = self.deck.scroll.max_offset().y.into();
        let off_y: f32 = self.deck.scroll.offset().y.into();
        let scrolled_down = (-off_y).max(0.0);
        let dist_from_bottom = (max_y - scrolled_down).max(0.0);

        if max_y <= 1.0 || dist_from_bottom <= 240.0 {
            self.deck.visible_limit = self
                .deck
                .visible_limit
                .saturating_add(DECK_PAGE_SIZE)
                .min(total);
            self.hydrate_visible_deck_items(cx);
        }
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

    pub(crate) fn set_deck_scope(&mut self, scope: DeckScope, cx: &mut Context<Self>) {
        self.deck.scope = scope;
        self.deck.confirm_empty_trash = false;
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
            "Starred render ★"
        } else {
            "Unstarred render"
        });
        cx.notify();
    }

    pub(crate) fn select_deck_item_inspect(&mut self, idx: usize, cx: &mut Context<Self>) {
        if let Some(item) = self.deck.items.get_mut(idx) {
            if !item.meta_loaded {
                let parsed = extract_png_comfy_meta(&item.path);
                self.deck
                    .meta_cache
                    .insert((item.path.clone(), item.mtime_secs, item.size_bytes), parsed.clone());
                item.meta = parsed;
                item.meta_loaded = true;
            }
            self.deck.selected_idx = Some(idx);
            self.deck.view = DeckViewMode::Inspect;
            self.deck.selects_dirty = true;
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
        let slot = if is_b { "B" } else { "A" };
        if open_compare && self.deck.compare_a.is_some() && self.deck.compare_b.is_some() {
            self.deck.view = DeckViewMode::Compare;
            self.deck.selects_dirty = true;
        }
        self.status_text = SharedString::from(format!("Assigned render to Compare slot {slot}"));
        cx.notify();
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

    pub(crate) fn empty_deck_trash_confirmed(&mut self, cx: &mut Context<Self>) {
        let out_dir = self.config.comfyui.output_dir.clone();
        match empty_deck_trash(&out_dir) {
            Ok(n) => {
                self.deck.confirm_empty_trash = false;
                self.refresh_deck_items();
                self.hydrate_visible_deck_items(cx);
                self.status_text = SharedString::from(format!(
                    "Emptied Deck Trash ({n} {} permanently deleted)",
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
                "Attach a Workspace folder first (Alt+W) to save visuals to moodboard.md",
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
        if prompt.is_empty() {
            self.status_text =
                SharedString::from("No embedded prompt metadata found to re-render");
            cx.notify();
            return;
        }
        let wf = (!item.meta.workflow.trim().is_empty()).then(|| item.meta.workflow.clone());
        let ov = RenderOverrides {
            workflow: wf,
            ..Default::default()
        };
        self.render_in_comfy(prompt, ov, None, cx);
    }

    /// Resolves a Compare slot path into a full [`DeckItem`] (even if the image belongs to another
    /// scope than the current Deck filter).
    pub(crate) fn resolve_deck_item_by_path(&self, path: &std::path::Path) -> Option<DeckItem> {
        if let Some(found) = self.deck.items.iter().find(|it| it.path == path) {
            let mut cloned = found.clone();
            if !cloned.meta_loaded {
                cloned.meta = extract_png_comfy_meta(path);
                cloned.meta_loaded = true;
            }
            return Some(cloned);
        }
        if !path.is_file() {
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
        Some(DeckItem {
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
        })
    }

    /// Returns the prompt text used for Matrix sweeps: current Prompt text if non-empty,
    /// otherwise the latest Prompt Card from the active session.
    pub(crate) fn deck_matrix_prompt_source(&self, cx: &Context<Self>) -> Option<(String, &'static str)> {
        let draft = self.prompt.input.read(cx).value().trim().to_string();
        if !draft.is_empty() && !draft.starts_with('/') {
            return Some((draft, "Prompt"));
        }
        if let Some(card) = extract_latest_prompt_card(&self.turns) {
            return Some((card, "Latest Prompt Card"));
        }
        None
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
            "collage" | "board" | "pinboard" => {
                self.set_deck_view(DeckViewMode::Collage, cx);
                self.status_text = SharedString::from(format!(
                    "Deck: Collage ({} card(s))",
                    self.deck.collage_cards.len()
                ));
            }
            "trash" => {
                self.set_deck_scope(DeckScope::Trash, cx);
                self.set_deck_view(DeckViewMode::Grid, cx);
            }
            "starred" | "stars" => {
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
                    "Usage: /deck [gallery | inspect | compare | matrix ... | trash | starred | all | session]",
                );
            }
        }
        cx.notify();
    }

    /// Top-level Deck pane renderer (top-right quadrant of Collage layout).
    pub(crate) fn render_deck_pane(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let bg = theme.background;
        let border = theme.border;

        let body = match self.deck.view {
            DeckViewMode::Grid => self.render_deck_grid(cx).into_any_element(),
            DeckViewMode::Inspect => self.render_deck_inspect(cx).into_any_element(),
            DeckViewMode::Compare => self.render_deck_compare(cx).into_any_element(),
            DeckViewMode::Matrix => self.render_deck_matrix(cx).into_any_element(),
            DeckViewMode::WordWeb => self.render_deck_word_web(cx).into_any_element(),
            DeckViewMode::Spark => self.render_deck_spark(cx).into_any_element(),
            DeckViewMode::Collage => self.render_deck_collage(cx).into_any_element(),
        };

        div()
            .id("jinrai-deck-pane")
            .test_support()
            .size_full()
            .flex()
            .flex_col()
            .bg(bg)
            .border_l_1()
            .border_color(border)
            .child(body)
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
                                        .label("Confirm Empty")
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
                                .icon(Icon::new(IconName::Trash))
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
                DeckScope::Session => "No renders in this session yet — render with /comfy, /render, or Deck → Matrix.",
                DeckScope::Starred => "No starred renders yet — click ★ on any render to bookmark it.",
                DeckScope::All => "No rendered images found in your ComfyUI output folder.",
                DeckScope::Trash => "Trash is empty.",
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
                    ),
            );
        }

        let cols = self.deck_grid_cols();
        let total_items = self.deck.items.len();
        let visible_count = total_items.min(self.deck.visible_limit);
        let visible_items = &self.deck.items[..visible_count];
        let vp_cell = self.deck.grid_viewport_h.clone();
        let mut grid_rows = div()
            .id("jinrai-deck-grid-scroll")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.deck.scroll)
            .on_prepaint(move |bounds, _window, _cx| {
                vp_cell.set(f32::from(bounds.size.height));
            })
            .on_scroll(cx.listener(|this, _ev: &ScrollEvent, _, cx| {
                this.sync_deck_scroll_state(cx);
                cx.notify();
            }))
            .p_2()
            .pr_3()
            .flex()
            .flex_col()
            .gap_2();

        for (row_idx, chunk) in visible_items.chunks(cols).enumerate() {
            let mut row = div().w_full().flex().flex_row().gap_2();
            for (col_idx, item) in chunk.iter().enumerate() {
                let idx = row_idx * cols + col_idx;
                let is_a = self.deck.compare_a.as_ref() == Some(&item.path);
                let is_b = self.deck.compare_b.as_ref() == Some(&item.path);
                let is_selected = self.deck.selected_idx == Some(idx);
                let rel_key = item.rel_key.clone();
                let item_path_a = item.path.clone();
                let item_path_b = item.path.clone();
                let item_path_restore = item.path.clone();
                let item_path_trash = item.path.clone();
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
                    .child(
                        div()
                            .id(SharedString::from(format!("deck-card-img-{idx}")))
                            .relative()
                            .w_full()
                            .h(px(136.))
                            .bg(theme.background)
                            .cursor_pointer()
                            .overflow_hidden()
                            .flex()
                            .items_center()
                            .justify_center()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.select_deck_item_inspect(idx, cx);
                            }))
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
                                    .gap_1()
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
                                    .into_any_element()
                            } else {
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .gap_0p5()
                                    .child({
                                        let btn = Button::new(SharedString::from(format!("deck-star-{idx}")))
                                            .ghost()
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
                                                "Unstar render"
                                            } else {
                                                "Star render"
                                            })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.toggle_deck_star_by_key(&rel_key, cx);
                                            }));
                                        btn
                                    })
                                    .child({
                                        let pin_path = item.path.clone();
                                        let pin_cap = item.filename.clone();
                                        let pin_prompt = item.meta.prompt_text.clone();
                                        Button::new(SharedString::from(format!("deck-pin-collage-{idx}")))
                                            .ghost()
                                            .xsmall()
                                            .icon(Icon::new(IconName::Plus).text_color(muted_fg))
                                            .tooltip("Pin image to Collage board")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.pin_image_to_collage(
                                                    &pin_path,
                                                    &pin_cap,
                                                    &pin_prompt,
                                                    cx,
                                                );
                                            }))
                                    })
                                    .child(
                                        Button::new(SharedString::from(format!("deck-set-a-{idx}")))
                                            .ghost()
                                            .large()
                                            .h(px(24.))
                                            .px_1()
                                            .label("A")
                                            .tooltip("Assign as Compare slot A")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.set_deck_compare_slot(
                                                    false,
                                                    item_path_a.clone(),
                                                    false,
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child(
                                        Button::new(SharedString::from(format!("deck-set-b-{idx}")))
                                            .ghost()
                                            .large()
                                            .h(px(24.))
                                            .px_1()
                                            .label("B")
                                            .tooltip("Assign as Compare slot B & open Compare")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.set_deck_compare_slot(
                                                    true,
                                                    item_path_b.clone(),
                                                    true,
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child(
                                        Button::new(SharedString::from(format!("deck-trash-{idx}")))
                                            .ghost()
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
        let path_a = item.path.clone();
        let path_b = item.path.clone();
        let path_open = item.path.to_string_lossy().to_string();
        let path_trash = item.path.clone();
        let path_restore = item.path.clone();
        let item_for_pull = item.clone();
        let item_for_rerender = item.clone();
        let summary = item.summary_line();
        let prompt_text = item.meta.prompt_text.clone();
        let preview_src = item
            .thumb_path
            .clone()
            .or_else(|| (item.size_bytes <= 2_500_000).then(|| item.path.clone()));

        div()
            .id("jinrai-deck-inspect")
            .test_support()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .child(
                // Compact Inspect action bar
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
                                        .tooltip("Toggle Star")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.toggle_deck_star_by_key(&rel_key, cx);
                                        })),
                                )
                                .child(
                                    Button::new("deck-inspect-set-a")
                                        .outline()
                                        .large()
                                        .h(px(28.))
                                        .px_2()
                                        .label("Set A")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.set_deck_compare_slot(
                                                false,
                                                path_a.clone(),
                                                false,
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    Button::new("deck-inspect-set-b")
                                        .outline()
                                        .large()
                                        .h(px(28.))
                                        .px_2()
                                        .label("Set B")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.set_deck_compare_slot(
                                                true,
                                                path_b.clone(),
                                                true,
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    Button::new("deck-inspect-pull")
                                        .outline()
                                        .large()
                                        .h(px(28.))
                                        .px_2()
                                        .label("Pull Prompt")
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.pull_deck_item_prompt(&item_for_pull, window, cx);
                                        })),
                                )
                                .child({
                                    let item_for_board = item.clone();
                                    let pin_path = item.path.clone();
                                    let pin_cap = item.filename.clone();
                                    let pin_prompt = item.meta.prompt_text.clone();
                                    let has_ws = self.workspace.dir.is_some();
                                    Button::new("deck-inspect-board")
                                        .outline()
                                        .large()
                                        .h(px(28.))
                                        .px_2()
                                        .label("+ Collage")
                                        .tooltip("Pin render & prompt onto Collage board (and moodboard.md if Workspace attached)")
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.pin_image_to_collage(
                                                &pin_path,
                                                &pin_cap,
                                                &pin_prompt,
                                                cx,
                                            );
                                            if has_ws {
                                                this.add_deck_item_to_moodboard(
                                                    &item_for_board,
                                                    Some(window),
                                                    cx,
                                                );
                                            }
                                        }))
                                })
                                .child(
                                    Button::new("deck-inspect-rerender")
                                        .primary()
                                        .large()
                                        .h(px(28.))
                                        .px_2()
                                        .icon(Icon::new(IconName::Paintbrush))
                                        .label("Re-render")
                                        .disabled(self.llm.busy || self.comfy.progress.is_some())
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.rerender_deck_item(
                                                &item_for_rerender,
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    Button::new("deck-inspect-open")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::ExternalLink))
                                        .tooltip("Open image in external viewer")
                                        .on_click(cx.listener(move |_, _, _, _| {
                                            open_external_target(&path_open);
                                        })),
                                )
                                .child(
                                    Button::new("deck-inspect-trash")
                                        .outline()
                                        .xsmall()
                                        .icon(Icon::new(IconName::Trash))
                                        .tooltip("Move render to Deck Trash (recoverable)")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.trash_deck_item_path(&path_trash, cx);
                                        })),
                                )
                            })
                            .when(item.in_trash, |row| {
                                row.child(
                                    Button::new("deck-inspect-restore")
                                        .primary()
                                        .large()
                                        .h(px(28.))
                                        .px_2()
                                        .icon(Icon::new(IconName::RotateCcw))
                                        .label("Restore")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.restore_deck_item_path(&path_restore, cx);
                                        })),
                                )
                            }),
                    ),
            )
            .child(
                div()
                    .id("jinrai-deck-inspect-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_3()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .w_full()
                            .min_h(px(180.))
                            .max_h(px(360.))
                            .rounded_md()
                            .overflow_hidden()
                            .border_1()
                            .border_color(border)
                            .bg(theme.background)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(if let Some(src) = preview_src {
                                img(src)
                                    .w_full()
                                    .h_full()
                                    .object_fit(gpui_kit::gpui::ObjectFit::Contain)
                                    .into_any_element()
                            } else {
                                div()
                                    .text_base()
                                    .text_color(muted_fg)
                                    .child("Generating preview…")
                                    .into_any_element()
                            }),
                    )
                    .child(
                        div()
                            .px_2()
                            .py_1p5()
                            .rounded_md()
                            .bg(secondary.opacity(0.65))
                            .border_1()
                            .border_color(border)
                            .text_base()
                            .text_color(fg)
                            .child(summary),
                    )
                    .when(!prompt_text.trim().is_empty(), |col| {
                        col.child(
                            div()
                                .px_2()
                                .py_1p5()
                                .rounded_md()
                                .bg(secondary.opacity(0.35))
                                .border_l_2()
                                .border_color(theme.primary)
                                .text_base()
                                .text_color(fg.opacity(0.92))
                                .child(prompt_text),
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
                let preview = it
                    .thumb_path
                    .clone()
                    .or_else(|| (it.size_bytes <= 2_500_000).then(|| it.path.clone()));
                box_el = box_el
                    .child(
                        div()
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
                                        .ghost()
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
                                        .tooltip(format!("Star {slot_lbl}"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.toggle_deck_star_by_key(&rel_key, cx);
                                        })),
                                    )
                                    .child(
                                        Button::new(SharedString::from(format!(
                                            "deck-cmp-pull-{slot_lbl}"
                                        )))
                                        .outline()
                                        .large()
                                        .h(px(26.))
                                        .px_2()
                                        .label(format!("Pull {slot_lbl}"))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.pull_deck_item_prompt(&it_pull, window, cx);
                                        })),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(200.))
                            .bg(theme.background)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(if let Some(src) = preview {
                                img(src)
                                    .w_full()
                                    .h_full()
                                    .object_fit(gpui_kit::gpui::ObjectFit::Contain)
                                    .into_any_element()
                            } else {
                                div()
                                    .text_base()
                                    .text_color(muted_fg)
                                    .child("Generating preview…")
                                    .into_any_element()
                            }),
                    );
            } else {
                box_el = box_el
                    .child(
                        div()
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
                            .h(px(200.))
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
                        Button::new("deck-compare-swap")
                            .outline()
                            .large()
                            .h(px(28.))
                            .px_2()
                            .icon(Icon::new(IconName::ArrowLeftRight))
                            .label("Swap A ↔ B")
                            .disabled(item_a.is_none() && item_b.is_none())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.swap_deck_compare(cx);
                            })),
                    ),
            )
            .child(
                div()
                    .id("jinrai-deck-compare-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_2()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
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
                            .p_2()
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
                        diff_box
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
        let busy = self.llm.busy || self.comfy.progress.is_some();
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

        let preview_label = match &prompt_src {
            Some((text, source)) => {
                let snippet: String = text.chars().take(160).collect();
                let suffix = if text.chars().count() > 160 { "…" } else { "" };
                format!("{source}: {snippet}{suffix}")
            }
            None => "Type an image prompt below (or generate a Prompt Card) before running a Matrix sweep.".to_string(),
        };

        div()
            .id("jinrai-deck-matrix")
            .test_support()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .p_3()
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
                        div().w(px(142.)).flex_shrink_0().child(
                            Select::new(&self.deck.matrix_axis_select)
                                .id("deck-matrix-axis-select")
                                .small()
                                .text_base()
                                .accessibility_label("Matrix sweep axis")
                                .menu_width(px(156.)),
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
                                .label("Run Matrix")
                                .disabled(busy || prompt_src.is_none())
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
                    .p_2()
                    .rounded_md()
                    .bg(secondary.opacity(0.55))
                    .border_1()
                    .border_color(border)
                    .text_base()
                    .text_color(if prompt_src.is_some() { fg } else { muted_fg })
                    .child(preview_label),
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
                        .child(format!("Rendering: {}", prog.stage)),
                )
            })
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
                .absolute()
                .inset_0()
                .occlude()
                .on_scroll(|_, _, cx| cx.stop_propagation())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.deck.matrix_menu_open = false;
                        cx.notify();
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
                                .on_mouse_down(MouseButton::Left, |_, _, cx| {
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
        .with_priority(2)
    }

    /// Full-pane Interactive 2D Radial Constellation Word-Web inside the Deck (`Word-Web` view).
    fn render_deck_word_web(&self, cx: &mut Context<Self>) -> impl IntoElement {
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
                                    gpui_kit::component::tooltip::Tooltip::new(
                                        "Sample fresh associative leaps without alphabetical bias",
                                    )
                                    .build(window, cx)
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
                                div().w(px(126.)).child(
                                    Select::new(&self.lexicon.texture_select)
                                        .id("deck-web-texture-select")
                                        .small()
                                        .text_base()
                                        .accessibility_label("Sensory texture")
                                        .menu_width(px(142.)),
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
                            .child("Press Alt+L to install the Core or Full dictionary pack and unlock Word-Web."),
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
            (self.layout.doc_width - 24.0).clamp(360.0, 960.0)
        };
        let canvas_h = if meas_h > 120.0 { meas_h } else { 280.0 };

        let cx_p = canvas_w * 0.5;
        let cy_p = canvas_h * 0.5;
        let rx1 = (canvas_w * 0.225).clamp(84.0, 220.0);
        let ry1 = (canvas_h * 0.245).clamp(52.0, 125.0);
        let rx2 = (canvas_w * 0.425).clamp(155.0, canvas_w * 0.44);
        let ry2 = (canvas_h * 0.435).clamp(88.0, canvas_h * 0.44);
        let max_leaves_per_spoke = if canvas_w < 540.0 { 2 } else { 3 };

        let selected_word = self
            .lexicon
            .web_nodes
            .get(self.lexicon.selected_idx)
            .map(|n| n.word.clone());
        let hovered_word = self.lexicon.web_hover_word.as_ref().map(|(w, _, _)| w.clone());
        let focus_word = hovered_word.clone().or_else(|| selected_word.clone());

        let est_pill_w = |w: &str, extra: f32| -> f32 {
            let chars = w.chars().count().min(18) as f32;
            (chars * 7.8 + extra).clamp(52.0, 152.0)
        };
        let clamp_xy = |x: f32, y: f32, pw: f32| -> (f32, f32) {
            let half = pw * 0.5 + 4.0;
            let cx_clamped = x.clamp(half, (canvas_w - half).max(half));
            let cy_clamped = y.clamp(16.0, (canvas_h - 16.0).max(16.0));
            (cx_clamped, cy_clamped)
        };

        struct SpokePos {
            word: String,
            gloss: Option<String>,
            texture_match: bool,
            flat_idx: usize,
            x: f32,
            y: f32,
            w: f32,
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
            highlighted: bool,
        }

        let n_spokes = constellation.spokes.len().max(1);
        let mut positioned_spokes: Vec<SpokePos> = Vec::with_capacity(n_spokes);
        let mut flat_cursor = 0usize;

        for (i, spoke) in constellation.spokes.iter().enumerate() {
            let spoke_flat_idx = flat_cursor;
            flat_cursor += 1;
            let angle = -PI / 2.0
                + (i as f32) * (2.0 * PI / (n_spokes as f32))
                + if n_spokes == 6 { PI / 6.0 } else { 0.0 };
            let sw = est_pill_w(&spoke.word, 22.0);
            let (sx, sy) = clamp_xy(cx_p + rx1 * angle.cos(), cy_p + ry1 * angle.sin(), sw);

            let shown_leaves = spoke.leaves.len().min(max_leaves_per_spoke);
            let mut leaves_pos = Vec::with_capacity(shown_leaves);
            let mut any_leaf_focused = false;

            for (j, leaf) in spoke.leaves.iter().enumerate() {
                let leaf_flat_idx = flat_cursor;
                flat_cursor += 1;
                if j >= shown_leaves {
                    continue;
                }
                let spread = match shown_leaves {
                    0 | 1 => 0.0,
                    2 => 0.28,
                    _ => 0.44,
                };
                let step = if shown_leaves <= 1 {
                    0.0
                } else {
                    spread / ((shown_leaves - 1) as f32)
                };
                let l_angle = angle + ((j as f32) - (shown_leaves as f32 - 1.0) * 0.5) * step;
                let lw = est_pill_w(&leaf.word, 18.0);
                let (lx, ly) =
                    clamp_xy(cx_p + rx2 * l_angle.cos(), cy_p + ry2 * l_angle.sin(), lw);
                let leaf_hi = focus_word
                    .as_deref()
                    .is_some_and(|fw| fw.eq_ignore_ascii_case(&leaf.word));
                if leaf_hi {
                    any_leaf_focused = true;
                }
                leaves_pos.push(LeafPos {
                    word: leaf.word.clone(),
                    via: spoke.word.clone(),
                    gloss: leaf.gloss_hint.clone(),
                    texture_match: leaf.texture_match,
                    flat_idx: leaf_flat_idx,
                    x: lx,
                    y: ly,
                    w: lw,
                    highlighted: leaf_hi,
                });
            }

            let spoke_hi = any_leaf_focused
                || focus_word
                    .as_deref()
                    .is_some_and(|fw| fw.eq_ignore_ascii_case(&spoke.word));

            positioned_spokes.push(SpokePos {
                word: spoke.word.clone(),
                gloss: spoke.gloss_hint.clone(),
                texture_match: spoke.texture_match,
                flat_idx: spoke_flat_idx,
                x: sx,
                y: sy,
                w: sw,
                highlighted: spoke_hi,
                leaves: leaves_pos,
            });
        }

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
            .on_prepaint(move |bounds, _window, _cx| {
                let w: f32 = bounds.size.width.into();
                let h: f32 = bounds.size.height.into();
                if w > 10.0 && h > 10.0 {
                    vp_cell.set((w, h));
                }
            })
            .child(div().absolute().inset_0().child(edge_layer));

        // 2-hop outer leaf pills
        for sp in &positioned_spokes {
            for lf in &sp.leaves {
                let is_sel = lf.flat_idx == self.lexicon.selected_idx;
                let word_click = lf.word.clone();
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
                        .top(px(lf.y - 13.0))
                        .w(px(lf.w))
                        .px_1p5()
                        .py_0p5()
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
            let word_hover = sp.word.clone();
            let gloss_hover = sp.gloss.clone();
            let flat_idx = sp.flat_idx;
            field = field.child(
                div()
                    .id(SharedString::from(format!("deck-web-node-{flat_idx}")))
                    .test_support()
                    .absolute()
                    .left(px(sp.x - sp.w * 0.5))
                    .top(px(sp.y - 14.0))
                    .w(px(sp.w))
                    .px_2()
                    .py_0p5()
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
        let seed_w = est_pill_w(&seed_word, 28.0);
        let seed_insert = seed_word.clone();
        let seed_gloss = constellation.seed_gloss.clone();
        field = field.child(
            div()
                .id("deck-web-seed-node")
                .test_support()
                .absolute()
                .left(px(cx_p - seed_w * 0.5))
                .top(px(cy_p - 15.0))
                .w(px(seed_w))
                .px_2p5()
                .py_0p5()
                .rounded_full()
                .bg(primary.opacity(0.20))
                .border_2()
                .border_color(primary)
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_center()
                .tooltip(|window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new("Click to insert into Prompt")
                        .build(window, cx)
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
                .child(
                    div()
                        .text_base()
                        .font_bold()
                        .text_color(fg)
                        .truncate()
                        .child(seed_word.clone()),
                ),
        );

        // Inspector strip at bottom: hovered/selected word + gloss + `+ Collage` pin action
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

        let pin_word = insp_word.clone();
        let pin_gloss = insp_gloss.clone();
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
                    .gap_2p5()
                    .child(
                        div()
                            .id("deck-web-pin-collage")
                            .test_support()
                            .cursor_pointer()
                            .text_base()
                            .font_semibold()
                            .text_color(primary)
                            .hover(|s| s.underline())
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.pin_word_to_collage(&pin_word, pin_gloss.as_deref(), cx);
                                    cx.stop_propagation();
                                }),
                            )
                            .child("+ Collage"),
                    )
                    .child(
                        div()
                            .text_base()
                            .text_color(muted_fg)
                            .child("Click re-center · 2× insert"),
                    ),
            );

        root = root.child(trail_row).child(field).child(inspector);
        root
    }

    /// Full-pane 2×2 Multi-Category Creative Spark Board inside the Deck (`Spark` view).
    fn render_deck_spark(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let primary = theme.primary;
        let border = theme.border;
        let secondary = theme.secondary;
        let mono_font = theme.mono_font_family.clone();

        let spark_cat = self.lexicon.spark_category;
        let pinned_count = self.lexicon.spark_pinned.iter().filter(|&&p| p).count();
        let pull_all_lbl = if pinned_count > 0 {
            format!("→ Pull Pinned ({pinned_count})")
        } else {
            "→ Pull All".to_string()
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
                        div().w(px(142.)).child(
                            Select::new(&self.lexicon.spark_cat_select)
                                .id("deck-spark-cat-select")
                                .small()
                                .text_base()
                                .accessibility_label("Spark category")
                                .menu_width(px(156.)),
                        ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .id("deck-spark-reroll")
                            .test_support()
                            .cursor_pointer()
                            .text_base()
                            .text_color(primary)
                            .hover(|s| s.underline())
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.roll_lexicon_spark_board(spark_cat, true, cx);
                                    cx.stop_propagation();
                                }),
                            )
                            .child("↻ Roll All"),
                    )
                    .when(!self.lexicon.spark_board.is_empty(), |row| {
                        row.child(
                            div()
                                .id("deck-spark-pull")
                                .test_support()
                                .cursor_pointer()
                                .text_base()
                                .font_semibold()
                                .text_color(primary)
                                .hover(|s| s.underline())
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, window, cx| {
                                        this.pull_lexicon_spark_selection(window, cx);
                                        cx.stop_propagation();
                                    }),
                                )
                                .child(pull_all_lbl),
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
            let spark_for_pin = spark.clone();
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
                                .gap_2()
                                .child(
                                    div()
                                        .id(SharedString::from(format!("deck-spark-pin-{idx}")))
                                        .test_support()
                                        .cursor_pointer()
                                        .text_base()
                                        .text_color(if pinned { primary } else { muted_fg })
                                        .hover(|s| s.text_color(primary).underline())
                                        .tooltip(|window, cx| {
                                            gpui_kit::component::tooltip::Tooltip::new(
                                                "Lock this card while rolling the rest",
                                            )
                                            .build(window, cx)
                                        })
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _, _, cx| {
                                                this.toggle_lexicon_spark_pin(idx, cx);
                                                cx.stop_propagation();
                                            }),
                                        )
                                        .child(if pinned { "Locked" } else { "Lock" }),
                                )
                                .child(
                                    div()
                                        .id(SharedString::from(format!("deck-spark-collage-{idx}")))
                                        .test_support()
                                        .cursor_pointer()
                                        .text_base()
                                        .text_color(primary)
                                        .hover(|s| s.underline())
                                        .tooltip(|window, cx| {
                                            gpui_kit::component::tooltip::Tooltip::new(
                                                "Pin this Spark card onto your Collage board",
                                            )
                                            .build(window, cx)
                                        })
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _, _, cx| {
                                                this.pin_spark_to_collage(&spark_for_pin, cx);
                                                cx.stop_propagation();
                                            }),
                                        )
                                        .child("+ Collage"),
                                )
                                .child(
                                    div()
                                        .id(SharedString::from(format!("deck-spark-roll-{idx}")))
                                        .test_support()
                                        .cursor_pointer()
                                        .text_base()
                                        .text_color(muted_fg)
                                        .hover(|s| s.text_color(primary))
                                        .tooltip(|window, cx| {
                                            gpui_kit::component::tooltip::Tooltip::new(
                                                "Re-roll this card",
                                            )
                                            .build(window, cx)
                                        })
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _, _, cx| {
                                                this.reroll_lexicon_spark_slot(idx, cx);
                                                cx.stop_propagation();
                                            }),
                                        )
                                        .child("↻"),
                                )
                                .child(
                                    div()
                                        .id(SharedString::from(format!("deck-spark-pull-{idx}")))
                                        .test_support()
                                        .cursor_pointer()
                                        .text_base()
                                        .font_semibold()
                                        .text_color(primary)
                                        .hover(|s| s.underline())
                                        .tooltip(|window, cx| {
                                            gpui_kit::component::tooltip::Tooltip::new(
                                                "Pull just this card into Prompt",
                                            )
                                            .build(window, cx)
                                        })
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _, window, cx| {
                                                this.pull_text_into_prompt(
                                                    pull_txt.clone(),
                                                    "Inserted Spark into Prompt",
                                                    window,
                                                    cx,
                                                );
                                                cx.stop_propagation();
                                            }),
                                        )
                                        .child("→"),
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

    /// Living Mixed-Media Text & Visual Collage Pinboard inside the Deck (`Collage` view):
    /// Collects pinned Words (from Word-Web / Alt+L), painted Palette strips (from Spark / inline #hex),
    /// Visual render swatches (from Gallery / Inspect), Spark cards, /diverge ideas, and quick Notes —
    /// then lets you select any cluster and compose it straight into the Prompt or save to moodboard.md!
    fn render_deck_collage(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let fg = theme.foreground;
        let muted_fg = theme.muted_foreground;
        let primary = theme.primary;
        let border = theme.border;
        let secondary = theme.secondary;
        let warning = theme.warning;
        let danger = theme.danger;
        let mono_font = theme.mono_font_family.clone();

        let total_cards = self.deck.collage_cards.len();
        let sel_count = self.deck.collage_selected.len();
        let compose_lbl = if sel_count > 0 {
            format!("→ Compose ({sel_count})")
        } else {
            "→ Compose".to_string()
        };

        let top_bar = div()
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
                    .id("deck-collage-note-input")
                    .test_support()
                    .flex_1()
                    .min_w(px(180.))
                    .child(Input::new(&self.deck.collage_note_input).text_base()),
            )
            .when(total_cards > 0, |bar| {
                bar.child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap_2p5()
                        .child(
                            div()
                                .id("deck-collage-compose")
                                .test_support()
                                .cursor_pointer()
                                .text_base()
                                .font_semibold()
                                .text_color(primary)
                                .hover(|s| s.underline())
                                .tooltip(|window, cx| {
                                    gpui_kit::component::tooltip::Tooltip::new(
                                        "Synthesize selected cards (or all cards) into a creative brief in Prompt",
                                    )
                                    .build(window, cx)
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, window, cx| {
                                        this.compose_collage_to_prompt(window, cx);
                                        cx.stop_propagation();
                                    }),
                                )
                                .child(compose_lbl),
                        )
                        .when(self.workspace.dir.is_some(), |r| {
                            r.child(
                                div()
                                    .id("deck-collage-export")
                                    .test_support()
                                    .cursor_pointer()
                                    .text_base()
                                    .text_color(muted_fg)
                                    .hover(|s| s.text_color(primary).underline())
                                    .tooltip(|window, cx| {
                                        gpui_kit::component::tooltip::Tooltip::new(
                                            "Append Collage cards into workspace moodboard.md",
                                        )
                                        .build(window, cx)
                                    })
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, window, cx| {
                                            this.export_collage_to_moodboard(Some(window), cx);
                                            cx.stop_propagation();
                                        }),
                                    )
                                    .child("Save Board"),
                            )
                        })
                        .child(
                            div()
                                .id("deck-collage-clear")
                                .test_support()
                                .cursor_pointer()
                                .text_base()
                                .text_color(muted_fg)
                                .hover(|s| s.text_color(danger).underline())
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.clear_deck_collage(cx);
                                        cx.stop_propagation();
                                    }),
                                )
                                .child("Clear"),
                        ),
                )
            });

        let mut root = div()
            .id("jinrai-deck-collage")
            .test_support()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .child(top_bar);

        if total_cards == 0 {
            return root.child(
                div()
                    .id("deck-collage-empty")
                    .test_support()
                    .flex_1()
                    .p_5()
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
                            .child("Living Text & Visual Collage"),
                    )
                    .child(
                        div()
                            .max_w(px(440.))
                            .text_base()
                            .text_color(muted_fg)
                            .child(
                                "Pin evocative words, color palettes, visual renders, Sparks, and /diverge beats side-by-side — then compose any selection straight into your Prompt.",
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_center()
                            .gap_3()
                            .child(
                                div()
                                    .id("collage-empty-web")
                                    .cursor_pointer()
                                    .px_3()
                                    .py_1()
                                    .rounded_full()
                                    .bg(secondary.opacity(0.8))
                                    .border_1()
                                    .border_color(border)
                                    .hover(|s| s.border_color(primary).text_color(primary))
                                    .text_base()
                                    .font_semibold()
                                    .text_color(fg)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| {
                                            this.set_deck_view(DeckViewMode::WordWeb, cx);
                                            cx.stop_propagation();
                                        }),
                                    )
                                    .child("✦ Word-Web"),
                            )
                            .child(
                                div()
                                    .id("collage-empty-spark")
                                    .cursor_pointer()
                                    .px_3()
                                    .py_1()
                                    .rounded_full()
                                    .bg(secondary.opacity(0.8))
                                    .border_1()
                                    .border_color(border)
                                    .hover(|s| s.border_color(primary).text_color(primary))
                                    .text_base()
                                    .font_semibold()
                                    .text_color(fg)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| {
                                            this.set_deck_view(DeckViewMode::Spark, cx);
                                            cx.stop_propagation();
                                        }),
                                    )
                                    .child("✦ Spark Board"),
                            )
                            .child(
                                div()
                                    .id("collage-empty-gallery")
                                    .cursor_pointer()
                                    .px_3()
                                    .py_1()
                                    .rounded_full()
                                    .bg(secondary.opacity(0.8))
                                    .border_1()
                                    .border_color(border)
                                    .hover(|s| s.border_color(primary).text_color(primary))
                                    .text_base()
                                    .font_semibold()
                                    .text_color(fg)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| {
                                            this.set_deck_view(DeckViewMode::Grid, cx);
                                            cx.stop_propagation();
                                        }),
                                    )
                                    .child("✦ Gallery"),
                            ),
                    )
                    .child(
                        div()
                            .text_base()
                            .text_color(muted_fg.opacity(0.82))
                            .child("Tip: type a single word, a scene note, or `#1E2A32 #C89B3C Harbor Brass` above."),
                    ),
            );
        }

        let parse_hex = |hex: &str| -> Option<u32> {
            let trimmed = hex.trim().trim_start_matches('#');
            if trimmed.len() == 6 {
                u32::from_str_radix(trimmed, 16).ok()
            } else {
                None
            }
        };

        let word_cards: Vec<&CollageCard> = self
            .deck
            .collage_cards
            .iter()
            .filter(|c| c.kind == CollageCardKind::Word)
            .collect();
        let rich_cards: Vec<&CollageCard> = self
            .deck
            .collage_cards
            .iter()
            .filter(|c| c.kind != CollageCardKind::Word)
            .collect();

        let mut scroll_col = div()
            .id("jinrai-deck-collage-scroll")
            .test_support()
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.deck.collage_scroll)
            .p_2p5()
            .pr_3()
            .flex()
            .flex_col()
            .gap_3();

        // ── 1. Pinned Vocabulary Chips Strip ──
        if !word_cards.is_empty() {
            let mut chips_wrap = div()
                .id("deck-collage-words-strip")
                .test_support()
                .flex_shrink_0()
                .w_full()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_1p5();

            for (wi, card) in word_cards.iter().enumerate() {
                let is_sel = self.deck.collage_selected.contains(&card.id);
                let id_sel = card.id.clone();
                let id_del = card.id.clone();
                let word_jump = card.title.clone();
                let short_gloss: String = card.body.chars().take(36).collect();
                let has_more = card.body.chars().count() > 36;
                chips_wrap = chips_wrap.child(
                    div()
                        .id(SharedString::from(format!("collage-word-chip-{wi}")))
                        .test_support()
                        .px_2()
                        .py_1()
                        .rounded_full()
                        .bg(if is_sel {
                            primary.opacity(0.18)
                        } else {
                            secondary.opacity(0.75)
                        })
                        .border_1()
                        .border_color(if is_sel { primary } else { border })
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(
                            div()
                                .id(SharedString::from(format!("collage-word-sel-{wi}")))
                                .cursor_pointer()
                                .text_base()
                                .text_color(if is_sel { primary } else { muted_fg })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.toggle_collage_card_select(&id_sel, cx);
                                        cx.stop_propagation();
                                    }),
                                )
                                .child(if is_sel { "✓" } else { "○" }),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("collage-word-open-{wi}")))
                                .cursor_pointer()
                                .text_base()
                                .font_semibold()
                                .text_color(fg)
                                .hover(|s| s.text_color(primary).underline())
                                .tooltip(|window, cx| {
                                    gpui_kit::component::tooltip::Tooltip::new(
                                        "Click to branch from this word in Word-Web",
                                    )
                                    .build(window, cx)
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, window, cx| {
                                        this.open_word_in_deck_web(
                                            word_jump.clone(),
                                            Some(window),
                                            cx,
                                        );
                                        cx.stop_propagation();
                                    }),
                                )
                                .child(card.title.clone()),
                        )
                        .when(!short_gloss.is_empty(), |el| {
                            el.child(
                                div()
                                    .text_base()
                                    .text_color(muted_fg)
                                    .child(if has_more {
                                        format!("· {short_gloss}…")
                                    } else {
                                        format!("· {short_gloss}")
                                    }),
                            )
                        })
                        .child(
                            div()
                                .id(SharedString::from(format!("collage-word-del-{wi}")))
                                .cursor_pointer()
                                .text_base()
                                .text_color(muted_fg)
                                .hover(|s| s.text_color(danger))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.delete_collage_card_by_id(&id_del, cx);
                                        cx.stop_propagation();
                                    }),
                                )
                                .child("×"),
                        ),
                );
            }
            scroll_col = scroll_col.child(chips_wrap);
        }

        // ── 2. Mixed-Media 2-Column Tactile Card Wall (Palettes, Visuals, Sparks, Notes) ──
        let render_rich_card = |idx: usize, card: &CollageCard| {
            let is_sel = self.deck.collage_selected.contains(&card.id);
            let id_sel = card.id.clone();
            let id_del = card.id.clone();
            let pull_frag = card.prompt_fragment();
            let accent_col = match card.kind {
                CollageCardKind::Spark => primary,
                CollageCardKind::Note => warning,
                CollageCardKind::Palette => primary,
                CollageCardKind::Image | CollageCardKind::Word => border,
            };

            let card_header = div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap_1p5()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .min_w_0()
                        .child(
                            div()
                                .id(SharedString::from(format!("collage-card-sel-{idx}")))
                                .test_support()
                                .cursor_pointer()
                                .text_base()
                                .font_semibold()
                                .text_color(if is_sel { primary } else { muted_fg })
                                .hover(|s| s.text_color(primary))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.toggle_collage_card_select(&id_sel, cx);
                                        cx.stop_propagation();
                                    }),
                                )
                                .child(if is_sel { "✓" } else { "○" }),
                        )
                        .child(
                            div()
                                .text_base()
                                .font_semibold()
                                .text_color(if card.kind == CollageCardKind::Note {
                                    warning
                                } else {
                                    primary
                                })
                                .truncate()
                                .child(card.kind.label()),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .id(SharedString::from(format!("collage-card-pull-{idx}")))
                                .cursor_pointer()
                                .text_base()
                                .font_semibold()
                                .text_color(primary)
                                .hover(|s| s.underline())
                                .tooltip(|window, cx| {
                                    gpui_kit::component::tooltip::Tooltip::new(
                                        "Pull this card into Prompt",
                                    )
                                    .build(window, cx)
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, window, cx| {
                                        this.pull_text_into_prompt(
                                            pull_frag.clone(),
                                            "Pulled Collage card into Prompt",
                                            window,
                                            cx,
                                        );
                                        cx.stop_propagation();
                                    }),
                                )
                                .child("→"),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("collage-card-del-{idx}")))
                                .cursor_pointer()
                                .text_base()
                                .text_color(muted_fg)
                                .hover(|s| s.text_color(danger))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.delete_collage_card_by_id(&id_del, cx);
                                        cx.stop_propagation();
                                    }),
                                )
                                .child("×"),
                        ),
                );

            let mut box_el = div()
                .id(SharedString::from(format!("collage-rich-card-{idx}")))
                .test_support()
                .flex_1()
                .min_w_0()
                .rounded_md()
                .overflow_hidden()
                .bg(if is_sel {
                    primary.opacity(0.10)
                } else {
                    secondary.opacity(0.55)
                })
                .border_1()
                .border_color(if is_sel { primary } else { border.opacity(0.75) })
                .flex()
                .flex_col();

            match card.kind {
                CollageCardKind::Palette if !card.hex_colors.is_empty() => {
                    // Full-width painted multi-color swatch strip!
                    let strip = div()
                        .w_full()
                        .h(px(32.))
                        .flex()
                        .flex_row()
                        .children(card.hex_colors.iter().filter_map(|hx| {
                            parse_hex(hx).map(|c| div().flex_1().h_full().bg(rgb(c)))
                        }));
                    box_el = box_el.child(strip).child(
                        div()
                            .p_2p5()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(card_header)
                            .when(!card.title.is_empty(), |el| {
                                el.child(
                                    div()
                                        .text_base()
                                        .font_semibold()
                                        .text_color(fg)
                                        .child(card.title.clone()),
                                )
                            })
                            .child(
                                div()
                                    .text_base()
                                    .font_family(mono_font.clone())
                                    .text_color(muted_fg)
                                    .child(card.hex_colors.join("  ·  ")),
                            )
                            .when(!card.body.is_empty(), |el| {
                                el.child(
                                    div()
                                        .text_base()
                                        .text_color(fg.opacity(0.86))
                                        .child(card.body.clone()),
                                )
                            }),
                    );
                }
                CollageCardKind::Image => {
                    let media_pb = card.media_path.as_ref().map(PathBuf::from);
                    let img_preview = if let Some(ref p) = media_pb
                        && p.is_file()
                    {
                        let thumb_src = self
                            .thumbs_dir
                            .as_deref()
                            .and_then(|td| lookup_cached_thumbnail(p, td, 360))
                            .unwrap_or_else(|| p.clone());
                        let p_inspect = p.clone();
                        div()
                            .id(SharedString::from(format!("collage-img-open-{idx}")))
                            .w_full()
                            .h(px(136.))
                            .bg(theme.background)
                            .cursor_pointer()
                            .overflow_hidden()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    if let Some(pos) =
                                        this.deck.items.iter().position(|it| it.path == p_inspect)
                                    {
                                        this.select_deck_item_inspect(pos, cx);
                                    }
                                    cx.stop_propagation();
                                }),
                            )
                            .child(
                                img(thumb_src)
                                    .w_full()
                                    .h_full()
                                    .object_fit(gpui_kit::gpui::ObjectFit::Cover),
                            )
                            .into_any_element()
                    } else {
                        div()
                            .w_full()
                            .h(px(80.))
                            .bg(theme.background)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(Icon::new(IconName::Image).large().text_color(muted_fg))
                            .into_any_element()
                    };
                    box_el = box_el.child(img_preview).child(
                        div()
                            .p_2p5()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(card_header)
                            .when(!card.title.is_empty(), |el| {
                                el.child(
                                    div()
                                        .text_base()
                                        .font_semibold()
                                        .text_color(fg)
                                        .truncate()
                                        .child(card.title.clone()),
                                )
                            })
                            .when(!card.body.is_empty(), |el| {
                                let clipped: String = card.body.chars().take(160).collect();
                                let ell = if card.body.chars().count() > 160 {
                                    "…"
                                } else {
                                    ""
                                };
                                el.child(
                                    div()
                                        .text_base()
                                        .text_color(muted_fg)
                                        .child(format!("{clipped}{ell}")),
                                )
                            }),
                    );
                }
                _ => {
                    box_el = box_el
                        .border_l_2()
                        .border_color(if is_sel { primary } else { accent_col })
                        .p_2p5()
                        .gap_1()
                        .child(card_header)
                        .when(!card.title.is_empty(), |el| {
                            el.child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(fg)
                                    .child(card.title.clone()),
                            )
                        })
                        .when(!card.body.is_empty(), |el| {
                            el.child(
                                div()
                                    .text_base()
                                    .text_color(fg.opacity(0.88))
                                    .child(card.body.clone()),
                            )
                        });
                }
            }
            box_el
        };

        for (row_idx, pair) in rich_cards.chunks(2).enumerate() {
            let mut row = div().w_full().flex().flex_row().items_stretch().gap_2();
            for (col_idx, card) in pair.iter().enumerate() {
                let idx = row_idx * 2 + col_idx;
                row = row.child(render_rich_card(idx, card));
            }
            scroll_col = scroll_col.child(row);
        }

        root = root.child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .w_full()
                .child(scroll_col)
                .child(Scrollbar::vertical(&self.deck.collage_scroll)),
        );
        root
    }
}
