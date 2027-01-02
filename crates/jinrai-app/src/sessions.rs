use crate::*;

impl JinraiApp {
    /// Rebuilds the cached transcript text and updates ONLY the currently visible view.
    /// Alternate views (Raw, Images OFF) stay dirty and sync lazily on first toggle (0 ms idle cost!).
    pub(crate) fn sync_results_views(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        self.sync_results_views_inner(window, false, cx);
    }

    /// Streaming fast path: reuses cached static turn prefix `0..N-1`, skips per-token thumbnail
    /// `stat()` storms, and only parses diagrams if a diagram fence is actually present.
    pub(crate) fn sync_results_views_streaming(&mut self, cx: &mut Context<Self>) {
        self.sync_results_views_inner(None, true, cx);
    }

    fn sync_results_views_inner(
        &mut self,
        window: Option<&mut Window>,
        is_streaming_chunk: bool,
        cx: &mut Context<Self>,
    ) {
        let raw_md = self.build_transcript_markdown_cached();
        self.results.cached_transcript_raw = raw_md;
        self.results.images_dirty = true;
        self.results.links_dirty = true;
        self.results.raw_dirty = true;
        self.ensure_active_results_view_synced(window, cx);
        if !is_streaming_chunk
            && self.results.markdown_formatted
            && self.results.images_enabled
        {
            let md_snapshot = self.results.cached_transcript_raw.clone();
            self.prewarm_session_thumbnails(&md_snapshot, cx);
        }
    }


    pub(crate) fn ensure_active_results_view_synced(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if !self.results.markdown_formatted {
            if self.results.raw_dirty
                && let Some(win) = window
            {
                let raw = self.results.cached_transcript_raw.clone();
                self.results.raw_state.update(cx, |st, cx| {
                    st.set_value(raw, win, cx);
                });
                self.results.raw_dirty = false;
            }
            return;
        }
        if self.results.images_enabled {
            if self.results.images_dirty {
                let raw = &self.results.cached_transcript_raw;
                let has_diagrams = raw.contains("```mermaid")
                    || raw.contains("```chart")
                    || raw.contains("~~~mermaid")
                    || raw.contains("~~~chart");
                let rendered_owned;
                let text_to_render: &str = if has_diagrams {
                    rendered_owned = materialize_markdown_diagrams(
                        raw,
                        &default_diagrams_cache_dir(),
                        &diagram_palette_from_theme(cx.theme()),
                    );
                    &rendered_owned
                } else {
                    raw
                };
                self.results.md_images.update(cx, |st, cx| {
                    st.set_text(text_to_render, cx);
                });
                self.results.images_dirty = false;
            }
        } else if self.results.links_dirty {
            let links = strip_markdown_images_to_links(&self.results.cached_transcript_raw);
            self.results.md_links.update(cx, |st, cx| {
                st.set_text(&links, cx);
            });
            self.results.links_dirty = false;
        }
    }


    pub(crate) fn active_doc_raw_text(&self) -> String {
        if self.workspace.pending_approvals.is_empty() {
            if let Some(html) = self.doc.active_html.as_ref() {
                return html.raw_html.clone();
            }
            if let Some(word) = self.doc.active_word.as_ref() {
                return word.view_markdown(
                    self.doc.active_word_section,
                    self.doc.active_word_show_comments,
                );
            }
            if let Some(pdf) = self.doc.active_pdf.as_ref() {
                return pdf
                    .page(self.doc.active_pdf_page)
                    .map(|p| p.text.clone())
                    .unwrap_or_default();
            }
            if let Some(word) = self.doc.active_word.as_ref()
            && self.workspace.pending_approvals.is_empty()
        {
            let mut parts = vec![
                word.kind.label().to_string(),
                format!("{} sections", word.sections.len()),
                format!("{} words", word.total_words),
            ];
            if !word.comments.is_empty() {
                parts.push(format!("{} comments", word.comments.len()));
            }
            let tracked = word.tracked_insertions + word.tracked_deletions;
            if tracked > 0 {
                parts.push(format!("{tracked} tracked edits"));
            }
            parts.push("Read-Only".to_string());
            parts.push(format!("{:.1} ms", word.parse_ms));
            return parts.join(" • ");
        }
        if let Some(deck) = self.doc.active_deck.as_ref() {
                return deck.slide_plain_text(self.doc.active_deck_slide, self.doc.active_deck_show_notes);
            }
        }
        self.doc.content.to_string()
    }


    pub(crate) fn sync_doc_views(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        let is_plain_markdown = self.workspace.pending_approvals.is_empty()
            && self.doc.active_table.is_none()
            && self.doc.active_structured.is_none()
            && self.doc.active_pdf.is_none()
            && self.doc.active_html.is_none()
            && self.doc.active_word.is_none()
            && self.doc.active_deck.is_none();
        let md_content = if is_plain_markdown
            && let Some(node) = self
                .doc
                .active_md_node
                .and_then(|id| self.doc.active_md_tree.get(id))
        {
            if let Some(s_idx) = self.doc.active_md_sent {
                let sents = self.active_md_sentences();
                let raw_doc = self.doc.content.as_ref();
                if let Some(w_idx) = self.doc.active_md_word {
                    let words = self.active_md_words();
                    words
                        .get(w_idx.saturating_sub(1))
                        .map(|w| w.text.clone())
                        .unwrap_or_else(|| node.snippet(raw_doc).to_string())
                } else {
                    sents
                        .get(s_idx.saturating_sub(1))
                        .map(|s| {
                            raw_doc[s.byte_start.min(raw_doc.len())..s.byte_end.min(raw_doc.len())]
                                .to_string()
                        })
                        .unwrap_or_else(|| node.snippet(raw_doc).to_string())
                }
            } else {
                node.snippet(self.doc.content.as_ref()).to_string()
            }
        } else if is_plain_markdown
            && (self.doc.active_md_para.is_some()
                || self.doc.active_md_sent.is_some()
                || self.doc.active_md_word.is_some())
        {
            let active_sec = self
                .doc
                .active_md_section
                .and_then(|i| self.doc.active_md_sections.get(i));
            let para_range = self.doc.active_md_para.map(|p| (p, p));
            let sent_range = self.doc.active_md_sent.map(|s| (s, s));
            let word_range = self.doc.active_md_word.map(|w| (w, w));
            extract_markdown_prose_slice(
                self.doc.content.as_ref(),
                active_sec,
                para_range,
                sent_range,
                word_range,
            )
            .map(|(_, _, slice)| slice)
            .unwrap_or_else(|| {
                active_sec
                    .map(|sec| sec.snippet(self.doc.content.as_ref()).to_string())
                    .unwrap_or_else(|| self.doc.content.to_string())
            })
        } else if is_plain_markdown
            && let Some(sec) = self
                .doc.active_md_section
                .and_then(|i| self.doc.active_md_sections.get(i))
        {
            sec.snippet(self.doc.content.as_ref()).to_string()
        } else {
            self.doc.content.to_string()
        };
        let md_rendered = if is_plain_markdown {
            materialize_markdown_diagrams(
                &md_content,
                &default_diagrams_cache_dir(),
                &diagram_palette_from_theme(cx.theme()),
            )
        } else {
            md_content
        };
        self.doc.md_state.update(cx, |st, cx| {
            st.set_text(&md_rendered, cx);
        });
        self.doc.raw_dirty = true;
        if !self.results.markdown_formatted
            && let Some(win) = window
        {
            let raw_content = self.active_doc_raw_text();
            self.doc.raw_state.update(cx, |st, cx| {
                st.set_value(raw_content, win, cx);
            });
            self.doc.raw_dirty = false;
        }
    }


    pub(crate) fn active_session_name(&self) -> String {
        self.sessions
            .iter()
            .find(|s| s.id == self.active_session_id)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| "Default".to_string())
    }


    pub(crate) fn persist_config(&mut self) {
        self.config.ollama.default_url = self.llm.api_base.clone();
        self.config.ui.theme_mode = if self.layout.dark_mode {
            "dark".to_string()
        } else {
            "light".to_string()
        };
        self.config.ui.markdown_formatted = self.results.markdown_formatted;
        self.config.ui.brief_mode = self.results.brief_mode;
        self.config.ui.show_images = self.results.images_enabled;
        self.config.ui.kobo_rail_width = self.kobo.rail_width;
        self.config.ui.kobo_inspector_width = self.kobo.inspector_width;
        self.config.ui.kobo_prompt_height = self.kobo.prompt_height;
        self.config.ui.kobo_milestone_prompt_height = self.kobo.milestone_prompt_height;
        self.config.ui.kobo_gallery_height = self.kobo.gallery_height;
        self.config.editor.spellcheck = self.prompt.spell_enabled;
        self.config.editor.vim_mode = self.prompt.vim_enabled;
        self.config.editor.grammar = self.prompt.grammar_enabled;
        self.config.editor.autocorrect = self.prompt.autocorrect_enabled;
        self.config.editor.grammar_mode = self.prompt.grammar_mode.as_str().to_string();
        self.config.editor.grammar_dialect = self.prompt.grammar_dialect.as_str().to_string();
        self.config.editor.grammar_ignored_rules = self.prompt.grammar_ignored_rules.clone();
        if let Some(path) = &self.config_path {
            let _ = self.config.save(path);
        }
    }


    pub(crate) fn current_workspace_layout_mode(&self) -> WorkspaceLayoutMode {
        if self.layout.zen_mode {
            WorkspaceLayoutMode::Shosai
        } else if self.layout.kobo_mode {
            WorkspaceLayoutMode::Kobo
        } else {
            WorkspaceLayoutMode::Chat
        }
    }

    pub(crate) fn persist_session_workspace_layout_mode(&mut self) {
        let mode = self.current_workspace_layout_mode();
        let _ = self
            .store
            .update_session_workspace_layout_mode(&self.active_session_id, mode);
        if let Some(s) = self
            .sessions
            .iter_mut()
            .find(|s| s.id == self.active_session_id)
        {
            s.workspace_layout_mode = mode;
        }
    }

    pub(crate) fn reset_kobo_canvas_for_session_switch(&mut self) {
        self.kobo.path = None;
        self.kobo.filename.clear();
        self.kobo.natural_size = None;
        self.kobo.has_alpha = false;
        self.kobo.checkerboard_override = None;
        self.kobo.before_path = None;
        self.kobo.showing_before = false;
        self.kobo.timeline = None;
        self.kobo.inspected_milestone_id = None;
        self.kobo.milestone_panel_active = false;
        self.kobo.replay_queue.clear();
        self.kobo.active_replay_node_id = None;
        self.kobo.staged_milestone_op = None;
        self.kobo.active_chain_anchor = None;
        self.kobo.last_chain_output = None;
        self.kobo.mask_strokes.clear();
        self.kobo.mask_redo.clear();
        self.kobo.mask_invert = false;
        self.kobo.mask_painting = false;
        self.kobo.mask_preview_cache = (0, 0, Vec::new());
        self.kobo.brush_cursor_img_pos = None;
        self.kobo.outpaint_pad = OutpaintPadding::default();
        self.kobo.outpaint_aspect_preset = None;
        self.kobo.outpaint_drag = None;
        self.kobo.outpaint_hover_handle = None;
        self.kobo.cutout_drag = None;
        self.kobo.crop_rect = (0.05, 0.05, 0.95, 0.95);
        self.kobo.crop_aspect = None;
        self.kobo.crop_drag = None;
        self.kobo.crop_hover_handle = None;
        self.kobo.drag = None;
        self.kobo.active_resize = None;
        self.kobo.zoom = 1.0;
        self.kobo.pan = (0.0, 0.0);
        self.kobo.last_prompt_expanded = false;
        self.kobo.prompt_history.clear();
        self.kobo.prompt_history_idx = None;
        self.kobo.prompt_history_draft.clear();
        self.kobo.last_deleted_tip_op = None;
        self.overlays.kobo_milestone_context_menu = None;
    }

    pub(crate) fn cleanup_active_mode_before_session_switch(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.layout.zen_mode {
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
        if self.layout.kobo_mode {
            self.layout.kobo_mode = false;
            if let Some(prev_bar) = self.kobo.pre_kobo_bar_mode.take() {
                self.layout.model_bar_mode = prev_bar;
            }
        }
        self.reset_kobo_canvas_for_session_switch();
    }

    pub(crate) fn apply_session_workspace_layout_mode(
        &mut self,
        mode: WorkspaceLayoutMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match mode {
            WorkspaceLayoutMode::Chat => {
                self.layout.zen_mode = false;
                self.layout.kobo_mode = false;
                self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
            }
            WorkspaceLayoutMode::Shosai => {
                self.enter_zen_mode_internal(false, window, cx);
            }
            WorkspaceLayoutMode::Kobo => {
                self.refresh_deck_items();
                self.enter_kobo_mode_internal(false, window, cx);
            }
        }
    }

    pub(crate) fn persist_session_layout(&mut self) {
        let _ = self.store.update_session_layout(
            &self.active_session_id,
            self.layout.sidebar_open,
            self.layout.sidebar_width,
            self.layout.doc_col_open,
            self.layout.doc_width,
            self.layout.prompt_height,
        );
        if let Some(s) = self
            .sessions
            .iter_mut()
            .find(|s| s.id == self.active_session_id)
        {
            s.sidebar_open = Some(self.layout.sidebar_open);
            s.sidebar_width = Some(self.layout.sidebar_width);
            s.workspace_pane_open = self.layout.doc_col_open;
            s.doc_width = Some(self.layout.doc_width);
            s.prompt_height = Some(self.layout.prompt_height);
        }
    }


    pub(crate) fn apply_session_layout(&mut self, sess: &SessionRecord) {
        self.layout.maximized_pane = None;
        self.layout.sidebar_open = sess.sidebar_open.unwrap_or(self.config.ui.sidebar_open);
        self.layout.sidebar_width = sess
            .sidebar_width
            .unwrap_or(self.config.ui.sidebar_width)
            .clamp(160.0, 1400.0);
        self.layout.doc_col_open = sess.workspace_pane_open;
        self.layout.collage_mode = sess.collage_mode;
        self.layout.doc_width = sess
            .doc_width
            .unwrap_or(self.config.ui.doc_column_width)
            .clamp(240.0, 3200.0);
        self.layout.prompt_height = sess
            .prompt_height
            .unwrap_or(self.config.ui.prompt_height)
            .clamp(96.0, 2200.0);
    }


    pub(crate) fn persist_session_toggles(&mut self) {
        let _ = self.store.update_session_toggles(
            &self.active_session_id,
            self.llm.session_thinking_pref,
            self.llm.online_enabled,
            self.results.images_enabled,
            self.comfy.diffusion_enabled,
        );
        if let Some(s) = self
            .sessions
            .iter_mut()
            .find(|s| s.id == self.active_session_id)
        {
            s.thinking = self.llm.session_thinking_pref;
            s.online = self.llm.online_enabled;
            s.images = self.results.images_enabled;
            s.comfy_enabled = self.comfy.diffusion_enabled;
        }
    }

    pub(crate) fn set_reasoning_effort(
        &mut self,
        effort: ReasoningEffort,
        cx: &mut Context<Self>,
    ) {
        self.llm.reasoning_effort = effort;
        let _ = self
            .store
            .update_session_reasoning_effort(&self.active_session_id, effort);
        if let Some(s) = self
            .sessions
            .iter_mut()
            .find(|s| s.id == self.active_session_id)
        {
            s.reasoning_effort = effort;
        }
        self.status_text = SharedString::from(format!(
            "Reasoning Effort: {}",
            effort.display_label()
        ));
        cx.notify();
    }


    /// Tracks manual scroll-up vs scroll-down-to-bottom on Results and keeps the viewport pinned
    /// to the most recent prompt, streaming token, or newly decoded ComfyUI image when autoscroll is active.
    pub(crate) fn sync_results_scroll_state(&mut self) {
        let cur_off_y: f32 = self.results.scroll.offset().y.into();
        let cur_max_y: f32 = self.results.scroll.max_offset().y.into();
        let (prev_off_y, prev_max_y) = self.results.last_metrics.get();

        if cur_max_y <= 1.0 {
            self.results.autoscroll = true;
        } else if self.results.autoscroll {
            // Detect manual upward scroll (e.g., scrollbar thumb drag upward).
            // Content growth only increases `max_y` and never pushes `offset.y` upward.
            if cur_off_y > prev_off_y + 2.0 && cur_max_y >= prev_max_y - 2.0 {
                self.results.autoscroll = false;
            }
        } else {
            // In manual scroll mode: if user scrolled/dragged back down to the bottom, re-engage autoscroll!
            let dist_from_bottom = cur_max_y + cur_off_y;
            if dist_from_bottom <= 16.0 && cur_off_y < prev_off_y - 0.5 {
                self.results.autoscroll = true;
            }
        }

        if self.results.autoscroll {
            self.results.scroll.scroll_to_bottom();
        }
    }


    pub(crate) fn jump_results_to_bottom(&mut self, cx: &mut Context<Self>) {
        self.results.autoscroll = true;
        self.results.scroll.scroll_to_bottom();
        cx.notify();
    }


    pub(crate) fn start_edit_turn_by_id(
        &mut self,
        turn_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.llm.busy {
            self.status_text = SharedString::from("Wait for generation to finish before editing");
            cx.notify();
            return;
        }
        let mut entry_num = 0usize;
        let mut found: Option<TurnRecord> = None;
        for t in &self.turns {
            if t.role == "user" {
                entry_num += 1;
                if t.id == turn_id {
                    found = Some(t.clone());
                    break;
                }
            }
        }
        let Some(target) = found else {
            self.status_text = SharedString::from("Entry not found in this session");
            cx.notify();
            return;
        };
        if self.prompt.editing_turn.is_none() {
            self.prompt.edit_saved_draft = self.prompt.input.read(cx).value().to_string();
        }
        self.prompt.editing_turn = Some((target.id.clone(), target.seq, entry_num));
        let primed_cmd = target.content.trim_start().starts_with('/')
            && self.prime_prompt_from_slash_text(&target.content, true, window, cx);
        if !primed_cmd {
            self.prompt.armed_action = None;
            self.set_prompt_text_at_end(target.content.clone(), true, window, cx);
            self.sync_prompt_placeholder(window, cx);
            if self.prompt.vim_enabled {
                self.prompt.vim.mode = VimMode::Insert;
                self.sync_vim_cursor(cx);
            }
        }
        let is_comfy_entry = parse_slash_command(&target.content)
            .map(|(s, _)| {
                matches!(
                    s.cmd,
                    "/create-image"
                        | "/render"
                        | "/edit-image"
                        | "/pose-image"
                        | "/inpaint-image"
                        | "/outpaint-image"
                        | "/cutout-image"
                        | "/crop-image"
                        | "/upscale-image"
                )
            })
            .unwrap_or(false)
            || self
                .turns
                .iter()
                .position(|t| t.id == target.id)
                .and_then(|idx| self.turns.get(idx + 1))
                .map(|next| next.role == "assistant" && next.model.starts_with("ComfyUI"))
                .unwrap_or(false);
        self.status_text = SharedString::from(if is_comfy_entry {
            format!(
                "Editing ComfyUI Entry #{entry_num} — Ctrl+Enter re-renders directly in ComfyUI, Esc cancels"
            )
        } else {
            format!("Editing Entry #{entry_num} in place — Ctrl+Enter updates & re-runs, Esc cancels")
        });
        cx.notify();
    }


    pub(crate) fn start_edit_last_entry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(last_id) = self
            .turns
            .iter()
            .rev()
            .find(|t| t.role == "user")
            .map(|t| t.id.clone())
        {
            self.start_edit_turn_by_id(&last_id, window, cx);
        } else {
            self.status_text = SharedString::from("No user entry to edit in this session");
            cx.notify();
        }
    }


    pub(crate) fn request_delete_entry_by_id(&mut self, turn_id: &str, cx: &mut Context<Self>) {
        if self.llm.busy {
            self.status_text = SharedString::from("Wait for generation to finish before deleting");
            cx.notify();
            return;
        }
        let mut entry_num = 0usize;
        for t in &self.turns {
            if t.role == "user" {
                entry_num += 1;
            }
            if t.id == turn_id {
                let display_num = entry_num.max(1);
                let preview: String = if t.kind == TurnKind::ComfyRender || t.model.starts_with("ComfyUI") {
                    format!(
                        "{} image",
                        if t.model.is_empty() { "ComfyUI" } else { t.model.as_str() }
                    )
                } else {
                    t.content
                        .replace('\n', " ")
                        .chars()
                        .take(96)
                        .collect()
                };
                self.overlays.pending_delete_turn = Some((t.id.clone(), display_num, preview));
                cx.notify();
                return;
            }
        }
    }


    pub(crate) fn confirm_delete_entry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((turn_id, entry_num, _)) = self.overlays.pending_delete_turn.take() else {
            return;
        };
        if self
            .prompt.editing_turn
            .as_ref()
            .map(|(id, _, _)| id == &turn_id)
            .unwrap_or(false)
        {
            self.prompt.editing_turn = None;
        }
        // Collect prompts from the turn(s) about to be deleted so we can prune them from
        // `prompt_history` as well (covering both chat prompts and ComfyUI render prompts).
        let mut deleted_prompts: Vec<String> = Vec::new();
        if let Some(idx) = self.turns.iter().position(|t| t.id == turn_id) {
            let mut end = idx + 1;
            if self.turns[idx].role == "user" {
                while end < self.turns.len()
                    && matches!(self.turns[end].role.as_str(), "assistant" | "error")
                {
                    end += 1;
                }
            }
            for t in &self.turns[idx..end] {
                if t.role == "user" {
                    let trimmed = t.content.trim();
                    if !trimmed.is_empty() {
                        deleted_prompts.push(trimmed.to_string());
                    }
                } else if t.kind == TurnKind::ComfyRender {
                    for card in extract_prompt_cards(&t.content) {
                        let trimmed = card.trim();
                        if !trimmed.is_empty() {
                            deleted_prompts.push(trimmed.to_string());
                        }
                    }
                }
            }
        }
        match self
            .store
            .delete_entry_by_user_turn_id(&self.active_session_id, &turn_id)
        {
            Ok(n) if n > 0 => {
                self.turns = self
                    .store
                    .list_turns(&self.active_session_id)
                    .unwrap_or_default();
                if !deleted_prompts.is_empty() {
                    let sid = self.active_session_id.clone();
                    for p in &deleted_prompts {
                        let still_present = self.turns.iter().any(|t| {
                            (t.role == "user" && t.content.trim() == p.as_str())
                                || (t.kind == TurnKind::ComfyRender
                                    && extract_prompt_cards(&t.content)
                                        .iter()
                                        .any(|c| c.trim() == p.as_str()))
                        });
                        if !still_present {
                            if !self.store.is_prompt_history_seeded(&sid).unwrap_or(false) {
                                let db_hist = self
                                    .store
                                    .list_prompt_history(&sid, 500)
                                    .unwrap_or_default();
                                let merged = merge_session_prompt_history(&self.turns, &db_hist);
                                let _ = self.store.seed_prompt_history_from_turns(&sid, &merged);
                            }
                            let _ = self.store.delete_prompt_history_entry(&sid, p);
                        }
                    }
                }
                self.llm.last_prompt_tokens = None;
                self.reload_session_prompt_intelligence();
                self.sync_results_views(Some(window), cx);
                self.status_text = SharedString::from(format!(
                    "Deleted Entry #{entry_num} ({n} {}) — removed from context",
                    if n == 1 { "message" } else { "messages" }
                ));
            }
            Ok(_) => {
                self.status_text = SharedString::from("Entry already removed");
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Delete failed: {err}"));
            }
        }
        cx.notify();
    }


    pub(crate) fn cancel_edit_last_entry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.prompt.editing_turn.is_none() {
            return;
        }
        self.prompt.editing_turn = None;
        self.prompt.armed_action = None;
        let restored = std::mem::take(&mut self.prompt.edit_saved_draft);
        self.set_prompt_text_at_end(restored, false, window, cx);
        self.sync_prompt_placeholder(window, cx);
        self.status_text = SharedString::from("Entry edit cancelled");
        cx.notify();
    }


    pub(crate) fn request_delete_last_entry(&mut self, cx: &mut Context<Self>) {
        if let Some(last_user) = self.turns.iter().rev().find(|t| t.role == "user") {
            let id = last_user.id.clone();
            self.request_delete_entry_by_id(&id, cx);
        } else {
            self.status_text = SharedString::from("No entries to delete");
            cx.notify();
        }
    }


    #[cfg(test)]
    pub(crate) fn delete_last_entry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.llm.busy {
            self.status_text = SharedString::from("Wait for generation to finish before deleting");
            cx.notify();
            return;
        }
        self.prompt.editing_turn = None;
        match self.store.delete_last_entry_pair(&self.active_session_id) {
            Ok(0) => {
                self.status_text = SharedString::from("No entries to delete");
            }
            Ok(n) => {
                self.turns = self
                    .store
                    .list_turns(&self.active_session_id)
                    .unwrap_or_default();
                self.sync_results_views(Some(window), cx);
                self.status_text = SharedString::from(format!(
                    "Deleted last entry ({n} {}) — removed from context",
                    if n == 1 { "message" } else { "messages" }
                ));
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Delete failed: {err}"));
            }
        }
        cx.notify();
    }


    /// Always targets the actual latest non-empty assistant turn (never scans backwards across
    /// earlier turns in the session, so copying or yanking after a normal Q&A reply never pulls a
    /// stale image prompt card from 10 turns ago).
    pub(crate) fn latest_result_text(&self) -> Option<(String, bool)> {
        self.turns
            .iter()
            .rev()
            .find(|t| t.role == "assistant" && !t.content.trim().is_empty())
            .and_then(|t| {
                let best = extract_best_snippet(&t.content)?;
                let is_snippet = best.trim() != t.content.trim();
                Some((best, is_snippet))
            })
    }


    pub(crate) fn copy_last_reply(&mut self, cx: &mut Context<Self>) {
        let Some((text, is_card)) = self.latest_result_text() else {
            self.status_text = SharedString::from("No assistant reply to copy");
            cx.notify();
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.status_text = SharedString::from(if is_card {
            "Copied latest snippet to clipboard"
        } else {
            "Copied latest reply to clipboard"
        });
        cx.notify();
    }


    /// Smart `Ctrl+Shift+C`: if an editable input/prompt has an active text selection,
    /// copy the selection (Linux terminal convention); otherwise fall back to copying
    /// the latest prompt card or assistant reply.
    pub(crate) fn smart_copy_or_last_reply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.prompt.input.read(cx).focus_handle(cx).is_focused(window) {
            let ed = self.prompt.input.read(cx);
            let r = ed.selected_range();
            let text = ed.value().to_string();
            let s = r.start.min(text.len());
            let e = r.end.min(text.len());
            if s < e && text.is_char_boundary(s) && text.is_char_boundary(e) {
                cx.write_to_clipboard(ClipboardItem::new_string(text[s..e].to_string()));
                self.status_text = SharedString::from("Copied selection to clipboard");
                cx.notify();
                return;
            }
        }
        self.copy_last_reply(cx);
    }


    pub(crate) fn pull_text_into_prompt(
        &mut self,
        pulled: String,
        status: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (cur_text, sel_start, sel_end) = {
            let ed = self.prompt.input.read(cx);
            let r = ed.selected_range();
            (ed.value().to_string(), r.start, r.end)
        };
        if cur_text.trim().is_empty()
            && pulled.trim_start().starts_with('/')
            && self.prime_prompt_from_slash_text(&pulled, true, window, cx)
        {
            self.prompt.history_cursor = None;
            self.status_text = status.into();
            cx.notify();
            return;
        }
        let (next_text, next_cursor) = if cur_text.trim().is_empty() {
            let end = pulled.len();
            (pulled, end)
        } else {
            let s = sel_start.min(cur_text.len());
            let e = sel_end.min(cur_text.len()).max(s);
            let mut out = String::with_capacity(cur_text.len() + pulled.len());
            out.push_str(&cur_text[..s]);
            out.push_str(&pulled);
            let cur_after = out.len();
            out.push_str(&cur_text[e..]);
            (out, cur_after)
        };
        self.prompt.history_cursor = None;
        self.set_prompt_text_at(next_text, next_cursor, true, window, cx);
        self.on_prompt_changed(cx);
        self.sync_vim_cursor(cx);
        self.status_text = status.into();
        cx.notify();
    }


    pub(crate) fn pull_last_result_into_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((pulled, is_card)) = self.latest_result_text() else {
            self.status_text = SharedString::from("No assistant reply to yank into Prompt");
            cx.notify();
            return;
        };
        let status = if is_card {
            "Pulled latest snippet into Prompt"
        } else {
            "Pulled latest reply into Prompt"
        };
        self.pull_text_into_prompt(pulled, status, window, cx);
    }


    pub(crate) fn clear_prompt_undoable(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Ctrl+L cancels/discards the active Prompt Table Editor or Workspace file editor
        if self.doc.active_table_editor.is_some() {
            self.cancel_table_editor(Some(window), cx);
            return;
        }
        if self.workspace.editing_file.is_some() {
            self.cancel_edit_ws_file(window, cx);
            return;
        }
        let had_armed = self.prompt.armed_action.take().is_some();
        if had_armed {
            self.prompt.command_palette_open = false;
            self.prompt.command_palette_in_params = false;
            self.prompt.command_palette_browse_all = false;
            self.prompt.command_palette_anchor = None;
            self.sync_prompt_placeholder(window, cx);
        }
        let cur = self.prompt.input.read(cx).value().to_string();
        if !cur.trim().is_empty() {
            self.prompt.last_cleared_prompt = cur;
            self.prompt.input.update(cx, |inp, cx| {
                inp.set_value("", window, cx);
            });
            self.status_text = SharedString::from(if had_armed {
                "Cleared prompt & primed command (Ctrl+L again to restore text)"
            } else {
                "Prompt cleared (Ctrl+L again to restore)"
            });
        } else if had_armed {
            self.status_text = SharedString::from("Cleared primed command");
        } else if !self.prompt.last_cleared_prompt.is_empty() {
            let restored = std::mem::take(&mut self.prompt.last_cleared_prompt);
            self.set_prompt_text_at_end(restored, false, window, cx);
            self.status_text = SharedString::from("Restored cleared prompt");
        }
        cx.notify();
    }


    pub(crate) fn toggle_turn_thinking(&mut self, turn_id: &str, cx: &mut Context<Self>) {
        let currently_open = self
            .results.thinking_overrides
            .get(turn_id)
            .copied()
            .unwrap_or(!self.results.brief_mode);
        let next_open = !currently_open;
        self.results.thinking_overrides
            .insert(turn_id.to_string(), next_open);
        self.sync_results_views(None, cx);
        self.status_text = SharedString::from(if next_open {
            "Expanded thinking block"
        } else {
            "Collapsed thinking block"
        });
        cx.notify();
    }


    pub(crate) fn handle_markdown_link_click_with_event(
        &mut self,
        url: &str,
        click_count: usize,
        is_right_click: bool,
        click_pos: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(encoded_target) = url.strip_prefix("jinrai://open-doc/") {
            let target = decode_guide_uri_component(encoded_target);
            let target_trim = target.trim();
            if !target_trim.is_empty() && self.workspace.dir.is_some() {
                let prev_doc = self.workspace.active_doc.clone();
                if !self.layout.doc_col_open && !self.layout.zen_mode {
                    self.layout.doc_col_open = true;
                    self.persist_session_layout();
                }
                self.navigate_to_dataspace_address(target_trim, false, Some(window), cx);
                let cur_doc = self.workspace.active_doc.clone();
                if prev_doc.is_some() && prev_doc != cur_doc {
                    self.workspace.discussed_doc_return = prev_doc;
                }
                cx.notify();
            }
            return;
        }
        if let Some(turn_id) = url.strip_prefix("jinrai://toggle-think/") {
            self.toggle_turn_thinking(turn_id, cx);
            return;
        }
        if let Some(turn_id) = url.strip_prefix("jinrai://edit-turn/") {
            self.start_edit_turn_by_id(turn_id, window, cx);
            return;
        }
        if let Some(turn_id) = url.strip_prefix("jinrai://retry-turn/") {
            self.retry_failed_turn_by_id(turn_id, window, cx);
            return;
        }
        if let Some(turn_id) = url.strip_prefix("jinrai://retry-local/") {
            self.retry_turn_on_local(turn_id, window, cx);
            return;
        }
        if let Some(turn_id) = url.strip_prefix("jinrai://retry-no-think/") {
            self.retry_turn_with_thinking_off(turn_id, window, cx);
            return;
        }
        if let Some(turn_id) = url.strip_prefix("jinrai://retry-rep-1/") {
            self.retry_turn_with_rep_one(turn_id, window, cx);
            return;
        }
        if let Some(turn_id) = url.strip_prefix("jinrai://turn-actions/") {
            if self.results.turn_actions_popover.as_deref() == Some(turn_id) {
                self.results.turn_actions_popover = None;
            } else {
                self.results.turn_actions_popover = Some(turn_id.to_string());
            }
            cx.notify();
            return;
        }
        if let Some(turn_id) = url.strip_prefix("jinrai://fork-turn/") {
            self.request_fork_session_at_turn_by_id(turn_id, None, cx);
            return;
        }
        if let Some(cat_slug) = url.strip_prefix("jinrai://spark-reroll/") {
            self.run_offline_spark_turn(SparkCategory::parse(cat_slug), Some(window), cx);
            return;
        }
        if let Some(turn_id) = url.strip_prefix("jinrai://spark-pull/") {
            if let Some(t) = self.turns.iter().find(|t| t.id == turn_id) {
                let text = t.content.trim().to_string();
                self.pull_text_into_prompt(text, "Pulled Spark into Prompt", window, cx);
            }
            return;
        }
        if let Some(turn_id) = url.strip_prefix("jinrai://board-add-turn/") {
            if let Some(t) = self.turns.iter().find(|t| t.id == turn_id) {
                let txt = t.content.clone();
                self.add_snippet_to_moodboard("Pinned Note", &txt, Some(window), cx);
            }
            return;
        }
        if let Some(rest) = url.strip_prefix("jinrai://diverge-pull/") {
            if let Some((tid, idx)) = parse_turn_and_index_link(rest)
                && let Some(card) = self.find_diverge_card(tid, idx)
            {
                let label = format!("Pulled angle #{idx} into Prompt");
                self.pull_text_into_prompt(card.prompt_text(), label, window, cx);
            }
            return;
        }
        if let Some(rest) = url.strip_prefix("jinrai://diverge-branch/") {
            if let Some((tid, idx)) = parse_turn_and_index_link(rest)
                && let Some(card) = self.find_diverge_card(tid, idx)
            {
                let seed = card.prompt_text();
                self.request_fork_session_at_turn_by_id(
                    tid,
                    Some((
                        format!("Let's explore this direction further:\n\n{seed}"),
                        format!("Branched session for angle #{idx}"),
                    )),
                    cx,
                );
            }
            return;
        }
        if let Some(rest) = url.strip_prefix("jinrai://diverge-draw/") {
            if let Some((tid, idx)) = parse_turn_and_index_link(rest)
                && let Some(card) = self.find_diverge_card(tid, idx)
            {
                if !self.comfy.diffusion_enabled {
                    self.status_text =
                        SharedString::from("Enable Diffusion (Ctrl+Shift+G) first to draw this angle");
                    cx.notify();
                    return;
                }
                let clean_visual = strip_markdown_to_plain_text(&card.prompt_text());
                self.prime_command_mode("/render-image-prompt", &[], clean_visual, true, window, cx);
            }
            return;
        }
        if let Some(rest) = url.strip_prefix("jinrai://diverge-board/") {
            if let Some((tid, idx)) = parse_turn_and_index_link(rest)
                && let Some(card) = self.find_diverge_card(tid, idx)
            {
                self.add_snippet_to_moodboard(&card.heading, &card.body, Some(window), cx);
            }
            return;
        }
        if let Some(turn_id) = url.strip_prefix("jinrai://mood-render-all/") {
            if let Some(t) = self.turns.iter().find(|t| t.id == turn_id) {
                let frames = extract_mood_frames(&t.content);
                if !frames.is_empty() {
                    self.run_mood_strip_renders(frames, cx);
                }
            }
            return;
        }
        if let Some(rest) = url.strip_prefix("jinrai://mood-pull/") {
            if let Some((tid, idx)) = parse_turn_and_index_link(rest)
                && let Some(frame) = self.find_mood_frame(tid, idx)
            {
                self.pull_text_into_prompt(
                    frame.prompt,
                    format!("Pulled Frame {idx} prompt into Prompt"),
                    window,
                    cx,
                );
            }
            return;
        }
        if let Some(rest) = url.strip_prefix("jinrai://mood-render/") {
            if let Some((tid, idx)) = parse_turn_and_index_link(rest)
                && let Some(frame) = self.find_mood_frame(tid, idx)
            {
                if !self.comfy.diffusion_enabled {
                    self.status_text =
                        SharedString::from("Enable Diffusion (Ctrl+Shift+G) first to render frames");
                    cx.notify();
                    return;
                }
                self.prime_command_mode("/create-image", &[], frame.prompt, true, window, cx);
            }
            return;
        }
        if let Some(rest) = url.strip_prefix("jinrai://mood-board/") {
            if let Some((tid, idx)) = parse_turn_and_index_link(rest)
                && let Some(frame) = self.find_mood_frame(tid, idx)
            {
                self.add_snippet_to_moodboard(
                    &format!("Frame {} — {}", frame.index, frame.title),
                    &frame.prompt,
                    Some(window),
                    cx,
                );
            }
            return;
        }
        if let Some(turn_id) = url.strip_prefix("jinrai://retry-comfy-1mp/") {
            self.retry_comfy_turn_at_1mp(turn_id, window, cx);
            return;
        }
        if let Some(turn_id) = url.strip_prefix("jinrai://dismiss-err/") {
            self.dismiss_failed_turn_by_id(turn_id, window, cx);
            return;
        }
        if let Some(turn_id) = url.strip_prefix("jinrai://toggle-err-details/") {
            if !self.results.error_details_expanded.remove(turn_id) {
                self.results.error_details_expanded.insert(turn_id.to_string());
            }
            self.sync_results_views(Some(window), cx);
            cx.notify();
            return;
        }
        if let Some(turn_id) = url.strip_prefix("jinrai://toggle-render-prompt/") {
            if !self.results.render_prompt_expanded.remove(turn_id) {
                self.results.render_prompt_expanded.insert(turn_id.to_string());
            }
            self.sync_results_views(Some(window), cx);
            cx.notify();
            return;
        }
        if let Some(block_key) = url.strip_prefix("jinrai://toggle-edit-block/") {
            if !self.results.edit_blocks_expanded.remove(block_key) {
                self.results.edit_blocks_expanded.insert(block_key.to_string());
            }
            if block_key.starts_with("drawer-") {
                let raw = self.ai_drawer.reply_raw.clone();
                if self.layout.zen_mode
                    && (!self.ai_drawer.history.is_empty()
                        || self.ai_drawer.pending_prompt.is_some())
                {
                    self.rebuild_ai_drawer_markdown(None, cx);
                } else {
                    let formatted = format_turn_data_blocks_for_display(
                        "drawer-live",
                        &raw,
                        &self.results.edit_blocks_expanded,
                    );
                    self.ai_drawer.md_state.update(cx, |st, cx| {
                        st.set_text(&formatted, cx);
                    });
                }
            } else {
                self.sync_results_views(Some(window), cx);
            }
            cx.notify();
            return;
        }
        if let Some(tab) = url.strip_prefix("jinrai://open-providers/") {
            let which = if tab == "comfy" {
                ProvidersModalTab::ComfyUi
            } else {
                ProvidersModalTab::Llm
            };
            self.open_providers_modal(which, Some(window), cx);
            return;
        }
        if url == "jinrai://unlock-online" {
            if !self.config.providers.global_online {
                self.overlays.global_online_confirm_open = true;
                cx.notify();
            }
            return;
        }
        if let Some(turn_id) = url.strip_prefix("jinrai://delete-turn/") {
            self.request_delete_entry_by_id(turn_id, cx);
            return;
        }
        if let Some(turn_id) = url.strip_prefix("jinrai://render-card/") {
            self.prime_rerender_from_turn_id(turn_id, None, window, cx);
            return;
        }
        if let Some(turn_id) = url.strip_prefix("jinrai://run-edit-card/") {
            self.run_edit_prompt_card_by_turn_id(turn_id, false, window, cx);
            return;
        }
        if let Some(turn_id) = url.strip_prefix("jinrai://kobo-edit-card/") {
            self.run_edit_prompt_card_by_turn_id(turn_id, true, window, cx);
            return;
        }
        if let Some(id_str) = url.strip_prefix("jinrai://comfy-queue-drop/") {
            if let Ok(job_id) = id_str.parse::<u64>() {
                self.drop_queued_comfy_job(job_id, cx);
            }
            return;
        }
        if let Some(id_str) = url.strip_prefix("jinrai://comfy-queue-bump/") {
            if let Ok(job_id) = id_str.parse::<u64>() {
                self.bump_queued_comfy_job_next(job_id, cx);
            }
            return;
        }
        if url == "jinrai://comfy-queue-open" {
            self.open_timeline_to_queue(Some(window), cx);
            return;
        }
        if let Some(encoded) = url.strip_prefix("jinrai://guide-yank/") {
            let cmd = decode_guide_uri_component(encoded);
            if cmd.trim_start().starts_with('/')
                && self.prime_prompt_from_slash_text(&cmd, true, window, cx)
            {
                self.status_text = SharedString::from("Primed guide command");
                cx.notify();
                return;
            }
            self.pull_text_into_prompt(cmd, "Yanked guide command into Prompt", window, cx);
            return;
        }
        if let Some(action) = url.strip_prefix("jinrai://guide-open/") {
            self.execute_guide_open_action(action, window, cx);
            return;
        }
        if let Some(rest) = url.strip_prefix("jinrai://grammar-jump/") {
            if let Some((s_str, e_str)) = rest.split_once('/')
                && let (Ok(start), Ok(end)) = (s_str.parse::<usize>(), e_str.parse::<usize>())
            {
                self.jump_to_prompt_byte_range(start, end, window, cx);
            }
            return;
        }
        if let Some(rest) = url.strip_prefix("jinrai://grammar-fix/") {
            let mut parts = rest.splitn(3, '/');
            if let (Some(s_str), Some(e_str), Some(enc_rep)) =
                (parts.next(), parts.next(), parts.next())
                && let (Ok(start), Ok(end)) = (s_str.parse::<usize>(), e_str.parse::<usize>())
            {
                let rep = decode_guide_uri_component(enc_rep);
                self.apply_grammar_replacement_range(start, end, &rep, window, cx);
            }
            return;
        }
        if let Some(enc_rule) = url.strip_prefix("jinrai://grammar-ignore/") {
            let rule = decode_guide_uri_component(enc_rule);
            self.ignore_grammar_rule(&rule, cx);
            return;
        }
        if let Some(turn_id) = url.strip_prefix("jinrai://pull-card/") {
            let card_opt = self
                .turns
                .iter()
                .find(|t| t.id == turn_id)
                .and_then(|t| extract_prompt_cards(&t.content).into_iter().last());
            if let Some(card) = card_opt {
                self.pull_text_into_prompt(card, "Yanked prompt card into Prompt", window, cx);
            }
            return;
        }
        if let Some(turn_id) = url.strip_prefix("jinrai://set-active-prompt/") {
            let prompt_opt = self
                .turns
                .iter()
                .find(|t| t.id == turn_id)
                .and_then(|t| {
                    if t.role == "user" {
                        if let Some((spec, arg)) = parse_slash_command(t.content.trim())
                            && spec.cmd == "/create-image"
                            && !arg.trim().is_empty()
                        {
                            return Some(arg.trim().to_string());
                        }
                    }
                    extract_prompt_cards(&t.content)
                        .into_iter()
                        .last()
                        .or_else(|| {
                            split_rendered_image_prompt(&t.model, &t.content)
                                .map(|(_, p)| p.trim().to_string())
                                .filter(|p| !p.is_empty())
                        })
                });
            if let Some(prompt_text) = prompt_opt {
                self.set_active_comfy_prompt(Some(prompt_text), ActivePromptSource::User, cx);
                self.status_text =
                    SharedString::from("Set as Active Directive — added to Chat context");
                cx.notify();
            }
            return;
        }
        if let Some(turn_id) = url.strip_prefix("jinrai://copy-card/") {
            let card_opt = self
                .turns
                .iter()
                .find(|t| t.id == turn_id)
                .and_then(|t| extract_prompt_cards(&t.content).into_iter().last());
            if let Some(card) = card_opt {
                cx.write_to_clipboard(ClipboardItem::new_string(card));
                self.status_text = SharedString::from("Copied prompt card to clipboard");
                cx.notify();
            }
            return;
        }
        if let Some(turn_id) = url.strip_prefix("jinrai://retry-repair/") {
            if self.llm.busy {
                self.status_text = SharedString::from("Busy — wait or press Esc before retrying repair");
                cx.notify();
                return;
            }
            if let Some(repair) = self.results.pending_validator_repairs.get(turn_id).cloned() {
                self.run_validator_repair_once(repair, false, cx);
            } else {
                self.status_text = SharedString::from("No pending validation error for that turn");
                cx.notify();
            }
            return;
        }
        if let Some(turn_id) = url.strip_prefix("jinrai://copy-csv/") {
            if let Some(turn) = self.turns.iter().find(|t| t.id == turn_id) {
                let csvs = extract_markdown_tables_as_csv(&turn.content);
                if !csvs.is_empty() {
                    let joined = csvs.join("\n\n");
                    cx.write_to_clipboard(ClipboardItem::new_string(joined));
                    self.status_text = SharedString::from(if csvs.len() == 1 {
                        "Copied Results table as CSV".to_string()
                    } else {
                        format!("Copied {} Results tables as CSV", csvs.len())
                    });
                    cx.notify();
                }
            }
            return;
        }
        if let Some(turn_id) = url.strip_prefix("jinrai://save-csv/") {
            let Some(root) = self.workspace.dir.clone() else {
                self.status_text =
                    SharedString::from("Attach a Workspace folder (Alt+W) first to save CSV");
                cx.notify();
                return;
            };
            let csv_opt = self
                .turns
                .iter()
                .find(|t| t.id == turn_id)
                .and_then(|t| extract_markdown_tables_as_csv(&t.content).into_iter().next());
            if let Some(csv_body) = csv_opt {
                let ts = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let fname = format!("table-{ts}.csv");
                match write_workspace_file(&root, &fname, &csv_body, true) {
                    Ok((norm_rel, _)) => {
                        self.refresh_workspace_files();
                        self.open_workspace_doc(&norm_rel, Some(window), cx);
                        self.status_text =
                            SharedString::from(format!("Saved Results table → {norm_rel}"));
                    }
                    Err(err) => {
                        self.status_text =
                            SharedString::from(format!("Save CSV failed: {err}"));
                    }
                }
                cx.notify();
            }
            return;
        }
        if let Some(img_path) = Self::is_local_image_url(url) {
            if is_right_click {
                let pos = click_pos.unwrap_or_else(|| point(px(240.), px(240.)));
                self.open_image_context_menu(img_path, pos, false, window, cx);
            } else if click_count >= 2 {
                self.overlays.last_image_click = None;
                self.open_image_lightbox(img_path, window, cx);
            } else {
                // Single left-click is intentionally a silent no-op so it never conflicts with
                // double-click; we only record the click coordinates to pair with click 2.
                self.overlays.last_image_click = Some((
                    img_path,
                    std::time::Instant::now(),
                    click_pos.unwrap_or_else(|| point(px(0.), px(0.))),
                ));
            }
            return;
        }
        if is_right_click {
            return;
        }
        if url.starts_with("file://")
            || url.starts_with("http://")
            || url.starts_with("https://")
        {
            open_external_target(url);
            self.status_text = SharedString::from(format!("Opened {url}"));
            cx.notify();
        }
    }

    pub(crate) fn handle_markdown_link_click(
        &mut self,
        url: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.handle_markdown_link_click_with_event(url, 1, false, None, window, cx);
    }

    pub(crate) fn is_local_image_url(url: &str) -> Option<PathBuf> {
        let rest = url.strip_prefix("file://")?;
        let decoded = decode_guide_uri_component(rest);
        let path = PathBuf::from(&decoded);
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase())?;
        if matches!(
            ext.as_str(),
            "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "avif"
        ) {
            Some(path)
        } else {
            None
        }
    }

    /// Capture-phase helper for `TextView` wrappers: GPUI's selectable `TextView` selects text on
    /// click 2 before `on_link_click` can fire, so intercepting click 2 immediately after a click 1
    /// on a local image opens the lightbox cleanly without selecting underlying text.
    pub(crate) fn maybe_open_lightbox_from_recent_image_click(
        &mut self,
        ev: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if ev.button != MouseButton::Left {
            return false;
        }
        if ev.click_count <= 1 {
            self.overlays.last_image_click = None;
            return false;
        }
        let Some((path, when, prev_pos)) = self.overlays.last_image_click.clone() else {
            return false;
        };
        let dx: f32 = (ev.position.x - prev_pos.x).into();
        let dy: f32 = (ev.position.y - prev_pos.y).into();
        let close_enough = (dx * dx + dy * dy).sqrt() <= 32.0;
        if when.elapsed() <= std::time::Duration::from_millis(650) && close_enough {
            self.overlays.last_image_click = None;
            self.open_image_lightbox(path, window, cx);
            return true;
        }
        self.overlays.last_image_click = None;
        false
    }

    /// Opens the lightweight Preview Lightbox overlay (`Esc` or backdrop click closes cleanly).
    /// Full editing tools live in persistent first-class Kōbō Mode (`open_kobo_studio` / `toggle_kobo_mode`).
    pub(crate) fn open_image_lightbox(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !path.is_file() {
            self.status_text = SharedString::from(format!("Image not found: {}", path.display()));
            cx.notify();
            return;
        }
        let filename = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("image")
            .to_string();
        let natural_size = jinrai_core::thumbs::read_image_dimensions(&path);
        let has_alpha = self.image_has_alpha_cached(&path);
        self.overlays.active_picker = None;
        self.overlays.image_context_menu = None;
        self.results.turn_actions_popover = None;
        self.deck.matrix_menu_open = false;
        self.overlays.image_lightbox = Some(ImageLightboxState {
            path,
            filename,
            natural_size,
            zoom: 1.0,
            pan: (0.0, 0.0),
            fullscreen: false,
            drag: None,
            stage_bounds: Rc::new(Cell::new(Bounds::default())),
            has_alpha,
            checkerboard_override: None,
        });
        if self.deck.items.is_empty() {
            self.refresh_deck_items_async(cx);
        }
        self.root_focus_handle.focus(window, cx);
        cx.notify();
    }

    pub(crate) fn lightbox_gallery_position(&self) -> Option<(usize, usize)> {
        let cur_path = self.overlays.image_lightbox.as_ref().map(|lb| &lb.path)?;
        let items: Vec<&DeckItem> = self.deck.items.iter().filter(|it| !it.in_trash).collect();
        if items.is_empty() {
            return None;
        }
        let idx = items.iter().position(|it| &it.path == cur_path)?;
        Some((idx + 1, items.len()))
    }

    pub(crate) fn toggle_lightbox_fullscreen(&mut self, cx: &mut Context<Self>) {
        if let Some(lb) = self.overlays.image_lightbox.as_mut() {
            lb.fullscreen = !lb.fullscreen;
            lb.drag = None;
            cx.notify();
        }
    }

    /// Resolves a `DeckItem` (with live PNG ComfyUI metadata, favorite state, and trash state)
    /// for any local image path — whether it already lives in `self.deck.items` or was clicked
    /// directly inside Results before Deck was ever opened.
    pub(crate) fn resolve_deck_item_for_path(&mut self, path: &std::path::Path) -> DeckItem {
        if let Some(idx) = self.deck.items.iter().position(|it| it.path == path) {
            if !self.deck.items[idx].meta_loaded {
                let parsed = extract_png_comfy_meta(path);
                let item = &mut self.deck.items[idx];
                self.deck
                    .meta_cache
                    .insert((item.path.clone(), item.mtime_secs, item.size_bytes), parsed.clone());
                item.meta = parsed;
                item.meta_loaded = true;
            }
            return self.deck.items[idx].clone();
        }
        let filename = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("image.png")
            .to_string();
        let meta_fs = std::fs::metadata(path).ok();
        let size_bytes = meta_fs.as_ref().map(|m| m.len()).unwrap_or(0);
        let mtime_secs = meta_fs
            .as_ref()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let out_root = PathBuf::from(expand_tilde_path(&self.config.comfyui.output_dir));
        let rel_key = path
            .strip_prefix(&out_root)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| filename.clone());
        let in_trash = path
            .components()
            .any(|c| c.as_os_str() == std::ffi::OsStr::new(DECK_TRASH_DIR_NAME));
        let key = (path.to_path_buf(), mtime_secs, size_bytes);
        let parsed = if let Some(cached) = self.deck.meta_cache.get(&key) {
            cached.clone()
        } else {
            let m = extract_png_comfy_meta(path);
            self.deck.meta_cache.insert(key, m.clone());
            m
        };
        let starred = self.deck.stars.contains(&rel_key);
        DeckItem {
            path: path.to_path_buf(),
            thumb_path: None,
            rel_key,
            filename,
            session_folder: String::new(),
            mtime_secs,
            size_bytes,
            starred,
            in_trash,
            meta_loaded: true,
            meta: parsed,
        }
    }

    pub(crate) fn open_image_context_menu(
        &mut self,
        path: PathBuf,
        position: Point<Pixels>,
        from_inspect: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !path.is_file() {
            return;
        }
        let item = self.resolve_deck_item_for_path(&path);
        self.overlays.active_picker = None;
        self.results.turn_actions_popover = None;
        self.overlays.word_web_context_menu = None;
        self.overlays.spark_context_menu = None;
        self.overlays.timeline_context_menu = None;
        self.overlays.kobo_milestone_context_menu = None;
        self.deck.matrix_menu_open = false;
        self.overlays.image_context_menu = Some(ImageContextMenuState {
            path,
            position,
            item,
            from_inspect,
        });
        self.root_focus_handle.focus(window, cx);
        cx.notify();
    }

    pub(crate) fn close_image_context_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlays.image_context_menu.take().is_some() {
            if self.overlays.image_lightbox.is_some() {
                self.root_focus_handle.focus(window, cx);
            } else {
                self.focus_after_overlay(window, cx);
            }
            cx.notify();
        }
    }

    pub(crate) fn open_word_web_context_menu(
        &mut self,
        word: String,
        is_seed: bool,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.overlays.active_picker = None;
        self.overlays.image_context_menu = None;
        self.overlays.spark_context_menu = None;
        self.overlays.timeline_context_menu = None;
        self.overlays.kobo_milestone_context_menu = None;
        self.overlays.word_web_context_menu = Some(WordWebContextMenuState {
            word,
            is_seed,
            position,
        });
        self.root_focus_handle.focus(window, cx);
        cx.notify();
    }

    pub(crate) fn close_word_web_context_menu(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlays.word_web_context_menu.take().is_some() {
            self.focus_after_overlay(window, cx);
            cx.notify();
        }
    }

    pub(crate) fn open_spark_context_menu(
        &mut self,
        card_idx: usize,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.overlays.active_picker = None;
        self.overlays.image_context_menu = None;
        self.overlays.word_web_context_menu = None;
        self.overlays.timeline_context_menu = None;
        self.overlays.kobo_milestone_context_menu = None;
        self.overlays.spark_context_menu = Some(SparkContextMenuState { card_idx, position });
        self.root_focus_handle.focus(window, cx);
        cx.notify();
    }

    pub(crate) fn close_spark_context_menu(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlays.spark_context_menu.take().is_some() {
            self.focus_after_overlay(window, cx);
            cx.notify();
        }
    }

    pub(crate) fn open_moodboard_doc(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.workspace.dir.clone() else {
            self.status_text = SharedString::from("Attach a Workspace folder first to open Moodboard");
            cx.notify();
            return;
        };
        if !root.join(MOODBOARD_FILENAME).is_file() {
            self.status_text = SharedString::from("No moodboard.md yet — use 'Send to Moodboard' on any render first");
            cx.notify();
            return;
        }
        self.layout.doc_col_open = true;
        if self.layout.maximized_pane == Some(MaximizedPane::Deck) {
            self.layout.maximized_pane = None;
        }
        self.open_workspace_doc(MOODBOARD_FILENAME, Some(window), cx);
    }

    pub(crate) fn step_lightbox_image(&mut self, delta: isize, cx: &mut Context<Self>) -> bool {
        let Some(cur_path) = self.overlays.image_lightbox.as_ref().map(|lb| lb.path.clone()) else {
            return false;
        };
        if self.deck.items.is_empty() {
            return false;
        }
        let len = self.deck.items.len() as isize;
        let cur_idx = self
            .deck
            .items
            .iter()
            .position(|it| it.path == cur_path)
            .map(|i| i as isize)
            .unwrap_or(0);
        let next_idx = ((cur_idx + delta) % len + len) as usize % self.deck.items.len();
        let next = self.deck.items[next_idx].clone();
        self.deck.selected_idx = Some(next_idx);
        let natural_size = if next.meta.width > 0 && next.meta.height > 0 {
            Some((next.meta.width, next.meta.height))
        } else {
            jinrai_core::thumbs::read_image_dimensions(&next.path)
        };
        let has_alpha = self.image_has_alpha_cached(&next.path);
        if let Some(lb) = self.overlays.image_lightbox.as_mut() {
            lb.path = next.path;
            lb.filename = next.filename;
            lb.natural_size = natural_size;
            lb.has_alpha = has_alpha;
            lb.checkerboard_override = None;
            lb.zoom = 1.0;
            lb.pan = (0.0, 0.0);
            lb.drag = None;
        }
        cx.notify();
        true
    }

    pub(crate) fn handle_lightbox_keydown(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let ks = &ev.keystroke;
        let Some(lb_path) = self
            .overlays
            .image_lightbox
            .as_ref()
            .map(|lb| lb.path.clone())
        else {
            return false;
        };
        if !ks.modifiers.control && !ks.modifiers.alt && !ks.modifiers.platform && ks.key == "k" {
            self.open_kobo_studio(lb_path, KoboTool::Mask, None, None, None, window, cx);
            return true;
        }
        let matches = |id: &str| {
            crate::keybindings::keystroke_matches_action(id, ks, &self.config.keybindings)
        };
        if matches("deck_prev") {
            return self.step_lightbox_image(-1, cx);
        }
        if matches("deck_next") {
            return self.step_lightbox_image(1, cx);
        }
        if matches("deck_zoom_in") {
            self.lightbox_zoom_at(1.25, None, cx);
            return true;
        }
        if matches("deck_zoom_out") {
            self.lightbox_zoom_at(1.0 / 1.25, None, cx);
            return true;
        }
        if matches("deck_zoom_fit") {
            self.lightbox_reset_fit(cx);
            return true;
        }
        if matches("deck_favorite") {
            let item = self.resolve_deck_item_for_path(&lb_path);
            self.toggle_deck_star_by_key(&item.rel_key, cx);
            return true;
        }
        if matches("deck_copy_image") {
            self.copy_image_file_to_clipboard(&lb_path, cx);
            return true;
        }
        if matches("deck_yank") {
            let item = self.resolve_deck_item_for_path(&lb_path);
            if !item.meta.prompt_text.trim().is_empty() {
                self.close_image_lightbox(window, cx);
                self.pull_deck_item_prompt(&item, window, cx);
            }
            return true;
        }
        if matches("deck_set_active") {
            let item = self.resolve_deck_item_for_path(&lb_path);
            if !item.meta.prompt_text.trim().is_empty() {
                self.set_active_comfy_prompt(
                    Some(item.meta.prompt_text),
                    ActivePromptSource::User,
                    cx,
                );
                self.status_text = SharedString::from("Set render as Active Directive");
                cx.notify();
            }
            return true;
        }
        if matches("deck_inspect") {
            self.inspect_image_in_deck(lb_path, cx);
            return true;
        }
        false
    }

    pub(crate) fn handle_deck_keydown(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let ks = &ev.keystroke;
        // Strict positive allowlist: Deck shortcuts ONLY run when `self.deck.focus_handle`
        // itself has focus—never when Matrix prompt, Word-Web search, or any future child
        // text input inside Deck is focused!
        if !self.deck.focus_handle.is_focused(window) {
            return false;
        }
        if ks.key == "escape" {
            self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
            cx.notify();
            return true;
        }
        let matches = |id: &str| {
            crate::keybindings::keystroke_matches_action(id, ks, &self.config.keybindings)
        };
        match self.deck.view {
            DeckViewMode::Spark => {
                if matches("spark_reroll") {
                    self.roll_lexicon_spark_board(self.lexicon.spark_category, true, cx);
                    true
                } else if matches("spark_pin_1") {
                    self.toggle_lexicon_spark_pin(0, cx);
                    true
                } else if matches("spark_pin_2") {
                    self.toggle_lexicon_spark_pin(1, cx);
                    true
                } else if matches("spark_pin_3") {
                    self.toggle_lexicon_spark_pin(2, cx);
                    true
                } else if matches("spark_pin_4") {
                    self.toggle_lexicon_spark_pin(3, cx);
                    true
                } else if matches("spark_yank") {
                    self.pull_lexicon_spark_selection(window, cx);
                    true
                } else {
                    false
                }
            }
            DeckViewMode::WordWeb => {
                if matches("deck_prev")
                    || (!ks.modifiers.control
                        && !ks.modifiers.alt
                        && !ks.modifiers.platform
                        && matches!(ks.key.as_str(), "up" | "k"))
                {
                    if !self.lexicon.web_nodes.is_empty() {
                        let len = self.lexicon.web_nodes.len();
                        self.lexicon.selected_idx = (self.lexicon.selected_idx + len - 1) % len;
                        cx.notify();
                    }
                    true
                } else if matches("deck_next")
                    || (!ks.modifiers.control
                        && !ks.modifiers.alt
                        && !ks.modifiers.platform
                        && matches!(ks.key.as_str(), "down" | "j"))
                {
                    if !self.lexicon.web_nodes.is_empty() {
                        let len = self.lexicon.web_nodes.len();
                        self.lexicon.selected_idx = (self.lexicon.selected_idx + 1) % len;
                        cx.notify();
                    }
                    true
                } else if matches("deck_lightbox") {
                    if let Some(word) = self
                        .lexicon
                        .web_nodes
                        .get(self.lexicon.selected_idx)
                        .map(|n| n.word.clone())
                    {
                        self.lexicon.replace_span = false;
                        self.apply_lexicon_word(&word, window, cx);
                    }
                    true
                } else {
                    false
                }
            }
            DeckViewMode::Grid | DeckViewMode::Inspect | DeckViewMode::Compare | DeckViewMode::Matrix => {
                if self.deck.view == DeckViewMode::Compare && matches("deck_compare_swap") {
                    std::mem::swap(&mut self.deck.compare_a, &mut self.deck.compare_b);
                    self.status_text = SharedString::from("Swapped Compare A ↔ B");
                    cx.notify();
                    return true;
                }
                let active_idx = self
                    .deck
                    .selected_idx
                    .filter(|&i| i < self.deck.items.len())
                    .or_else(|| (!self.deck.items.is_empty()).then_some(0));
                if matches("deck_prev")
                    || (!ks.modifiers.control
                        && !ks.modifiers.alt
                        && !ks.modifiers.platform
                        && matches!(ks.key.as_str(), "up" | "k"))
                {
                    if let Some(cur) = active_idx {
                        let len = self.deck.items.len();
                        let prev = (cur + len - 1) % len;
                        self.deck.selected_idx = Some(prev);
                        if self.deck.view == DeckViewMode::Inspect {
                            self.select_deck_item_inspect(prev, cx);
                        } else {
                            cx.notify();
                        }
                    }
                    true
                } else if matches("deck_next")
                    || (!ks.modifiers.control
                        && !ks.modifiers.alt
                        && !ks.modifiers.platform
                        && matches!(ks.key.as_str(), "down" | "j"))
                {
                    if let Some(cur) = active_idx {
                        let len = self.deck.items.len();
                        let next = (cur + 1) % len;
                        self.deck.selected_idx = Some(next);
                        if self.deck.view == DeckViewMode::Inspect {
                            self.select_deck_item_inspect(next, cx);
                        } else {
                            cx.notify();
                        }
                    }
                    true
                } else if matches("deck_lightbox") {
                    if let Some(item) = active_idx.and_then(|i| self.deck.items.get(i).cloned()) {
                        self.open_image_lightbox(item.path, window, cx);
                    }
                    true
                } else if matches("deck_inspect") {
                    if self.deck.view == DeckViewMode::Inspect {
                        self.set_deck_view(DeckViewMode::Grid, cx);
                    } else if let Some(idx) = active_idx {
                        self.select_deck_item_inspect(idx, cx);
                    }
                    true
                } else if matches("deck_favorite") {
                    if let Some(item) = active_idx.and_then(|i| self.deck.items.get(i).cloned()) {
                        self.toggle_deck_star_by_key(&item.rel_key, cx);
                    }
                    true
                } else if matches("deck_yank") {
                    if let Some(item) = active_idx.and_then(|i| self.deck.items.get(i).cloned())
                        && !item.meta.prompt_text.trim().is_empty()
                    {
                        self.pull_deck_item_prompt(&item, window, cx);
                    }
                    true
                } else if matches("deck_set_active") {
                    if let Some(item) = active_idx.and_then(|i| self.deck.items.get(i).cloned())
                        && !item.meta.prompt_text.trim().is_empty()
                    {
                        self.set_active_comfy_prompt(
                            Some(item.meta.prompt_text),
                            ActivePromptSource::User,
                            cx,
                        );
                        self.status_text =
                            SharedString::from("Set render as Active Image Prompt");
                        cx.notify();
                    }
                    true
                } else if matches("deck_copy_image") {
                    if let Some(item) = active_idx.and_then(|i| self.deck.items.get(i).cloned()) {
                        self.copy_image_file_to_clipboard(&item.path, cx);
                    }
                    true
                } else if matches("deck_rerender") {
                    if let Some(item) = active_idx.and_then(|i| self.deck.items.get(i).cloned())
                        && !item.in_trash
                    {
                        self.rerender_deck_item(&item, cx);
                    }
                    true
                } else if matches("deck_compare_a") {
                    if let Some(item) = active_idx.and_then(|i| self.deck.items.get(i).cloned()) {
                        self.toggle_deck_compare_slot(false, item.path, false, cx);
                    }
                    true
                } else if matches("deck_compare_b") {
                    if let Some(item) = active_idx.and_then(|i| self.deck.items.get(i).cloned()) {
                        self.toggle_deck_compare_slot(true, item.path, true, cx);
                    }
                    true
                } else if matches("deck_trash")
                    || (!self.config.keybindings.contains_key("deck_trash")
                        && !ks.modifiers.control
                        && !ks.modifiers.alt
                        && !ks.modifiers.platform
                        && ks.key == "backspace")
                {
                    if let Some(item) = active_idx.and_then(|i| self.deck.items.get(i).cloned()) {
                        if item.in_trash {
                            self.restore_deck_item_path(&item.path, cx);
                        } else {
                            self.trash_deck_item_path(&item.path, cx);
                        }
                    }
                    true
                } else if self.deck.view == DeckViewMode::Inspect && matches("deck_zoom_in") {
                    if let Some(item) = active_idx.and_then(|i| self.deck.items.get(i).cloned()) {
                        let nat = (item.meta.width > 0 && item.meta.height > 0)
                            .then_some((item.meta.width, item.meta.height))
                            .or_else(|| jinrai_core::thumbs::read_image_dimensions(&item.path));
                        self.inspect_zoom_at(&item.path, nat, 1.25, None, cx);
                    }
                    true
                } else if self.deck.view == DeckViewMode::Inspect && matches("deck_zoom_out") {
                    if let Some(item) = active_idx.and_then(|i| self.deck.items.get(i).cloned()) {
                        let nat = (item.meta.width > 0 && item.meta.height > 0)
                            .then_some((item.meta.width, item.meta.height))
                            .or_else(|| jinrai_core::thumbs::read_image_dimensions(&item.path));
                        self.inspect_zoom_at(&item.path, nat, 1.0 / 1.25, None, cx);
                    }
                    true
                } else if self.deck.view == DeckViewMode::Inspect && matches("deck_zoom_fit") {
                    self.reset_inspect_zoom(cx);
                    true
                } else {
                    false
                }
            }
        }
    }

    /// Opens the Deck Inspect pane focused directly on `path` (from Results, Gallery, Compare,
    /// or Lightbox context menu) and resets Inspect zoom/pan to Fit.
    pub(crate) fn inspect_image_in_deck(
        &mut self,
        path: PathBuf,
        cx: &mut Context<Self>,
    ) {
        self.overlays.image_context_menu = None;
        self.overlays.image_lightbox = None;
        self.layout.collage_mode = true;
        self.layout.doc_col_open = true;
        let idx = if let Some(existing) = self.deck.items.iter().position(|it| it.path == path) {
            existing
        } else {
            let item = self.resolve_deck_item_for_path(&path);
            self.deck.items.insert(0, item);
            0
        };
        self.select_deck_item_inspect(idx, cx);
    }

    pub(crate) fn reset_inspect_zoom(&mut self, cx: &mut Context<Self>) {
        self.deck.inspect_zoom = 1.0;
        self.deck.inspect_pan = (0.0, 0.0);
        self.deck.inspect_drag = None;
        cx.notify();
    }

    pub(crate) fn sync_inspect_zoom_target(
        &mut self,
        path: &std::path::Path,
        natural_size: Option<(u32, u32)>,
    ) {
        if self.deck.inspect_zoom_path.as_deref() != Some(path) {
            self.deck.inspect_zoom_path = Some(path.to_path_buf());
            self.deck.inspect_zoom = 1.0;
            self.deck.inspect_pan = (0.0, 0.0);
            self.deck.inspect_drag = None;
            self.deck.inspect_natural_size =
                natural_size.or_else(|| jinrai_core::thumbs::read_image_dimensions(path));
        } else if self.deck.inspect_natural_size.is_none() {
            self.deck.inspect_natural_size =
                natural_size.or_else(|| jinrai_core::thumbs::read_image_dimensions(path));
        }
    }

    pub(crate) fn inspect_zoom_at(
        &mut self,
        path: &std::path::Path,
        natural_size: Option<(u32, u32)>,
        factor: f32,
        cursor_pos: Option<Point<Pixels>>,
        cx: &mut Context<Self>,
    ) {
        self.sync_inspect_zoom_target(path, natural_size);
        let old_zoom = self.deck.inspect_zoom;
        let new_zoom = (old_zoom * factor).clamp(1.0, 8.0);
        if (new_zoom - old_zoom).abs() < 0.0005 {
            return;
        }
        let bounds = self.deck.inspect_stage_bounds.get();
        let sw: f32 = bounds.size.width.into();
        let sh: f32 = bounds.size.height.into();
        let stage = (
            if sw > 20.0 { sw } else { 420.0 },
            if sh > 20.0 { sh } else { 320.0 },
        );
        let fit = Self::lightbox_fit_size(stage.0, stage.1, self.deck.inspect_natural_size);
        let ratio = new_zoom / old_zoom;
        let new_pan = if new_zoom <= 1.001 {
            (0.0, 0.0)
        } else if let Some(pos) = cursor_pos
            && sw > 20.0
            && sh > 20.0
        {
            let ox: f32 = bounds.origin.x.into();
            let oy: f32 = bounds.origin.y.into();
            let px_c: f32 = pos.x.into();
            let py_c: f32 = pos.y.into();
            let rel_x = px_c - (ox + stage.0 * 0.5);
            let rel_y = py_c - (oy + stage.1 * 0.5);
            let next_x = rel_x - (rel_x - self.deck.inspect_pan.0) * ratio;
            let next_y = rel_y - (rel_y - self.deck.inspect_pan.1) * ratio;
            Self::lightbox_clamp_pan((next_x, next_y), fit, stage, new_zoom)
        } else {
            Self::lightbox_clamp_pan(
                (self.deck.inspect_pan.0 * ratio, self.deck.inspect_pan.1 * ratio),
                fit,
                stage,
                new_zoom,
            )
        };
        self.deck.inspect_zoom = if new_zoom <= 1.001 { 1.0 } else { new_zoom };
        self.deck.inspect_pan = new_pan;
        cx.notify();
    }

    pub(crate) fn inspect_start_drag(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        if self.deck.inspect_zoom > 1.001 {
            self.deck.inspect_drag = Some((pos, self.deck.inspect_pan.0, self.deck.inspect_pan.1));
            cx.notify();
        }
    }

    pub(crate) fn inspect_drag_move(&mut self, ev: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some((start_pos, start_x, start_y)) = self.deck.inspect_drag else {
            return;
        };
        let dx: f32 = (ev.position.x - start_pos.x).into();
        let dy: f32 = (ev.position.y - start_pos.y).into();
        let bounds = self.deck.inspect_stage_bounds.get();
        let sw: f32 = bounds.size.width.into();
        let sh: f32 = bounds.size.height.into();
        let stage = (
            if sw > 20.0 { sw } else { 420.0 },
            if sh > 20.0 { sh } else { 320.0 },
        );
        let fit = Self::lightbox_fit_size(stage.0, stage.1, self.deck.inspect_natural_size);
        self.deck.inspect_pan =
            Self::lightbox_clamp_pan((start_x + dx, start_y + dy), fit, stage, self.deck.inspect_zoom);
        cx.notify();
    }

    pub(crate) fn inspect_end_drag(&mut self, cx: &mut Context<Self>) {
        if self.deck.inspect_drag.take().is_some() {
            cx.notify();
        }
    }

    pub(crate) fn close_image_lightbox(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlays.image_lightbox.take().is_some() {
            self.focus_after_overlay(window, cx);
            cx.notify();
        }
    }

    pub(crate) fn lightbox_fit_size(
        stage_w: f32,
        stage_h: f32,
        natural_size: Option<(u32, u32)>,
    ) -> (f32, f32) {
        let pad_w = (stage_w - 24.0).max(120.0);
        let pad_h = (stage_h - 24.0).max(120.0);
        if let Some((nw, nh)) = natural_size
            && nw > 0
            && nh > 0
        {
            let aspect = nw as f32 / nh as f32;
            let stage_aspect = pad_w / pad_h;
            if aspect >= stage_aspect {
                (pad_w, (pad_w / aspect).max(1.0))
            } else {
                ((pad_h * aspect).max(1.0), pad_h)
            }
        } else {
            (pad_w, pad_h)
        }
    }

    pub(crate) fn lightbox_clamp_pan(
        pan: (f32, f32),
        fit: (f32, f32),
        stage: (f32, f32),
        zoom: f32,
    ) -> (f32, f32) {
        if zoom <= 1.001 {
            return (0.0, 0.0);
        }
        let img_w = fit.0 * zoom;
        let img_h = fit.1 * zoom;
        let max_x = ((img_w - stage.0) * 0.5).max(0.0);
        let max_y = ((img_h - stage.1) * 0.5).max(0.0);
        (pan.0.clamp(-max_x, max_x), pan.1.clamp(-max_y, max_y))
    }

    pub(crate) fn lightbox_zoom_at(
        &mut self,
        factor: f32,
        cursor_pos: Option<Point<Pixels>>,
        cx: &mut Context<Self>,
    ) {
        let Some(lb) = self.overlays.image_lightbox.as_mut() else {
            return;
        };
        let old_zoom = lb.zoom;
        let new_zoom = (old_zoom * factor).clamp(1.0, 8.0);
        if (new_zoom - old_zoom).abs() < 0.0005 {
            return;
        }
        let bounds = lb.stage_bounds.get();
        let sw: f32 = bounds.size.width.into();
        let sh: f32 = bounds.size.height.into();
        let stage = (
            if sw > 20.0 { sw } else { 960.0 },
            if sh > 20.0 { sh } else { 640.0 },
        );
        let fit = Self::lightbox_fit_size(stage.0, stage.1, lb.natural_size);
        let ratio = new_zoom / old_zoom;
        let new_pan = if new_zoom <= 1.001 {
            (0.0, 0.0)
        } else if let Some(pos) = cursor_pos
            && sw > 20.0
            && sh > 20.0
        {
            let ox: f32 = bounds.origin.x.into();
            let oy: f32 = bounds.origin.y.into();
            let px_c: f32 = pos.x.into();
            let py_c: f32 = pos.y.into();
            let rel_x = px_c - (ox + stage.0 * 0.5);
            let rel_y = py_c - (oy + stage.1 * 0.5);
            let next_x = rel_x - (rel_x - lb.pan.0) * ratio;
            let next_y = rel_y - (rel_y - lb.pan.1) * ratio;
            Self::lightbox_clamp_pan((next_x, next_y), fit, stage, new_zoom)
        } else {
            Self::lightbox_clamp_pan((lb.pan.0 * ratio, lb.pan.1 * ratio), fit, stage, new_zoom)
        };
        lb.zoom = if new_zoom <= 1.001 { 1.0 } else { new_zoom };
        lb.pan = new_pan;
        cx.notify();
    }

    pub(crate) fn lightbox_toggle_double_click_zoom(
        &mut self,
        cursor_pos: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Some(cur_zoom) = self.overlays.image_lightbox.as_ref().map(|lb| lb.zoom) else {
            return;
        };
        if cur_zoom > 1.05 {
            self.lightbox_reset_fit(cx);
        } else {
            self.lightbox_zoom_at(2.5 / cur_zoom.max(0.1), Some(cursor_pos), cx);
        }
    }

    pub(crate) fn lightbox_reset_fit(&mut self, cx: &mut Context<Self>) {
        if let Some(lb) = self.overlays.image_lightbox.as_mut() {
            lb.zoom = 1.0;
            lb.pan = (0.0, 0.0);
            lb.drag = None;
            cx.notify();
        }
    }

    pub(crate) fn lightbox_start_drag(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(lb) = self.overlays.image_lightbox.as_mut()
            && lb.zoom > 1.001
        {
            lb.drag = Some((pos, lb.pan.0, lb.pan.1));
            cx.notify();
        }
    }

    pub(crate) fn lightbox_drag_move(&mut self, ev: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(lb) = self.overlays.image_lightbox.as_mut() else {
            return;
        };
        let Some((start_pos, start_x, start_y)) = lb.drag else {
            return;
        };
        let dx: f32 = (ev.position.x - start_pos.x).into();
        let dy: f32 = (ev.position.y - start_pos.y).into();
        let bounds = lb.stage_bounds.get();
        let sw: f32 = bounds.size.width.into();
        let sh: f32 = bounds.size.height.into();
        let stage = (
            if sw > 20.0 { sw } else { 960.0 },
            if sh > 20.0 { sh } else { 640.0 },
        );
        let fit = Self::lightbox_fit_size(stage.0, stage.1, lb.natural_size);
        lb.pan = Self::lightbox_clamp_pan((start_x + dx, start_y + dy), fit, stage, lb.zoom);
        cx.notify();
    }

    pub(crate) fn lightbox_end_drag(&mut self, cx: &mut Context<Self>) {
        if let Some(lb) = self.overlays.image_lightbox.as_mut()
            && lb.drag.take().is_some()
        {
            cx.notify();
        }
    }


    pub(crate) fn toggle_markdown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.results.markdown_formatted = !self.results.markdown_formatted;
        self.ensure_active_results_view_synced(Some(window), cx);
        if !self.results.markdown_formatted && self.doc.raw_dirty {
            let doc_raw = self.active_doc_raw_text();
            self.doc.raw_state.update(cx, |st, cx| {
                st.set_value(doc_raw, window, cx);
            });
            self.doc.raw_dirty = false;
        }
        self.persist_config();
        self.status_text = SharedString::from(if self.results.markdown_formatted {
            "Rich view ON"
        } else {
            "Rich view OFF (raw text)"
        });
        cx.notify();
    }


    pub(crate) fn toggle_brief(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.results.markdown_formatted {
            self.status_text = SharedString::from("Enable Rich view (Ctrl+Shift+R) to toggle Brief");
            cx.notify();
            return;
        }
        self.results.brief_mode = !self.results.brief_mode;
        self.results.thinking_overrides.clear();
        self.persist_config();
        self.sync_results_views(Some(window), cx);
        self.status_text = SharedString::from(if self.results.brief_mode {
            "Brief ON (thinking collapsed)"
        } else {
            "Brief OFF"
        });
        cx.notify();
    }


    pub(crate) fn toggle_images(&mut self, cx: &mut Context<Self>) {
        if !self.results.markdown_formatted {
            self.status_text = SharedString::from("Enable Rich view (Ctrl+Shift+R) to toggle Images");
            cx.notify();
            return;
        }
        self.results.images_enabled = !self.results.images_enabled;
        self.ensure_active_results_view_synced(None, cx);
        if self.results.images_enabled {
            let md_snapshot = self.results.cached_transcript_raw.clone();
            self.prewarm_session_thumbnails(&md_snapshot, cx);
        }
        self.persist_session_toggles();
        self.persist_config();
        self.status_text = SharedString::from(if self.results.images_enabled {
            "Inline images ON — saved"
        } else {
            "Inline images OFF (links only) — saved"
        });
        cx.notify();
    }


    pub(crate) fn toggle_thinking(&mut self, cx: &mut Context<Self>) {
        if !self.active_provider_capabilities().supports_thinking {
            self.llm.thinking_enabled = false;
            self.status_text = SharedString::from(format!(
                "{} does not support thinking traces",
                if self.llm.selected_model.trim().is_empty() {
                    "Selected model"
                } else {
                    self.llm.selected_model.as_str()
                }
            ));
            cx.notify();
            return;
        }
        self.llm.session_thinking_pref = !self.llm.session_thinking_pref;
        self.llm.thinking_enabled = self.llm.session_thinking_pref;
        self.persist_session_toggles();
        self.status_text = SharedString::from(if self.llm.thinking_enabled {
            "Thinking ON — saved"
        } else {
            "Thinking OFF — saved"
        });
        cx.notify();
    }


    pub(crate) fn toggle_diffusion(&mut self, cx: &mut Context<Self>) {
        self.comfy.diffusion_enabled = !self.comfy.diffusion_enabled;
        self.persist_session_toggles();
        if self.comfy.diffusion_enabled {
            if self.layout.model_bar_mode == ModelBarMode::Llm
                && self.prompt.vision_images.is_empty()
                && self.comfy.editing_source_image.is_none()
                && self.comfy.posing_source_images.is_empty()
            {
                self.set_config_bar_mode(ModelBarMode::Comfy, None, cx);
            }
        } else {
            self.layout.pre_staged_bar_mode = None;
            if self.layout.model_bar_mode.is_comfy() {
                self.set_config_bar_mode(ModelBarMode::Llm, None, cx);
            }
        }
        self.refresh_predictive_sources();
        self.on_prompt_changed(cx);
        self.status_text = SharedString::from(if self.comfy.diffusion_enabled {
            "Diffusion (LAN ComfyUI) ON — saved"
        } else {
            "Diffusion OFF — saved"
        });
        cx.notify();
    }


    pub(crate) fn toggle_online(&mut self, cx: &mut Context<Self>) {
        self.llm.online_enabled = !self.llm.online_enabled;
        self.persist_session_toggles();
        self.status_text = SharedString::from(if self.llm.online_enabled {
            "Search ON — /search-web & /search-picture enabled for this session (independent of Global Online)"
        } else {
            "Search OFF — web & photo search disabled for this session"
        });
        cx.notify();
    }


    pub(crate) fn toggle_doc_column(&mut self, cx: &mut Context<Self>) {
        if self.layout.zen_mode {
            self.layout.zen_mode = false;
        }
        self.layout.doc_col_open = !self.layout.doc_col_open;
        if !self.layout.doc_col_open
            && self.layout.maximized_pane == Some(MaximizedPane::Document)
        {
            self.layout.maximized_pane = None;
        }
        self.persist_session_layout();
        self.status_text = SharedString::from(match (self.layout.doc_col_open, self.layout.collage_mode) {
            (true, true) => "Document opened (2×2 Collage with Deck)",
            (true, false) => "Document opened",
            (false, true) => "Document hidden (Full-height Deck)",
            (false, false) => "Document hidden",
        });
        self.refresh_predictive_sources();
        self.on_prompt_changed(cx);
        cx.notify();
    }


    pub(crate) fn set_collage_mode(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.layout.collage_mode = enabled;
        self.layout.maximized_pane = None;
        let _ = self
            .store
            .update_session_collage_mode(&self.active_session_id, enabled);
        if let Some(s) = self
            .sessions
            .iter_mut()
            .find(|s| s.id == self.active_session_id)
        {
            s.collage_mode = enabled;
        }
        if enabled {
            self.refresh_deck_items_async(cx);
            self.deck.selects_dirty = true;
            self.status_text = SharedString::from(if self.layout.doc_col_open {
                "Deck opened (2×2 Collage with Document)"
            } else {
                "Deck opened (Full-height)"
            });
        } else {
            self.status_text = SharedString::from(if self.layout.doc_col_open {
                "Deck hidden (Full-height Document)"
            } else {
                "Deck hidden"
            });
        }
        self.refresh_predictive_sources();
        self.on_prompt_changed(cx);
        cx.notify();
    }


    pub(crate) fn toggle_collage_layout(&mut self, cx: &mut Context<Self>) {
        if self.layout.zen_mode {
            self.layout.zen_mode = false;
        }
        let next = !self.layout.collage_mode;
        self.set_collage_mode(next, cx);
    }


    pub(crate) fn open_find_bar(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        self.results.find_bar_open = !self.results.find_bar_open;
        if self.results.find_bar_open {
            self.recompute_find_matches(cx);
            if let Some(w) = window {
                self.results.find_input.update(cx, |inp, cx| inp.focus(w, cx));
            }
        } else {
            if let Some(w) = window {
                self.focus_after_overlay(w, cx);
            }
            cx.notify();
        }
    }


    pub(crate) fn recompute_find_matches(&mut self, cx: &mut Context<Self>) {
        let q = self.results.find_input.read(cx).value().to_string();
        match count_matches(
            &self.results.cached_transcript_raw,
            &q,
            self.results.find_regex,
            self.results.find_case,
        ) {
            Ok(n) => {
                self.results.find_match_count = n;
                self.results.find_error = None;
            }
            Err(err) => {
                self.results.find_match_count = 0;
                self.results.find_error = Some(SharedString::from(err));
            }
        }
        cx.notify();
    }

    // ─── Unified Searchable Picker Engine (Session, Model, WorkspaceDoc, ComfyUI) ───


    pub(crate) fn global_search_total_len(&self) -> usize {
        self.results.global_search_ws_hits.len()
            + self.results.global_search_ws_semantic_hits.len()
            + self.results.global_search_hits.len()
            + self.results.global_search_guide_hits.len()
    }

    pub(crate) fn open_global_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.results.global_search_open = !self.results.global_search_open;
        if self.results.global_search_open {
            self.results.find_bar_open = false;
            self.overlays.active_picker = None;
            self.prompt.history_popup_open = false;
            self.prompt.predictive_popup_open = false;
            self.prompt.slash_matches.clear();
            self.results.global_search_selected_idx = 0;
            self.results.global_search_scroll.scroll_to_item(0);
            self.results.global_search_input
                .update(cx, |inp, cx| inp.focus(window, cx));
            if self.workspace.dir.is_some() {
                self.trigger_workspace_index_sync(cx);
            }
            self.recompute_global_search(cx);
        } else {
            self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
            cx.notify();
        }
    }


    pub(crate) fn set_global_search_scope(
        &mut self,
        scope: GlobalSearchScope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.results.global_search_scope = scope;
        self.recompute_global_search(cx);
        self.results
            .global_search_input
            .update(cx, |inp, cx| inp.focus(window, cx));
    }

    pub(crate) fn cycle_global_search_scope(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let next = if forward {
            self.results.global_search_scope.next()
        } else {
            self.results.global_search_scope.prev()
        };
        self.set_global_search_scope(next, window, cx);
    }

    pub(crate) fn recompute_global_search(&mut self, cx: &mut Context<Self>) {
        let raw_q = self.results.global_search_input.read(cx).value().trim().to_string();
        let active_scope = self.results.global_search_scope;
        if raw_q.is_empty() && active_scope != GlobalSearchScope::Guides {
            self.results.global_search_hits.clear();
            self.results.global_search_ws_hits.clear();
            self.results.global_search_ws_semantic_hits.clear();
            self.results.global_search_guide_hits.clear();
            self.results.global_search_scope_counts = [0; 4];
            self.semantic.ws_query_busy = false;
            self.semantic.ws_query_error = None;
            self.results.global_search_selected_idx = 0;
            self.results.global_search_scroll.scroll_to_item(0);
            cx.notify();
            return;
        }

        // Inline power-user prefixes (`ws:`, `concept:`, `meaning:`, `chat:`, `meta:`, `guide:`, `help:`)
        // take precedence over the active scope tab; otherwise the active Scope Filter Tab controls display.
        let low = raw_q.to_ascii_lowercase();
        let (prefix_scope, explicit_guide, q) = if let Some(rest) = low.strip_prefix("ws:") {
            let offset = raw_q.len() - rest.len();
            (Some(GlobalSearchScope::Workspace), false, raw_q[offset..].trim().to_string())
        } else if let Some(rest) = low.strip_prefix("concept:") {
            let offset = raw_q.len() - rest.len();
            (Some(GlobalSearchScope::Workspace), false, raw_q[offset..].trim().to_string())
        } else if let Some(rest) = low.strip_prefix("meaning:") {
            let offset = raw_q.len() - rest.len();
            (Some(GlobalSearchScope::Workspace), false, raw_q[offset..].trim().to_string())
        } else if let Some(rest) = low.strip_prefix("chat:") {
            let offset = raw_q.len() - rest.len();
            (Some(GlobalSearchScope::Sessions), false, raw_q[offset..].trim().to_string())
        } else if let Some(rest) = low.strip_prefix("meta:") {
            let offset = raw_q.len() - rest.len();
            (Some(GlobalSearchScope::Meta), false, raw_q[offset..].trim().to_string())
        } else if let Some(rest) = low.strip_prefix("guide:") {
            let offset = raw_q.len() - rest.len();
            (Some(GlobalSearchScope::Guides), true, raw_q[offset..].trim().to_string())
        } else if let Some(rest) = low.strip_prefix("help:") {
            let offset = raw_q.len() - rest.len();
            (Some(GlobalSearchScope::Guides), true, raw_q[offset..].trim().to_string())
        } else {
            (None, active_scope == GlobalSearchScope::Guides, raw_q)
        };

        let eff_scope = prefix_scope.unwrap_or(active_scope);
        let want_ws = matches!(eff_scope, GlobalSearchScope::All | GlobalSearchScope::Workspace);
        let want_chat = matches!(eff_scope, GlobalSearchScope::All | GlobalSearchScope::Sessions);
        let want_meta = matches!(eff_scope, GlobalSearchScope::All | GlobalSearchScope::Meta);
        let want_guide = matches!(
            eff_scope,
            GlobalSearchScope::All | GlobalSearchScope::Guides | GlobalSearchScope::Meta
        );

        if q.is_empty() && !explicit_guide {
            self.results.global_search_hits.clear();
            self.results.global_search_ws_hits.clear();
            self.results.global_search_ws_semantic_hits.clear();
            self.results.global_search_guide_hits.clear();
            self.results.global_search_scope_counts = [0; 4];
            self.results.global_search_selected_idx = 0;
            self.results.global_search_scroll.scroll_to_item(0);
            cx.notify();
            return;
        }

        let ws_limit = if eff_scope == GlobalSearchScope::Workspace { 40 } else { 15 };
        let chat_limit = if eff_scope == GlobalSearchScope::Sessions { 40 } else { 25 };
        let meta_limit = if eff_scope == GlobalSearchScope::Meta { 20 } else { 5 };
        let guide_limit = if eff_scope == GlobalSearchScope::Guides {
            24
        } else if eff_scope == GlobalSearchScope::Meta {
            12
        } else {
            4
        };

        let newest_first = self.results.global_search_sort_newest;
        let ql = q.to_lowercase();

        // Compute all 4 scopes (lightweight <1ms SQLite FTS5) so live scope tab counts stay accurate!
        let mut all_ws_hits = if !q.is_empty() && let Some(root) = self.workspace.dir.as_deref() {
            self.store
                .search_workspace_sorted(root, &q, ws_limit, newest_first)
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        // Ranking polish (Relevance mode): boost exact filename / stem / heading title matches above body mentions!
        if !newest_first && !ql.is_empty() && all_ws_hits.len() > 1 {
            all_ws_hits.sort_by_key(|h| {
                let rel_l = h.rel_path.to_lowercase();
                let stem_l = std::path::Path::new(&rel_l)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&rel_l);
                let title_l = h.title.to_lowercase();
                if rel_l == ql || stem_l == ql {
                    0u8
                } else if rel_l.contains(&ql) || title_l == ql {
                    1u8
                } else if title_l.contains(&ql) {
                    2u8
                } else {
                    3u8
                }
            });
        }

        let all_guide_hits = if q.is_empty() && explicit_guide {
            self.store
                .list_featured_app_guides(guide_limit)
                .unwrap_or_default()
        } else if q.len() >= 2 {
            self.store
                .search_app_guide(&q, guide_limit.max(8))
                .unwrap_or_default()
        } else {
            Vec::new()
        };

        let mut all_chat_hits = if !q.is_empty() {
            self.store
                .search_global_sorted(&q, chat_limit, newest_first)
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        if !newest_first && !ql.is_empty() && all_chat_hits.len() > 1 {
            all_chat_hits.sort_by_key(|h| {
                let name_l = h.session_name.to_lowercase();
                if name_l == ql {
                    0u8
                } else if name_l.contains(&ql) {
                    1u8
                } else {
                    2u8
                }
            });
        }

        let mut all_meta_hits: Vec<SearchHit> = Vec::new();
        if !q.is_empty() {
            for s in &self.sessions {
                let meta = format!(
                    "{} {} {} {}",
                    s.name,
                    s.model,
                    s.api_base,
                    s.workspace_dir.as_deref().unwrap_or("")
                );
                if meta.to_lowercase().contains(&ql)
                    && !all_meta_hits.iter().any(|h| h.session_id == s.id)
                {
                    let mut parts = vec![
                        format!("Model: {}", s.model),
                        format!("API: {}", s.api_base),
                    ];
                    if let Some(ws) = s.workspace_dir.as_deref()
                        && !ws.is_empty()
                    {
                        parts.push(format!("Workspace: {ws}"));
                    }
                    all_meta_hits.push(SearchHit {
                        session_id: s.id.clone(),
                        session_name: s.name.clone(),
                        turn_id: format!("meta-{}", s.id),
                        role: "settings".to_string(),
                        model: s.model.clone(),
                        snippet: parts.join("  •  "),
                        created_at: s.updated_at.clone(),
                    });
                }
            }
            if newest_first {
                all_meta_hits.sort_by(|a, b| b.created_at.cmp(&a.created_at));
            }
        }

        self.results.global_search_scope_counts = [
            all_guide_hits.len(),
            all_ws_hits.len(),
            all_chat_hits.len(),
            all_meta_hits.len(),
        ];

        if want_ws && !q.is_empty() && self.workspace.dir.is_some() {
            self.results.global_search_ws_hits = all_ws_hits;
            self.trigger_workspace_concept_search(q.clone(), cx);
        } else {
            self.results.global_search_ws_hits.clear();
            self.results.global_search_ws_semantic_hits.clear();
            self.semantic.ws_query_busy = false;
        }

        if want_guide {
            self.results.global_search_guide_hits =
                all_guide_hits.into_iter().take(guide_limit).collect();
        } else {
            self.results.global_search_guide_hits.clear();
        }

        let mut hits = if want_chat { all_chat_hits } else { Vec::new() };
        if want_meta {
            all_meta_hits.truncate(meta_limit);
            for mh in all_meta_hits {
                if !hits
                    .iter()
                    .any(|h| h.session_id == mh.session_id && h.role == "settings")
                {
                    hits.push(mh);
                }
            }
        }
        self.results.global_search_hits = hits;

        self.results.global_search_selected_idx = 0;
        self.results.global_search_scroll.scroll_to_item(0);
        cx.notify();
    }


    pub(crate) fn accept_global_search_hit(&mut self, idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(hit) = self.results.global_search_hits.get(idx).cloned() else {
            return;
        };
        self.results.global_search_open = false;
        self.select_session(hit.session_id, window, cx);
        self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
        cx.notify();
    }

    pub(crate) fn accept_workspace_search_hit(
        &mut self,
        idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(hit) = self.results.global_search_ws_hits.get(idx).cloned() else {
            return;
        };
        self.results.global_search_open = false;
        if !self.layout.doc_col_open {
            self.layout.doc_col_open = true;
            self.persist_session_layout();
        }
        let addr = hit.canonical_address();
        self.navigate_to_dataspace_address(&addr, false, Some(window), cx);
        self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
        cx.notify();
    }

    pub(crate) fn accept_guide_search_hit(
        &mut self,
        idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(hit) = self.results.global_search_guide_hits.get(idx).cloned() else {
            return;
        };
        self.results.global_search_open = false;
        if hit.kind == GuideEntryKind::Playbook {
            self.overlays.help_modal = Some(HelpModalKind::Guides);
            self.overlays.help_guide_journey = GuideJourney::All;
            self.overlays.help_scroll.set_offset(point(px(0.), px(0.)));
            self.overlays.about_modal_open = false;
            self.workspace.panel_open = false;
            self.comfy.modal_open = false;
            self.overlays.skills_modal_open = false;
            self.overlays.font_modal_open = false;
            self.overlays.help_search_input.update(cx, |inp, cx| {
                inp.set_value(hit.title.clone(), window, cx);
                inp.focus(window, cx);
            });
            cx.notify();
        } else if let Some(cmd) = hit.open_action.strip_prefix("yank:") {
            self.pull_text_into_prompt(cmd.to_string(), "Yanked command into Prompt", window, cx);
        } else if let Some(act) = hit.open_action.strip_prefix("open:") {
            self.execute_guide_open_action(act, window, cx);
        } else if !hit.command.is_empty() {
            self.pull_text_into_prompt(
                format!("{} ", hit.command),
                "Yanked command into Prompt",
                window,
                cx,
            );
        } else if hit.kind == GuideEntryKind::Shortcut {
            self.overlays.help_modal = Some(HelpModalKind::Shortcuts);
            self.overlays.help_scroll.set_offset(point(px(0.), px(0.)));
            self.overlays.about_modal_open = false;
            self.workspace.panel_open = false;
            self.comfy.modal_open = false;
            self.overlays.skills_modal_open = false;
            self.overlays.font_modal_open = false;
            let filter = if !hit.summary.is_empty() {
                hit.summary.clone()
            } else {
                hit.title.clone()
            };
            self.overlays.help_search_input.update(cx, |inp, cx| {
                inp.set_value(filter, window, cx);
                inp.focus(window, cx);
            });
            cx.notify();
        } else {
            self.overlays.help_modal = Some(HelpModalKind::Guides);
            self.overlays.help_guide_journey = GuideJourney::All;
            self.overlays.help_scroll.set_offset(point(px(0.), px(0.)));
            self.overlays.about_modal_open = false;
            self.overlays.help_search_input.update(cx, |inp, cx| {
                inp.set_value(hit.title.clone(), window, cx);
                inp.focus(window, cx);
            });
            cx.notify();
        }
    }

    pub(crate) fn capture_live_app_state(&self) -> LiveAppStateSnapshot {
        let layout_mode = if self.layout.zen_mode {
            "Shosai".to_string()
        } else if self.layout.kobo_mode {
            "Kōbō".to_string()
        } else if self.layout.collage_mode {
            "Collage".to_string()
        } else if self.layout.doc_col_open {
            "Conversation + Document".to_string()
        } else {
            "Conversation".to_string()
        };
        let active_doc_kind = if self.doc.active_table.is_some() {
            Some("Table".to_string())
        } else if let Some(st) = self.doc.active_structured.as_ref() {
            Some(st.format.label().to_string())
        } else if self.doc.active_pdf.is_some() {
            Some("PDF".to_string())
        } else if self.doc.active_html.is_some() {
            Some("HTML".to_string())
        } else if let Some(word) = self.doc.active_word.as_ref() {
            Some(word.kind.label().to_string())
        } else if self.doc.active_deck.is_some() {
            Some("Slide Deck".to_string())
        } else if self.workspace.active_doc.is_some() {
            Some("Markdown/Text".to_string())
        } else {
            None
        };
        let active_prov = self.active_llm_provider();
        LiveAppStateSnapshot {
            layout_mode,
            active_doc: self.workspace.active_doc.clone(),
            active_doc_kind,
            workspace_attached: self.workspace.dir.is_some(),
            pin_count: self.workspace.pinned_context.len(),
            rich_view: self.results.markdown_formatted,
            brief_mode: self.results.brief_mode,
            diffusion_enabled: self.comfy.diffusion_enabled,
            search_enabled: self.llm.online_enabled,
            global_online: self.config.providers.global_online,
            vim_enabled: self.prompt.vim_enabled,
            deck_view: self.deck.view.label().to_string(),
            active_provider: active_prov.name,
            active_model: if self.llm.selected_model.is_empty() {
                "none".to_string()
            } else {
                self.llm.selected_model.clone()
            },
        }
    }

    pub(crate) fn execute_guide_open_action(
        &mut self,
        action: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.overlays.help_modal = None;
        match action.trim() {
            "providers" => self.open_providers_modal(ProvidersModalTab::Llm, Some(window), cx),
            "comfy" => self.open_providers_modal(ProvidersModalTab::ComfyUi, Some(window), cx),
            "semantic" => self.open_providers_modal(ProvidersModalTab::Semantic, Some(window), cx),
            "workspace" => self.toggle_workspace_panel(Some(window), cx),
            "skills" => self.toggle_skills_modal_in_window(Some(window), cx),
            "font" => self.toggle_font_modal(Some(window), cx),
            "history" => self.open_doc_history(Some(window), cx),
            "chart" => {
                if self.doc.active_table.is_some() {
                    self.doc.table_chart_open = true;
                    if !self.layout.zen_mode {
                        self.layout.doc_col_open = true;
                    }
                    cx.notify();
                } else {
                    self.status_text = SharedString::from(
                        "Open a .csv, .tsv, or .xlsx table first to chart it",
                    );
                    cx.notify();
                }
            }
            "filter" => {
                if self.doc.active_table.is_some() {
                    self.toggle_table_filter_bar(Some(window), cx);
                } else {
                    self.status_text =
                        SharedString::from("Open a .csv, .tsv, or .xlsx table first to filter it");
                    cx.notify();
                }
            }
            "doc" => self.toggle_doc_column(cx),
            "collage" => {
                if !self.layout.collage_mode {
                    self.toggle_collage_layout(cx);
                }
            }
            "zen" => self.toggle_zen_mode(window, cx),
            "lexicon" => self.open_lexicon_at_cursor(window, cx),
            "ai_drawer" => self.toggle_ai_drawer(window, cx),
            "find" => self.open_find_bar(Some(window), cx),
            "compact" => self.compact_session(cx),
            "sidebar" => self.toggle_sidebar(cx),
            "timeline" => {
                if !self.layout.zen_mode {
                    self.toggle_timeline(Some(window), cx);
                }
            }
            "comfy_bar" => {
                if !self.layout.zen_mode {
                    self.toggle_config_bar_mode(window, cx);
                }
            }
            "negative_prompt" => {
                if !self.layout.zen_mode {
                    let scope = if matches!(
                        self.layout.model_bar_mode,
                        ModelBarMode::Comfy | ModelBarMode::ComfyEdit | ModelBarMode::ComfyPose
                    ) {
                        NegativePromptScope::Workflow
                    } else {
                        NegativePromptScope::Session
                    };
                    self.open_negative_prompt_popover(scope, window, cx);
                }
            }
            "help:guides" => {
                self.overlays.help_modal = Some(HelpModalKind::Guides);
                self.overlays.help_guide_journey = GuideJourney::All;
                self.overlays.help_scroll.set_offset(point(px(0.), px(0.)));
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
            "help:whats_new" => {
                self.show_whats_new_modal(window, cx);
            }
            "help:commands" => {
                self.show_slash_commands_help(None, window, cx);
            }
            "help:shortcuts" => {
                self.overlays.help_modal = Some(HelpModalKind::Shortcuts);
                self.overlays.help_scroll.set_offset(point(px(0.), px(0.)));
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
            "help:vim" => {
                self.overlays.help_modal = Some(HelpModalKind::Vim);
                self.overlays.help_scroll.set_offset(point(px(0.), px(0.)));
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
            "help:lexicon" => {
                self.overlays.help_modal = Some(HelpModalKind::Lexicon);
                self.overlays.help_scroll.set_offset(point(px(0.), px(0.)));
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
            "about" => {
                self.overlays.about_modal_open = true;
                self.overlays.help_modal = None;
                self.overlays.skills_modal_open = false;
                self.overlays.font_modal_open = false;
                self.comfy.modal_open = false;
                self.workspace.panel_open = false;
                cx.notify();
            }
            other if other.starts_with("deck:") => {
                let target = other.trim_start_matches("deck:");
                if !self.layout.collage_mode {
                    self.toggle_collage_layout(cx);
                }
                let mode = DeckViewMode::from_label(target);
                self.set_deck_view(mode, cx);
            }
            _ => {}
        }
    }

    pub(crate) fn accept_selected_global_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.global_search_total_len() == 0 {
            self.recompute_global_search(cx);
        }
        let total = self.global_search_total_len();
        if total == 0 {
            return;
        }
        let idx = self.results.global_search_selected_idx.min(total - 1);
        let guide_len = self.results.global_search_guide_hits.len();
        let ws_len = self.results.global_search_ws_hits.len();
        let ws_sem_len = self.results.global_search_ws_semantic_hits.len();
        if idx < guide_len {
            self.accept_guide_search_hit(idx, window, cx);
        } else if idx < guide_len + ws_len {
            self.accept_workspace_search_hit(idx - guide_len, window, cx);
        } else if idx < guide_len + ws_len + ws_sem_len {
            self.accept_workspace_semantic_hit(idx - guide_len - ws_len, window, cx);
        } else {
            self.accept_global_search_hit(idx - guide_len - ws_len - ws_sem_len, window, cx);
        }
    }


    pub(crate) fn close_overlays(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.layout.kobo_mode && (self.kobo.has_active_drag() || self.kobo.mask_painting) {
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
            self.kobo.active_slider_drag = None;
            self.kobo.split_wipe_dragging = false;
            self.kobo.active_resize = None;
            self.kobo.drag = None;
            cx.notify();
            return;
        }
        let mut changed = false;
        if self.overlays.active_picker.is_some() {
            self.close_picker(window, cx);
            return;
        } else if self
            .prompt
            .armed_action
            .as_ref()
            .is_some_and(|a| a.dropdown_open)
        {
            if let Some(ref mut act) = self.prompt.armed_action {
                act.dropdown_open = false;
                act.dropdown_items.clear();
                act.dropdown_idx = 0;
            }
            window.focus(&self.prompt.armed_action_focus, cx);
            cx.notify();
            return;
        } else if self.prompt.command_palette_open {
            self.close_command_palette(window, cx);
            return;
        } else if self.prompt.armed_action.is_some()
            && self.prompt.armed_action_focus.is_focused(window)
        {
            // Esc while focused on the docked horizontal function bar unambiguously cancels & disarms.
            self.disarm_action_row(window, cx);
            return;
        } else if self.overlays.image_context_menu.is_some() {
            self.close_image_context_menu(window, cx);
            return;
        } else if self.overlays.word_web_context_menu.is_some() {
            self.close_word_web_context_menu(window, cx);
            return;
        } else if self.overlays.spark_context_menu.is_some() {
            self.close_spark_context_menu(window, cx);
            return;
        } else if self.overlays.timeline_context_menu.is_some() {
            self.close_timeline_context_menu(window, cx);
            return;
        } else if self.overlays.kobo_milestone_context_menu.is_some() {
            self.close_kobo_milestone_context_menu(window, cx);
            return;
        } else if self.kobo.vision_reader_open {
            self.kobo.vision_reader_open = false;
            self.kobo.focus_handle.focus(window, cx);
            cx.notify();
            return;
        } else if self.kobo.sliders_popover_open {
            self.kobo.sliders_popover_open = false;
            self.kobo.focus_handle.focus(window, cx);
            cx.notify();
            return;
        } else if self.kobo.export_popover_open {
            self.kobo.export_popover_open = false;
            self.kobo.focus_handle.focus(window, cx);
            cx.notify();
            return;
        } else if self.overlays.workspace_context_menu.is_some() {
            self.close_workspace_context_menu(window, cx);
            return;
        } else if self.overlays.image_lightbox.is_some() {
            self.close_image_lightbox(window, cx);
            return;
        } else if self.comfy.negative_popover_open.is_some() {
            self.close_negative_prompt_popover(window, cx);
            return;
        } else if self.results.turn_actions_popover.take().is_some() {
            self.focus_after_overlay(window, cx);
            changed = true;
        } else if self.deck.matrix_menu_open {
            self.deck.matrix_menu_open = false;
            self.focus_after_overlay(window, cx);
            changed = true;
        } else if self.overlays.global_online_confirm_open {
            self.overlays.global_online_confirm_open = false;
            self.status_text = SharedString::from("Stayed Local-Only (Global Online remains OFF)");
            self.focus_after_overlay(window, cx);
            changed = true;
        } else if self.overlays.pending_delete_provider.take().is_some() {
            if self.comfy.modal_open {
                self.root_focus_handle.focus(window, cx);
            } else {
                self.focus_after_overlay(window, cx);
            }
            changed = true;
        } else if self.overlays.pending_delete_session.take().is_some() {
            self.focus_after_overlay(window, cx);
            changed = true;
        } else if self.overlays.pending_clear_history.take().is_some() {
            if self.prompt.history_popup_open {
                self.prompt
                    .history_search_input
                    .update(cx, |inp, cx| inp.focus(window, cx));
            } else {
                self.focus_after_overlay(window, cx);
            }
            changed = true;
        } else if self.overlays.pending_delete_turn.take().is_some() {
            self.focus_after_overlay(window, cx);
            changed = true;
        } else if self.overlays.pending_fork_turn.take().is_some() {
            self.focus_after_overlay(window, cx);
            changed = true;
        } else if self.lexicon.open && self.lexicon.help_open {
            self.lexicon.help_open = false;
            self.refocus_lexicon_popover(window, cx);
            changed = true;
        } else if self.lexicon.open {
            self.lexicon.open = false;
            self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
            changed = true;
        } else if self.overlays.about_modal_open {
            self.overlays.about_modal_open = false;
            self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
            changed = true;
        } else if self.overlays.help_modal.is_some() {
            self.overlays.help_modal = None;
            self.clear_shortcut_recording_state();
            self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
            changed = true;
        } else if self.prompt.triage_open && self.prompt.triage_focus.is_focused(window) {
            self.close_triage_bar(window, cx);
            return;
        } else if self.ai_drawer.busy {
            self.stop_ai_drawer(cx);
            return;
        } else if self.layout.zen_mode && self.workspace.zen_redline.is_some() {
            let ai_focused = self.ai_drawer.open
                && self
                    .ai_drawer
                    .input
                    .read(cx)
                    .focus_handle(cx)
                    .is_focused(window);
            if ai_focused {
                self.ai_drawer.slash_matches.clear();
                window.focus(&self.workspace.zen_redline_focus, cx);
                changed = true;
            } else {
                self.finish_zen_redline(window, cx);
                return;
            }
        } else if self.ai_drawer.open {
            if self.ai_drawer.completion_open {
                self.ai_drawer.completion_open = false;
                self.ai_drawer.completion_items.clear();
                self.ai_drawer.completion_idx = 0;
                changed = true;
            } else if self.layout.zen_mode {
                let ai_focused = self
                    .ai_drawer
                    .input
                    .read(cx)
                    .focus_handle(cx)
                    .is_focused(window);
                if ai_focused || self.ai_drawer.zen_tab != ZenCompanionTab::Assistant {
                    // In Zen Mode, Esc from the Companion returns focus straight to your writing
                    // cursor while keeping the Assistant results visible beside your draft!
                    self.ai_drawer.slash_matches.clear();
                    self.ai_drawer.active_signature_help = None;
                    self.ai_drawer.completion_items.clear();
                    self.ai_drawer.completion_open = false;
                    self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                    changed = true;
                } else {
                    self.ai_drawer.open = false;
                    self.ai_drawer.slash_matches.clear();
                    self.ai_drawer.active_signature_help = None;
                    self.ai_drawer.completion_items.clear();
                    self.ai_drawer.completion_open = false;
                    self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                    changed = true;
                }
            } else {
                self.ai_drawer.open = false;
                self.ai_drawer.slash_matches.clear();
                self.ai_drawer.active_signature_help = None;
                self.ai_drawer.completion_items.clear();
                self.ai_drawer.completion_open = false;
                self.focus_after_overlay(window, cx);
                changed = true;
            }
        } else if let Some(te) = self.doc.active_table_editor.as_mut()
            && te.editing_cell
        {
            self.table_editor_commit_cell_input(cx);
            if let Some(te2) = self.doc.active_table_editor.as_mut() {
                te2.editing_cell = false;
            }
            window.focus(&self.doc.table_editor_focus, cx);
            changed = true;
        } else if self.overlays.font_modal_open {
            self.overlays.font_modal_open = false;
            self.overlays.kbd_focus = None;
            self.overlays.kbd_focus_return = None;
            self.focus_after_overlay(window, cx);
            changed = true;
        } else if self.overlays.skills_modal_open {
            self.overlays.skills_modal_open = false;
            self.overlays.kbd_focus = None;
            self.overlays.kbd_focus_return = None;
            self.focus_after_overlay(window, cx);
            changed = true;
        } else if self.comfy.modal_open {
            self.comfy.modal_open = false;
            self.overlays.kbd_focus = None;
            self.overlays.kbd_focus_return = None;
            self.focus_after_overlay(window, cx);
            changed = true;
        } else if self.workspace.panel_open {
            self.workspace.panel_open = false;
            self.overlays.kbd_focus = None;
            self.overlays.kbd_focus_return = None;
            self.focus_after_overlay(window, cx);
            changed = true;
        } else if self.doc.history_open {
            self.doc.history_open = false;
            self.doc.history_diff_preview = None;
            self.focus_after_overlay(window, cx);
            changed = true;
        } else if self.prompt.history_popup_open {
            self.prompt.history_popup_open = false;
            self.focus_after_overlay(window, cx);
            changed = true;
        } else if self.prompt.predictive_popup_open {
            self.prompt.predictive_popup_open = false;
            self.prompt.predictive_items.clear();
            self.focus_after_overlay(window, cx);
            changed = true;
        } else if !self.prompt.slash_matches.is_empty() {
            self.prompt.slash_matches.clear();
            self.focus_after_overlay(window, cx);
            changed = true;
        } else if self.results.global_search_open {
            self.results.global_search_open = false;
            self.focus_after_overlay(window, cx);
            changed = true;
        } else if self.results.find_bar_open {
            self.results.find_bar_open = false;
            self.focus_after_overlay(window, cx);
            changed = true;
        } else if self.prompt.grammar_hover.is_some() {
            self.dismiss_grammar_hover(cx);
            changed = true;
        } else if self.prompt.triage_open {
            self.prompt.triage_open = false;
            self.focus_after_overlay(window, cx);
            changed = true;
        } else if self.prompt.preflight_open {
            self.prompt.preflight_open = false;
            self.focus_after_overlay(window, cx);
            changed = true;
        } else if self.renaming_session {
            self.renaming_session = false;
            self.focus_after_overlay(window, cx);
            changed = true;
        } else if self.overlays.kbd_focus.is_some() {
            self.kbd_focus_clear_to_prompt(window, cx);
            return;
        } else if self.prompt.armed_action.is_some() {
            if self.prompt.armed_action_focus.is_focused(window) {
                if let Some(ref mut act) = self.prompt.armed_action {
                    act.focused_slot = None;
                }
                self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                changed = true;
            } else {
                self.disarm_action_row(window, cx);
                return;
            }
        } else if self.comfy.editing_source_image.is_some() {
            self.comfy.editing_source_image = None;
            self.comfy.edit_override_workflow = None;
            self.comfy.edit_override_res = None;
            self.prompt.vision_images.clear();
            self.restore_bar_mode_after_staged_clear(Some(window), cx);
            self.status_text = SharedString::from("Cleared Image Edit source");
            self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
            changed = true;
        } else if !self.comfy.posing_source_images.is_empty() {
            self.comfy.posing_source_images.clear();
            self.comfy.pose_override_workflow = None;
            self.comfy.pose_override_ar = None;
            self.restore_bar_mode_after_staged_clear(Some(window), cx);
            self.status_text = SharedString::from("Cleared Image Pose subject(s)");
            self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
            changed = true;
        } else if self.prompt.editing_turn.is_some() {
            self.cancel_edit_last_entry(window, cx);
            return;
        } else if self.prompt.vim_enabled && self.prompt.vim.mode != VimMode::Normal {
            // Belt-and-suspenders: guarantee Escape ALWAYS leaves Vim Insert/Visual/Command -> Normal!
            let was_insert = self.prompt.vim.mode == VimMode::Insert;
            let was_command = self.prompt.vim.mode == VimMode::Command;
            self.prompt.vim.mode = VimMode::Normal;
            self.prompt.vim.cmdline.clear();
            self.prompt.vim.reset_pending();
            if was_command {
                self.clear_vim_cmd_tab_state();
                self.prompt.vim_cmd_input
                    .update(cx, |inp, cx| inp.set_value("", window, cx));
                self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
            } else if was_insert {
                self.prompt.input.update(cx, |ed, cx| {
                    let cur = ed.cursor();
                    if cur > 0 {
                        let txt = ed.value().to_string();
                        let prev = txt[..cur.min(txt.len())]
                            .char_indices()
                            .next_back()
                            .map(|(i, _)| i)
                            .unwrap_or(0);
                        ed.set_selections(vec![(prev..prev, false)], cx);
                    }
                });
            }
            self.sync_vim_cursor(cx);
            self.status_text = SharedString::from("-- NORMAL --");
            changed = true;
        } else if self.deck.focus_handle.is_focused(window)
            || self.layout.timeline_focus.is_focused(window)
        {
            self.focus_pane(ActivePane::Prompt, window, cx);
            changed = true;
        } else if self.llm.busy || self.comfy.busy || !self.comfy.queue.is_empty() {
            self.stop_generation(cx);
            return;
        }
        if changed {
            cx.notify();
        }
    }


    pub(crate) fn clear_shortcut_recording_state(&mut self) {
        self.overlays.recording_shortcut = None;
        self.overlays.shortcut_conflict = None;
        self.overlays.shortcut_hint_note = None;
    }

    pub(crate) fn show_shortcuts_doc(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_shortcut_recording_state();
        if self.overlays.help_modal == Some(HelpModalKind::Shortcuts) {
            self.overlays.help_modal = None;
            self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
            cx.notify();
            return;
        }
        self.overlays.help_modal = Some(HelpModalKind::Shortcuts);
        self.overlays.help_scroll.set_offset(point(px(0.), px(0.)));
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

    pub(crate) fn handle_shortcut_recording_keystroke(
        &mut self,
        ks: &gpui_kit::gpui::Keystroke,
        cx: &mut Context<Self>,
    ) -> bool {
        if !matches!(
            self.overlays.help_modal,
            Some(HelpModalKind::Shortcuts | HelpModalKind::Vim | HelpModalKind::Lexicon)
        ) {
            return false;
        }
        let Some(action_id) = self.overlays.recording_shortcut.clone() else {
            return false;
        };
        let no_mods = !ks.modifiers.control
            && !ks.modifiers.alt
            && !ks.modifiers.platform
            && !ks.modifiers.shift;
        if no_mods && ks.key == "escape" {
            self.clear_shortcut_recording_state();
            self.status_text = SharedString::from("Shortcut rebind cancelled");
            cx.notify();
        } else if no_mods && ks.key == "backspace" {
            self.reset_custom_keybinding(&action_id, cx);
        } else if no_mods
            && ks.key == "delete"
            && crate::keybindings::find_customizable_action(&action_id)
                .is_none_or(|s| !s.scope.allows_single_key())
        {
            self.reset_custom_keybinding(&action_id, cx);
        } else if let Some(binding) =
            crate::keybindings::keystroke_to_binding_for_action(&action_id, ks)
        {
            self.set_custom_keybinding(&action_id, binding, cx);
        } else {
            let raw = ks.key.trim().to_ascii_lowercase();
            let is_bare_mod = matches!(
                raw.as_str(),
                "control"
                    | "shift"
                    | "alt"
                    | "platform"
                    | "meta"
                    | "super"
                    | "command"
                    | "option"
                    | ""
            );
            if !is_bare_mod {
                self.overlays.shortcut_hint_note = Some(SharedString::from(
                    "Include Ctrl, Alt, Cmd, or an F-key — Backspace resets • Esc cancels",
                ));
                cx.notify();
            }
        }
        self.overlays.swallow_next_keydown = true;
        true
    }

    fn apply_action_keybinding_to_config(&mut self, action_id: &str, keystroke: &str) {
        let is_macos = cfg!(target_os = "macos");
        if let Some(spec) = crate::keybindings::find_customizable_action(action_id) {
            let defaults = if is_macos { spec.macos } else { spec.linux_win };
            let trimmed = keystroke.trim();
            let matches_default = defaults.first().is_some_and(|d| {
                if spec.scope.is_case_sensitive() {
                    *d == trimmed
                } else {
                    d.eq_ignore_ascii_case(trimmed)
                }
            });
            if matches_default {
                self.config.keybindings.remove(action_id);
                return;
            }
            let stored = if spec.scope.is_case_sensitive() {
                trimmed.to_string()
            } else {
                trimmed.to_ascii_lowercase()
            };
            self.config.keybindings.insert(action_id.to_string(), stored);
            return;
        }
        self.config
            .keybindings
            .insert(action_id.to_string(), keystroke.trim().to_ascii_lowercase());
    }

    pub(crate) fn set_custom_keybinding(
        &mut self,
        action_id: &str,
        keystroke: String,
        cx: &mut Context<Self>,
    ) {
        let Some(spec) = crate::keybindings::find_customizable_action(action_id) else {
            self.clear_shortcut_recording_state();
            cx.notify();
            return;
        };
        let is_macos = cfg!(target_os = "macos");
        let previous_override = self.config.keybindings.get(action_id).cloned();
        let previous_effective_key = crate::keybindings::effective_primary_keystroke(
            action_id,
            &self.config.keybindings,
            is_macos,
        );
        let conflicts = crate::keybindings::find_binding_conflicts(
            action_id,
            &keystroke,
            &self.config.keybindings,
            is_macos,
        );
        self.apply_action_keybinding_to_config(action_id, &keystroke);
        self.persist_config();
        bind_keys_with_overrides(&self.config.keybindings, cx);
        self.overlays.recording_shortcut = None;
        self.overlays.shortcut_hint_note = None;
        let pretty = crate::keybindings::format_action_binding_for_platform(
            &keystroke,
            spec.scope,
            is_macos,
        );
        if !conflicts.is_empty() {
            let other_names = conflicts
                .iter()
                .map(|c| format!("\"{}\"", c.label))
                .collect::<Vec<_>>()
                .join(", ");
            let note = format!(
                "Conflict: {pretty} is also bound to {other_names} — swap, rebind, or undo"
            );
            self.overlays.shortcut_conflict = Some(ShortcutConflictState {
                action_id: action_id.to_string(),
                new_key: keystroke,
                previous_override,
                previous_effective_key,
                conflicting_ids: conflicts.iter().map(|c| c.id).collect(),
                message: SharedString::from(note.clone()),
            });
            self.status_text = SharedString::from(note);
        } else {
            self.overlays.shortcut_conflict = None;
            self.status_text = SharedString::from(format!(
                "Shortcut updated: {} → {pretty} (saved in config.toml)",
                spec.label
            ));
        }
        cx.notify();
    }

    /// 1-click conflict resolution: swaps the newly bound action with the first conflicting
    /// action, handing the vacated keystroke cleanly to the other action.
    pub(crate) fn swap_conflicting_keybinding(&mut self, cx: &mut Context<Self>) {
        let Some(conflict) = self.overlays.shortcut_conflict.take() else {
            return;
        };
        let Some(&other_id) = conflict.conflicting_ids.first() else {
            cx.notify();
            return;
        };
        if !conflict.previous_effective_key.is_empty() {
            self.apply_action_keybinding_to_config(other_id, &conflict.previous_effective_key);
        }
        self.persist_config();
        bind_keys_with_overrides(&self.config.keybindings, cx);
        let is_macos = cfg!(target_os = "macos");
        let a_spec = crate::keybindings::find_customizable_action(&conflict.action_id);
        let b_spec = crate::keybindings::find_customizable_action(other_id);
        let a_lbl = a_spec.map(|s| s.label).unwrap_or(conflict.action_id.as_str());
        let b_lbl = b_spec.map(|s| s.label).unwrap_or(other_id);
        let a_scope = a_spec
            .map(|s| s.scope)
            .unwrap_or(crate::keybindings::KeybindingScope::Global);
        let b_scope = b_spec
            .map(|s| s.scope)
            .unwrap_or(crate::keybindings::KeybindingScope::Global);
        let a_key = crate::keybindings::format_action_binding_for_platform(
            &conflict.new_key,
            a_scope,
            is_macos,
        );
        let b_key = crate::keybindings::format_action_binding_for_platform(
            &conflict.previous_effective_key,
            b_scope,
            is_macos,
        );
        self.status_text = SharedString::from(format!(
            "Swapped shortcuts: {a_lbl} → {a_key} • {b_lbl} → {b_key}"
        ));
        cx.notify();
    }

    /// 1-click conflict resolution: reverts the just-bound action back to its previous shortcut.
    pub(crate) fn undo_conflicting_keybinding(&mut self, cx: &mut Context<Self>) {
        let Some(conflict) = self.overlays.shortcut_conflict.take() else {
            return;
        };
        match conflict.previous_override {
            Some(prev) => {
                self.config.keybindings.insert(conflict.action_id.clone(), prev);
            }
            None => {
                self.config.keybindings.remove(&conflict.action_id);
            }
        }
        self.persist_config();
        bind_keys_with_overrides(&self.config.keybindings, cx);
        self.status_text = SharedString::from("Reverted conflicting shortcut change");
        cx.notify();
    }

    /// 1-click conflict resolution: starts recording a new shortcut for the conflicting action.
    pub(crate) fn rebind_conflicting_other(&mut self, cx: &mut Context<Self>) {
        let Some(conflict) = self.overlays.shortcut_conflict.take() else {
            return;
        };
        if let Some(&other_id) = conflict.conflicting_ids.first() {
            self.overlays.recording_shortcut = Some(other_id.to_string());
            self.overlays.shortcut_hint_note = None;
        }
        cx.notify();
    }

    pub(crate) fn reset_custom_keybinding(&mut self, action_id: &str, cx: &mut Context<Self>) {
        self.config.keybindings.remove(action_id);
        self.persist_config();
        bind_keys_with_overrides(&self.config.keybindings, cx);
        self.clear_shortcut_recording_state();
        if let Some(spec) = crate::keybindings::find_customizable_action(action_id) {
            let badge = crate::keybindings::effective_action_badge(
                action_id,
                &self.config.keybindings,
                cfg!(target_os = "macos"),
            );
            self.status_text = SharedString::from(format!(
                "Shortcut reset to default: {} → {badge}",
                spec.label
            ));
        }
        cx.notify();
    }

    pub(crate) fn reset_tab_custom_keybindings(
        &mut self,
        kind: HelpModalKind,
        cx: &mut Context<Self>,
    ) {
        let ids = crate::keybindings::action_ids_for_help_tab(kind);
        let mut removed = 0usize;
        for id in ids {
            if self.config.keybindings.remove(id).is_some() {
                removed += 1;
            }
        }
        self.persist_config();
        bind_keys_with_overrides(&self.config.keybindings, cx);
        self.clear_shortcut_recording_state();
        let tab_label = match kind {
            HelpModalKind::Shortcuts => "Shortcuts",
            HelpModalKind::Vim => "Prompt Vim",
            HelpModalKind::Lexicon => "Lexicon",
            HelpModalKind::Commands => "Commands",
            HelpModalKind::Guides => "Guides",
            HelpModalKind::WhatsNew => "What's New",
        };
        self.status_text = SharedString::from(format!(
            "Reset {removed} custom shortcut{} in {tab_label} to defaults",
            if removed == 1 { "" } else { "s" }
        ));
        cx.notify();
    }

    pub(crate) fn reset_all_custom_keybindings(&mut self, cx: &mut Context<Self>) {
        self.config.keybindings.clear();
        self.persist_config();
        bind_keys_with_overrides(&self.config.keybindings, cx);
        self.clear_shortcut_recording_state();
        self.status_text = SharedString::from("All keyboard shortcuts reset to defaults");
        cx.notify();
    }

    pub(crate) fn show_slash_commands_help(
        &mut self,
        initial_query: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.clear_shortcut_recording_state();
        self.prompt.slash_matches.clear();
        self.overlays.help_modal = Some(HelpModalKind::Commands);
        self.overlays.help_commands_category = None;
        self.overlays.help_scroll.set_offset(point(px(0.), px(0.)));
        self.overlays.about_modal_open = false;
        self.workspace.panel_open = false;
        self.comfy.modal_open = false;
        self.overlays.skills_modal_open = false;
        self.overlays.font_modal_open = false;
        let q = initial_query.unwrap_or("").trim().to_string();
        self.overlays.help_search_input.update(cx, |inp, cx| {
            inp.set_value(q, window, cx);
            inp.focus(window, cx);
        });
        cx.notify();
    }

    pub(crate) fn show_whats_new_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_shortcut_recording_state();
        self.overlays.help_modal = Some(HelpModalKind::WhatsNew);
        self.overlays.help_scroll.set_offset(point(px(0.), px(0.)));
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

    /// Universal `F1` help trigger:
    /// - When Lexicon is open, toggles the in-popover Lexicon Help Guide cleanly.
    /// - Otherwise opens Help (Shortcuts) and cycles `Shortcuts -> Vim -> Lexicon -> Guides -> WhatsNew -> Shortcuts` on each press.
    pub(crate) fn cycle_help_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.lexicon.open {
            self.lexicon.help_open = !self.lexicon.help_open;
            self.refocus_lexicon_popover(window, cx);
            cx.notify();
            return;
        }
        let next = match self.overlays.help_modal {
            None => {
                self.overlays.help_search_input.update(cx, |inp, cx| {
                    inp.set_value("", window, cx);
                });
                if !self.prompt.slash_matches.is_empty() {
                    self.prompt.slash_matches.clear();
                    HelpModalKind::Commands
                } else {
                    HelpModalKind::Shortcuts
                }
            }
            Some(cur) => cur.next(),
        };
        self.clear_shortcut_recording_state();
        self.overlays.help_modal = Some(next);
        self.overlays.help_scroll.set_offset(point(px(0.), px(0.)));
        self.overlays.about_modal_open = false;
        self.workspace.panel_open = false;
        self.comfy.modal_open = false;
        self.overlays.skills_modal_open = false;
        self.overlays.font_modal_open = false;
        self.overlays.help_search_input.update(cx, |inp, cx| {
            inp.focus(window, cx);
        });
        cx.notify();
    }

    /// True whenever a modal or Lexicon popover is open above the main workspace so background
    /// `Alt+` shortcuts never fire behind an active overlay.
    pub(crate) fn has_blocking_modal_overlay(&self) -> bool {
        self.overlays.image_lightbox.is_some()
            || self.comfy.negative_popover_open.is_some()
            || self.lexicon.open
            || self.overlays.help_modal.is_some()
            || self.overlays.about_modal_open
            || self.overlays.skills_modal_open
            || self.overlays.font_modal_open
            || self.overlays.global_online_confirm_open
            || self.overlays.pending_delete_turn.is_some()
            || self.overlays.pending_fork_turn.is_some()
            || self.overlays.pending_delete_session.is_some()
            || self.overlays.pending_delete_provider.is_some()
            || self.overlays.pending_clear_history.is_some()
            || self.comfy.modal_open
            || self.workspace.panel_open
    }

    /// True whenever ANY dropdown menu (`PickerKind`, `gpui_kit::Select`, Deck Matrix multiselect,
    /// or floating context menu) is currently open and must own all mouse + keyboard input.
    pub(crate) fn has_open_dropdown(&self, cx: &App) -> bool {
        self.overlays.active_picker.is_some()
            || self.deck.matrix_menu_open
            || self.overlays.image_context_menu.is_some()
            || self.overlays.word_web_context_menu.is_some()
            || self.overlays.spark_context_menu.is_some()
            || self.overlays.timeline_context_menu.is_some()
            || self.overlays.kobo_milestone_context_menu.is_some()
            || self.overlays.workspace_context_menu.is_some()
            || gpui_kit::base::GlobalState::is_in_deferred_context(cx)
    }

    pub(crate) fn has_non_picker_blocking_dropdown(&self) -> bool {
        self.deck.matrix_menu_open
            || self.overlays.image_context_menu.is_some()
            || self.overlays.word_web_context_menu.is_some()
            || self.overlays.spark_context_menu.is_some()
            || self.overlays.timeline_context_menu.is_some()
            || self.overlays.kobo_milestone_context_menu.is_some()
            || self.overlays.workspace_context_menu.is_some()
    }

    /// Arms the full-window pointer-release shield on `MouseDown` inside any dropdown/menu/popover
    /// so that if the overlay closes before the user releases the mouse button (`MouseUp`), the
    /// trailing `MouseUp`, drag `MouseMove`, hover, and `TextView` link/selection events behind
    /// it are swallowed cleanly until button release.
    pub(crate) fn arm_pointer_release_shield(&mut self, cx: &mut Context<Self>) {
        gpui_kit::base::GlobalState::suppress_text_selection(cx);
        self.overlays.swallow_pointer_until_up = true;
        cx.notify();
    }

    /// Disarms the pointer-release shield once the button release (`MouseUp`) has been swallowed.
    pub(crate) fn disarm_pointer_release_shield(&mut self, cx: &mut Context<Self>) {
        if self.overlays.swallow_pointer_until_up {
            self.overlays.swallow_pointer_until_up = false;
            cx.notify();
        }
    }


    /// Synchronizes per-session manual skills and ComfyUI active prompt/negative/workflow state
    /// from `sess` so creating, switching, duplicating, or deleting a session NEVER leaks manual
    /// skills (like `moss` or `qwen-image`) or the previous session's Active Image Prompt.
    pub(crate) fn sync_session_skills_and_comfy_state(&mut self, sess: &SessionRecord) {
        self.comfy.active_workflow = sess
            .comfy_workflow
            .clone()
            .filter(|w| !w.trim().is_empty())
            .or_else(|| resolve_comfy_workflow(&self.comfy.workflows, "").map(|w| w.stem));
        let healed_active = sess
            .active_comfy_prompt
            .as_deref()
            .and_then(sanitize_active_comfy_prompt);
        if healed_active != sess.active_comfy_prompt {
            let _ = self.store.update_session_active_comfy_prompt(
                &sess.id,
                healed_active.as_deref(),
                healed_active
                    .as_ref()
                    .and_then(|_| sess.active_comfy_prompt_source.as_deref()),
            );
        }
        self.comfy.active_prompt = healed_active;
        self.comfy.active_prompt_source =
            ActivePromptSource::parse(sess.active_comfy_prompt_source.as_deref());
        self.comfy.active_negative = sess.active_comfy_negative.clone();
        self.comfy.active_image = sess
            .active_comfy_image
            .as_deref()
            .map(PathBuf::from)
            .filter(|p| p.is_file());
        self.comfy.editing_source_image = None;
        self.comfy.edit_override_workflow = None;
        self.comfy.edit_override_res = None;
        self.comfy.posing_source_images.clear();
        self.comfy.pose_override_workflow = None;
        self.comfy.pose_override_ar = None;
        self.layout.pre_staged_bar_mode = None;
        if matches!(
            self.layout.model_bar_mode,
            ModelBarMode::ComfyEdit | ModelBarMode::ComfyPose
        ) {
            self.layout.model_bar_mode = if self.comfy.diffusion_enabled {
                ModelBarMode::Comfy
            } else {
                ModelBarMode::Llm
            };
        }
        self.prompt.vision_images.clear();
        self.comfy.negative_popover_open = None;
        self.apply_active_comfy_workflow_profile();
        self.comfy.modal_open = false;
        self.overlays.skills_modal_open = false;
        self.overlays.manual_skills = sess.manual_skills.clone();
    }

    /// Resets transient Deck gallery state whenever the active session changes so images,
    /// Favorites, Trash, Compare A/B slots, and Inspect selection never bleed from the previous
    /// session into the newly opened session.
    pub(crate) fn reset_deck_for_session_switch(&mut self, cx: &mut Context<Self>) {
        self.deck.scope = DeckScope::Session;
        self.deck.compare_a = None;
        self.deck.compare_b = None;
        self.deck.selected_idx = None;
        self.deck.confirm_empty_trash = false;
        self.deck.confirm_delete_trash_path = None;
        self.deck.items.clear();
        self.deck.trash_count = 0;
        if self.deck.view == DeckViewMode::Inspect {
            self.deck.view = DeckViewMode::Grid;
        }
        self.deck.selects_dirty = true;
        self.refresh_deck_items_async(cx);
    }

    pub(crate) fn apply_current_theme(&self, window: Option<&mut Window>, cx: &mut App) {
        apply_jinrai_theme_with_fonts(
            self.layout.dark_mode,
            self.config.ui.follow_omarchy_theme,
            self.config.ui.font_size,
            self.config.ui.prompt_font_size,
            &self.config.ui.ui_font,
            &self.config.ui.mono_font,
            window,
            cx,
        );
    }


    pub(crate) fn toggle_theme_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.layout.dark_mode = !self.layout.dark_mode;
        self.apply_current_theme(Some(window), cx);
        self.sync_editor_underlines(cx);
        self.persist_config();
        self.status_text = SharedString::from(if self.layout.dark_mode {
            "Theme: Dark"
        } else {
            "Theme: Light"
        });
        cx.notify();
    }


    /// Global zoom (`Ctrl+=` / `Ctrl+-` / `Ctrl+0`): scales UI, Prompt, and Document font sizes together.
    pub(crate) fn adjust_font_size(&mut self, delta: Option<f32>, window: &mut Window, cx: &mut Context<Self>) {
        match delta {
            Some(d) => {
                self.config.ui.font_size = (self.config.ui.font_size + d).clamp(10.0, 28.0);
                self.config.ui.prompt_font_size =
                    (self.config.ui.prompt_font_size + d).clamp(10.0, 28.0);
                self.config.ui.doc_font_size =
                    (self.config.ui.doc_font_size + d).clamp(10.0, 28.0);
            }
            None => {
                self.config.ui.font_size = 14.0;
                self.config.ui.prompt_font_size = 14.0;
                self.config.ui.doc_font_size = 14.0;
            }
        }
        self.apply_current_theme(Some(window), cx);
        self.persist_config();
        self.status_text = SharedString::from(format!(
            "Fonts — UI {:.0}px • Prompt {:.0}px • Document {:.0}px",
            self.config.ui.font_size,
            self.config.ui.prompt_font_size,
            self.config.ui.doc_font_size
        ));
        cx.notify();
    }

    pub(crate) fn adjust_ui_font_size(
        &mut self,
        delta: Option<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.config.ui.font_size = match delta {
            Some(d) => (self.config.ui.font_size + d).clamp(10.0, 28.0),
            None => 14.0,
        };
        self.apply_current_theme(Some(window), cx);
        self.persist_config();
        self.status_text = SharedString::from(format!("UI font size: {:.0}px", self.config.ui.font_size));
        cx.notify();
    }

    pub(crate) fn adjust_prompt_font_size(
        &mut self,
        delta: Option<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.config.ui.prompt_font_size = match delta {
            Some(d) => (self.config.ui.prompt_font_size + d).clamp(10.0, 28.0),
            None => 14.0,
        };
        self.apply_current_theme(Some(window), cx);
        self.persist_config();
        self.status_text = SharedString::from(format!(
            "Prompt font size: {:.0}px",
            self.config.ui.prompt_font_size
        ));
        cx.notify();
    }

    pub(crate) fn adjust_doc_font_size(&mut self, delta: Option<f32>, cx: &mut Context<Self>) {
        self.config.ui.doc_font_size = match delta {
            Some(d) => (self.config.ui.doc_font_size + d).clamp(10.0, 28.0),
            None => 14.0,
        };
        self.persist_config();
        self.status_text = SharedString::from(format!(
            "Document font size: {:.0}px",
            self.config.ui.doc_font_size
        ));
        cx.notify();
    }


    pub(crate) fn cycle_session(&mut self, delta: i32, window: &mut Window, cx: &mut Context<Self>) {
        if self.llm.busy || self.sessions.len() <= 1 {
            return;
        }
        let Some(cur) = self
            .sessions
            .iter()
            .position(|s| s.id == self.active_session_id)
        else {
            return;
        };
        let len = self.sessions.len() as i32;
        let next = (cur as i32 + delta).rem_euclid(len) as usize;
        let target_id = self.sessions[next].id.clone();
        self.select_session(target_id, window, cx);
    }


    pub(crate) fn toggle_skills_modal_in_window(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        self.overlays.skills_modal_open = !self.overlays.skills_modal_open;
        if self.overlays.skills_modal_open {
            self.workspace.panel_open = false;
            self.comfy.modal_open = false;
            self.overlays.font_modal_open = false;
            self.overlays.help_modal = None;
            self.overlays.discovered_skills = discover_user_skills();
            if let Some(win) = window {
                self.overlays.skills_filter_input.update(cx, |inp, cx| {
                    inp.set_value("", win, cx);
                    inp.focus(win, cx);
                });
            }
        } else if let Some(win) = window {
            self.focus_after_overlay(win, cx);
        }
        cx.notify();
    }

    pub(crate) fn clear_manual_skills(&mut self, cx: &mut Context<Self>) {
        if self.overlays.manual_skills.is_empty() {
            return;
        }
        self.overlays.manual_skills.clear();
        if let Some(s) = self
            .sessions
            .iter_mut()
            .find(|s| s.id == self.active_session_id)
        {
            s.manual_skills.clear();
            let _ = self.store.update_session_skills(&s.id, &[]);
        }
        self.status_text = SharedString::from("Cleared manual session skills");
        cx.notify();
    }


    pub(crate) fn toggle_font_modal(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        self.overlays.font_modal_open = !self.overlays.font_modal_open;
        if self.overlays.font_modal_open {
            self.workspace.panel_open = false;
            self.comfy.modal_open = false;
            self.overlays.skills_modal_open = false;
            self.overlays.help_modal = None;
            if self.overlays.installed_fonts.is_empty() {
                self.overlays.installed_fonts = cx.text_system().all_font_names();
            }
            if let Some(w) = window {
                self.root_focus_handle.focus(w, cx);
            }
        } else if let Some(w) = window {
            self.focus_after_overlay(w, cx);
        }
        cx.notify();
    }


    pub(crate) fn focus_after_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.layout.kobo_mode {
            self.kobo.focus_handle.focus(window, cx);
        } else if let Some(te) = self.doc.active_table_editor.as_ref() {
            if te.editing_cell {
                self.doc.table_editor_cell_input
                    .update(cx, |inp, cx| inp.focus(window, cx));
            } else {
                window.focus(&self.doc.table_editor_focus, cx);
            }
        } else {
            self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
        }
    }

    /// Global focus-invariant guard invoked by `cx.on_focus_lost` and `cx.observe_window_activation`.
    /// Because `gpui_kit::Root` wraps `JinraiApp`, if GPUI's focused handle becomes `None` or points
    /// to an unmounted element (closed popover/modal/find-bar/button/select), GPUI falls back to
    /// `Root`'s dispatch node above `JinraiApp` and drops all global shortcuts (`F1`, `Ctrl+L`,
    /// `Alt+D`, etc.). This guarantees `JinraiApp` ALWAYS holds valid focus while the window is active.
    pub(crate) fn restore_focus_if_lost(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.root_focus_handle.contains_focused(window, cx) {
            return;
        }
        if self.overlays.active_picker.is_some() {
            self.overlays
                .picker_search_input
                .update(cx, |inp, cx| inp.focus(window, cx));
        } else if self.lexicon.open {
            self.refocus_lexicon_popover(window, cx);
        } else if self.overlays.help_modal.is_some() {
            self.overlays
                .help_search_input
                .update(cx, |inp, cx| inp.focus(window, cx));
        } else if self.overlays.skills_modal_open {
            self.overlays
                .skills_filter_input
                .update(cx, |inp, cx| inp.focus(window, cx));
        } else if self.workspace.panel_open {
            self.workspace
                .dir_input
                .update(cx, |inp, cx| inp.focus(window, cx));
        } else if self.overlays.font_modal_open {
            self.root_focus_handle.focus(window, cx);
        } else if self.results.find_bar_open {
            self.results
                .find_input
                .update(cx, |inp, cx| inp.focus(window, cx));
        } else if self.ai_drawer.open && !self.layout.zen_mode {
            self.ai_drawer
                .input
                .update(cx, |inp, cx| inp.focus(window, cx));
        } else if self.results.global_search_open {
            self.results
                .global_search_input
                .update(cx, |inp, cx| inp.focus(window, cx));
        } else if self.results.find_bar_open {
            self.results
                .find_input
                .update(cx, |inp, cx| inp.focus(window, cx));
        } else if self.renaming_session {
            self.rename_input
                .update(cx, |inp, cx| inp.focus(window, cx));
        } else if self.prompt.history_popup_open {
            self.prompt
                .history_search_input
                .update(cx, |inp, cx| inp.focus(window, cx));
        } else if self.has_blocking_modal_overlay() {
            self.root_focus_handle.focus(window, cx);
        } else {
            self.focus_after_overlay(window, cx);
        }
        // GPUI does not automatically schedule a redraw when focus is moved from an
        // `on_focus_lost` listener, so defer a refresh so the dispatch tree updates immediately.
        window.defer(cx, |window, _| window.refresh());
    }


    pub(crate) fn toggle_manual_skill(&mut self, path_str: String, cx: &mut Context<Self>) {
        if let Some(pos) = self.overlays.manual_skills.iter().position(|p| p == &path_str) {
            self.overlays.manual_skills.remove(pos);
        } else {
            self.overlays.manual_skills.push(path_str);
        }
        if let Some(s) = self
            .sessions
            .iter_mut()
            .find(|s| s.id == self.active_session_id)
        {
            s.manual_skills = self.overlays.manual_skills.clone();
            let _ = self.store.update_session_skills(&s.id, &self.overlays.manual_skills);
        }
        cx.notify();
    }


    pub(crate) fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.layout.sidebar_open = !self.layout.sidebar_open;
        self.persist_session_layout();
        cx.notify();
    }


    pub(crate) fn reload_sessions_sorted(&mut self) {
        self.sessions = self.store.list_sessions().unwrap_or_default();
        sort_sessions_vec(
            &mut self.sessions,
            self.session_sort_by,
            self.session_sort_asc,
        );
    }


    pub(crate) fn toggle_session_sort(&mut self, field: SessionSortBy, cx: &mut Context<Self>) {
        if self.session_sort_by == field {
            self.session_sort_asc = !self.session_sort_asc;
        } else {
            self.session_sort_by = field;
            self.session_sort_asc = match field {
                SessionSortBy::Name => true,
                SessionSortBy::Recent => false,
                SessionSortBy::Manual => true,
            };
        }
        self.config.ui.session_sort = self.session_sort_by.as_config_str().to_string();
        self.config.ui.session_sort_asc = self.session_sort_asc;
        sort_sessions_vec(
            &mut self.sessions,
            self.session_sort_by,
            self.session_sort_asc,
        );
        self.persist_config();
        let dir = if self.session_sort_asc { "ascending" } else { "descending" };
        let label = match self.session_sort_by {
            SessionSortBy::Recent => format!("Sessions sorted by Last Accessed ({dir})"),
            SessionSortBy::Name => format!("Sessions sorted by Name ({dir})"),
            SessionSortBy::Manual => "Sessions sorted manually".to_string(),
        };
        self.status_text = SharedString::from(label);
        cx.notify();
    }


    pub(crate) fn select_session(&mut self, session_id: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.llm.busy || session_id == self.active_session_id {
            return;
        }
        if let Some(sess) = self.sessions.iter().find(|s| s.id == session_id).cloned() {
            self.cleanup_active_mode_before_session_switch(window, cx);
            self.renaming_session = false;
            self.results.turn_actions_popover = None;
            self.active_session_id = sess.id.clone();
            if let Ok(ts) = self.store.touch_session_accessed(&sess.id) {
                if let Some(s) = self.sessions.iter_mut().find(|s| s.id == sess.id) {
                    s.last_accessed_at = ts;
                }
                sort_sessions_vec(
                    &mut self.sessions,
                    self.session_sort_by,
                    self.session_sort_asc,
                );
            }
            self.turns = self.store.list_turns(&sess.id).unwrap_or_default();
            let prev_provider_id = self.llm.active_provider_id.clone();
            if !sess.provider_id.is_empty()
                && self.config.providers.find_by_id(&sess.provider_id).is_some()
            {
                self.llm.active_provider_id = sess.provider_id.clone();
            } else if let Some(found) = self.config.providers.llm.iter().find(|p| {
                p.base_url
                    .trim_end_matches('/')
                    .eq_ignore_ascii_case(sess.api_base.trim_end_matches('/'))
            }) {
                self.llm.active_provider_id = found.id.clone();
            } else {
                self.llm.active_provider_id = self.config.providers.default_llm_id.clone();
            }
            self.llm.session_provider_models = sess.provider_models.clone();
            if !sess.model.is_empty() {
                self.llm.selected_model = sess.model.clone();
                if !self.llm.active_provider_id.is_empty() {
                    self.llm.session_provider_models
                        .entry(self.llm.active_provider_id.clone())
                        .or_insert_with(|| sess.model.clone());
                }
            } else if let Some(saved) = self.llm.session_provider_models.get(&self.llm.active_provider_id) {
                self.llm.selected_model = saved.clone();
            } else {
                self.llm.selected_model.clear();
            }
            if self.llm.active_provider_id != prev_provider_id {
                self.llm.models.clear();
                self.refresh_models(cx);
            }
            self.overlays.active_picker = None;
            self.llm.param_selects_dirty = true;
            if !sess.api_base.is_empty() && sess.api_base != self.llm.api_base {
                self.llm.api_base = sess.api_base.clone();
                self.llm.api_input.update(cx, |inp, cx| {
                    inp.set_value(sess.api_base.clone(), window, cx);
                });
            }
            self.llm.session_thinking_pref = sess.thinking;
            self.llm.reasoning_effort = sess.reasoning_effort;
            self.sync_thinking_to_active_model();
            self.probe_active_model_thinking_async(cx);
            self.llm.online_enabled = sess.online;
            self.results.images_enabled = sess.images;
            self.comfy.diffusion_enabled = sess.comfy_enabled;
            self.sync_session_skills_and_comfy_state(&sess);
            self.apply_model_profile_for_active_model();
            self.apply_session_layout(&sess);
            self.workspace.dir = sess
                .workspace_dir
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(PathBuf::from);
            self.workspace.mode = if sess.workspace_mode.eq_ignore_ascii_case("yolo") {
                WorkspaceMode::Yolo
            } else {
                WorkspaceMode::Approval
            };
            self.workspace.active_doc = sess.workspace_active_doc.clone();
            self.workspace.discussed_doc_return = None;
            self.workspace.pinned_context = sess.pinned_context.clone();
            self.workspace.disk_conflict_file = None;
            self.workspace.dir_input.update(cx, |inp, cx| {
                inp.set_value(sess.workspace_dir.clone().unwrap_or_default(), window, cx);
            });
            self.workspace.panel_open = false;
            self.prompt.triage_open = false;
            self.prompt.preflight_open = false;
            self.prompt.preflight_report = None;
            if let Ok(mut sc) = self.prompt.spell_checker.lock() {
                sc.clear_session_ignores();
            }
            self.clear_pending_ws_approvals();
            self.workspace.editing_file = None;
            if self.workspace.dir.is_none() {
                self.ensure_session_workspace_dir(Some(window), cx);
            } else {
                self.refresh_workspace_files();
                self.refresh_pinned_context_cache();
                self.trigger_workspace_index_sync(cx);
            }
            self.reset_deck_for_session_switch(cx);
            if let Some(rel) = self.workspace.active_doc.clone() {
                self.restore_workspace_doc(&rel, Some(window), cx);
            } else {
                self.clear_doc_panel(false, Some(window), cx);
            }
            self.prompt.editing_turn = None;
            if self.prompt.armed_action.take().is_some() {
                self.sync_prompt_placeholder(window, cx);
            }
            self.prompt.command_palette_open = false;
            self.prompt.command_palette_anchor = None;
            self.results.thinking_overrides.clear();
            self.results.error_details_expanded.clear();
            self.results.render_prompt_expanded.clear();
            self.results.edit_blocks_expanded.clear();
            self.results.pending_validator_repairs.clear();
            self.llm.last_tok_per_sec = None;
            self.llm.last_prompt_tokens = None;
            self.llm.streaming_thinking.clear();
            self.llm.streaming_content.clear();
            self.reload_session_prompt_intelligence();
            self.sync_results_views(Some(window), cx);
            self.results.autoscroll = true;
            self.results.scroll.scroll_to_bottom();
            self.apply_session_workspace_layout_mode(sess.workspace_layout_mode, window, cx);
            self.status_text = SharedString::from(format!("Session: {}", sess.name));
            if self.results.find_bar_open {
                self.recompute_find_matches(cx);
            } else {
                cx.notify();
            }
        }
    }


    pub(crate) fn create_new_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.llm.busy {
            return;
        }
        self.cleanup_active_mode_before_session_switch(window, cx);
        self.renaming_session = false;
        let mut idx = self.sessions.len() + 1;
        let name = loop {
            let cand = format!("Session {idx}");
            if !self
                .sessions
                .iter()
                .any(|s| s.name.eq_ignore_ascii_case(&cand))
            {
                break cand;
            }
            idx += 1;
        };
        if let Ok(rec) = self
            .store
            .create_session(&name, &self.llm.api_base, &self.llm.selected_model)
        {
            let _ = self.store.touch_session_accessed(&rec.id);
            let _ = self.store.update_session_provider(
                &rec.id,
                &self.llm.active_provider_id,
                &self.llm.api_base,
            );
            if !self.llm.active_provider_id.is_empty() && !self.llm.selected_model.trim().is_empty() {
                let _ = self.store.update_session_provider_model(
                    &rec.id,
                    &self.llm.active_provider_id,
                    &self.llm.selected_model,
                );
            }
            self.reload_sessions_sorted();
            self.active_session_id = rec.id.clone();
            self.llm.session_provider_models.clear();
            if !self.llm.active_provider_id.is_empty() && !self.llm.selected_model.trim().is_empty() {
                self.llm.session_provider_models
                    .insert(self.llm.active_provider_id.clone(), self.llm.selected_model.clone());
            }
            self.turns.clear();
            self.llm.session_thinking_pref = rec.thinking;
            self.llm.reasoning_effort = rec.reasoning_effort;
            self.sync_thinking_to_active_model();
            self.probe_active_model_thinking_async(cx);
            self.llm.online_enabled = rec.online;
            self.results.images_enabled = rec.images;
            self.comfy.diffusion_enabled = rec.comfy_enabled;
            self.sync_session_skills_and_comfy_state(&rec);
            self.apply_model_profile_for_active_model();
            self.apply_session_layout(&rec);
            self.workspace.dir = None;
            self.workspace.files.clear();
            self.workspace.pinned_context.clear();
            self.workspace.pinned_resolved.clear();
            self.workspace.file_stamps.clear();
            self.workspace.disk_conflict_file = None;
            self.workspace.dir_input.update(cx, |inp, cx| {
                inp.set_value("", window, cx);
            });
            self.workspace.panel_open = false;
            self.prompt.triage_open = false;
            self.prompt.preflight_open = false;
            self.prompt.preflight_report = None;
            if let Ok(mut sc) = self.prompt.spell_checker.lock() {
                sc.clear_session_ignores();
            }
            self.clear_pending_ws_approvals();
            self.workspace.editing_file = None;
            self.ensure_session_workspace_dir(Some(window), cx);
            self.clear_doc_panel(true, Some(window), cx);
            self.reset_deck_for_session_switch(cx);
            self.prompt.editing_turn = None;
            if self.prompt.armed_action.take().is_some() {
                self.sync_prompt_placeholder(window, cx);
            }
            self.prompt.command_palette_open = false;
            self.prompt.command_palette_anchor = None;
            self.results.thinking_overrides.clear();
            self.results.error_details_expanded.clear();
            self.results.render_prompt_expanded.clear();
            self.results.edit_blocks_expanded.clear();
            self.results.pending_validator_repairs.clear();
            self.llm.last_tok_per_sec = None;
            self.llm.last_prompt_tokens = None;
            self.llm.streaming_thinking.clear();
            self.llm.streaming_content.clear();
            self.reload_session_prompt_intelligence();
            self.sync_results_views(Some(window), cx);
            // Enter inline rename mode immediately so the user can type a name right away;
            // pressing Esc (or Enter on empty) keeps the default `Session <#>`.
            self.layout.sidebar_open = true;
            self.renaming_session = true;
            self.rename_input.update(cx, |inp, cx| {
                inp.set_placeholder(name.clone(), window, cx);
                inp.set_value("", window, cx);
                inp.focus(window, cx);
            });
            self.persist_session_layout();
            self.status_text = SharedString::from(format!(
                "Created '{name}' — type a name and press Enter (or Esc to keep '{name}')"
            ));
            cx.notify();
        }
    }


    pub(crate) fn duplicate_active_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.llm.busy {
            return;
        }
        self.cleanup_active_mode_before_session_switch(window, cx);
        self.renaming_session = false;
        match self.store.duplicate_session(&self.active_session_id) {
            Ok(dup) => {
                let _ = self.store.touch_session_accessed(&dup.id);
                self.reload_sessions_sorted();
                self.active_session_id = dup.id.clone();
                self.turns = self.store.list_turns(&dup.id).unwrap_or_default();
                self.workspace.pinned_context = dup.pinned_context.clone();
                self.clear_pending_ws_approvals();
                self.workspace.editing_file = None;
                self.refresh_pinned_context_cache();
                self.sync_session_skills_and_comfy_state(&dup);
                self.llm.reasoning_effort = dup.reasoning_effort;
                self.apply_model_profile_for_active_model();
                self.apply_session_layout(&dup);
                self.reset_deck_for_session_switch(cx);
                self.prompt.editing_turn = None;
                if self.prompt.armed_action.take().is_some() {
                    self.sync_prompt_placeholder(window, cx);
                }
                self.prompt.command_palette_open = false;
                self.prompt.command_palette_anchor = None;
                self.llm.last_tok_per_sec = None;
                self.llm.last_prompt_tokens = None;
                self.sync_results_views(Some(window), cx);
                self.status_text = SharedString::from(format!("Duplicated as '{}'", dup.name));
                cx.notify();
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Duplicate failed: {err}"));
                cx.notify();
            }
        }
    }

    /// Opens the non-destructive Fork confirmation modal before creating a branched session.
    pub(crate) fn request_fork_session_at_turn_by_id(
        &mut self,
        turn_id: &str,
        seed_prompt: Option<(String, String)>,
        cx: &mut Context<Self>,
    ) {
        if self.llm.busy {
            self.status_text = SharedString::from("Wait for generation to finish before branching");
            cx.notify();
            return;
        }
        let mut entry_num = 0usize;
        for t in &self.turns {
            if t.role == "user" {
                entry_num += 1;
            }
            if t.id == turn_id {
                let display_num = entry_num.max(1);
                let preview: String = if t.kind == TurnKind::ComfyRender || t.model.starts_with("ComfyUI") {
                    format!(
                        "{} image",
                        if t.model.is_empty() { "ComfyUI" } else { t.model.as_str() }
                    )
                } else {
                    let clean = t.content.trim().replace('\n', " ");
                    let chars: Vec<char> = clean.chars().collect();
                    if chars.len() > 72 {
                        format!("{}…", chars[..72].iter().collect::<String>())
                    } else {
                        clean
                    }
                };
                self.overlays.pending_fork_turn =
                    Some((turn_id.to_string(), display_num, preview, seed_prompt));
                cx.notify();
                return;
            }
        }
        self.status_text = SharedString::from("Entry not found in this session");
        cx.notify();
    }

    pub(crate) fn confirm_fork_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((turn_id, _, _, seed_prompt)) = self.overlays.pending_fork_turn.take() else {
            return;
        };
        self.fork_session_at_turn_by_id(&turn_id, window, cx);
        if let Some((seed_text, seed_status)) = seed_prompt {
            self.pull_text_into_prompt(seed_text, seed_status, window, cx);
        }
    }

    /// Primes the docked command header (`/create-image`, `/edit-image`, `/pose-image`, or
    /// `/upscale-image`) from a Results or Timeline turn so the user can review/tweak the prompt
    /// in command mode and press `Ctrl+Enter` to run using the current top-row settings.
    /// Permanently removes orphaned `TurnKind::ComfyRender` turns from SQLite + `self.turns`
    /// after an image is permanently deleted (Flame delete / Empty Trash) or a Kōbō milestone is
    /// deleted, preventing broken/dead render cards from littering Chat Results.
    pub(crate) fn prune_orphaned_comfy_render_turns(
        &mut self,
        target_path: Option<&std::path::Path>,
        cx: &mut Context<Self>,
    ) {
        let target_fname = target_path
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .map(|s| s.to_string());
        let out_root = expand_tilde_path(&self.config.comfyui.output_dir);
        let trash_dir = out_root.join(".trash");

        let mut turn_ids_to_prune: Vec<String> = Vec::new();
        for t in &self.turns {
            let is_comfy_render =
                t.kind == TurnKind::ComfyRender || t.model.starts_with("ComfyUI");
            if !is_comfy_render || t.role != "assistant" {
                continue;
            }
            let paths = jinrai_core::extract_local_file_paths(&t.content);
            if paths.is_empty() {
                continue;
            }
            let all_gone = paths.iter().all(|p| {
                if p.is_file() {
                    return false;
                }
                if let Some(ref fname) = target_fname
                    && p.file_name().and_then(|s| s.to_str()) == Some(fname.as_str())
                {
                    return true;
                }
                // Only prune missing files whose parent directory exists on disk AND that are not
                // currently recoverable in `.trash/` (so trashed items stay restorable!).
                let dir_exists = p.parent().is_some_and(|d| d.is_dir());
                let in_trash = p
                    .file_name()
                    .is_some_and(|f| trash_dir.join(f).is_file());
                dir_exists && !in_trash
            });
            if all_gone {
                turn_ids_to_prune.push(t.id.clone());
            }
        }

        if !turn_ids_to_prune.is_empty() {
            let sid = self.active_session_id.clone();
            for tid in &turn_ids_to_prune {
                let _ = self.store.delete_entry_by_user_turn_id(&sid, tid);
            }
            self.turns.retain(|t| !turn_ids_to_prune.contains(&t.id));
        }
        self.sync_results_views(None, cx);
    }

    pub(crate) fn run_edit_prompt_card_by_turn_id(
        &mut self,
        turn_id: &str,
        open_in_kobo: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(turn_idx) = self.turns.iter().position(|t| t.id == turn_id) else {
            return;
        };
        let turn = self.turns[turn_idx].clone();
        let card = extract_structured_prompt_cards(&turn.content, &self.comfy.workflows)
            .into_iter()
            .last();
        let edit_text = card
            .as_ref()
            .map(|c| c.prompt.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| strip_markdown_to_plain_text(&turn.content).trim().to_string());
        if edit_text.is_empty() {
            self.status_text = SharedString::from("Edit prompt card is empty");
            cx.notify();
            return;
        }
        // Resolve source image(s) from the paired user turn's attached Vision/Edit images first,
        // falling back to staged Edit images or the session Active Image.
        let mut sources: Vec<PathBuf> = Vec::new();
        if turn_idx > 0 && self.turns[turn_idx - 1].role == "user" {
            for raw_p in &self.turns[turn_idx - 1].images {
                let p = PathBuf::from(raw_p);
                if p.is_file() && !sources.contains(&p) {
                    sources.push(p);
                }
            }
        }
        if sources.is_empty() {
            sources = self.all_staged_edit_images();
        }
        if sources.is_empty()
            && let Some(active) = self.resolve_target_active_image()
        {
            sources.push(active);
        }
        let Some(primary) = sources.first().cloned() else {
            self.status_text = SharedString::from(
                "No source image found for this Edit card — set an Active Image in Deck first",
            );
            cx.notify();
            return;
        };
        let extras: Vec<PathBuf> = sources.into_iter().skip(1).take(3).collect();
        if open_in_kobo {
            self.comfy.editing_source_image = Some(primary.clone());
            self.comfy.editing_extra_images = extras;
            self.open_kobo_studio(
                primary,
                KoboTool::Edit,
                card.as_ref().and_then(|c| c.overrides.workflow.clone()),
                None,
                Some(edit_text),
                window,
                cx,
            );
            return;
        }
        if !self.comfy.diffusion_enabled {
            self.status_text = SharedString::from(
                "Enable Diffusion (Ctrl+Shift+G) first to run ComfyUI Image Edit",
            );
            cx.notify();
            return;
        }
        self.edit_images_in_comfy(
            primary,
            extras,
            edit_text,
            card.as_ref().and_then(|c| c.overrides.workflow.clone()),
            None,
            card.as_ref().and_then(|c| c.overrides.batch_count),
            cx,
        );
    }

    pub(crate) fn prime_rerender_from_turn_id(
        &mut self,
        turn_id: &str,
        fallback_prompt: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let turn = self.turns.iter().find(|t| t.id == turn_id).cloned();
        let (explicit_role, _) = turn
            .as_ref()
            .map(|t| Self::parse_comfy_turn_role_and_workflow(&t.model))
            .unwrap_or((None, None));
        let fallback_img = turn.as_ref().and_then(|t| {
            jinrai_core::extract_local_file_paths(&t.content)
                .into_iter()
                .find(|p| p.is_file())
        });
        let first_card = turn
            .as_ref()
            .and_then(|t| {
                extract_structured_prompt_cards(&t.content, &self.comfy.workflows)
                    .into_iter()
                    .next()
            });

        let cmd = match explicit_role {
            Some(WorkflowRole::Pose) => "/pose-image",
            Some(WorkflowRole::Edit) => "/edit-image",
            Some(WorkflowRole::Inpaint) => "/inpaint-image",
            Some(WorkflowRole::Cutout) => "/cutout-image",
            Some(WorkflowRole::Upscale) => "/upscale-image",
            _ => "/create-image",
        };
        if matches!(cmd, "/pose-image" | "/edit-image" | "/upscale-image")
            && let Some(ref img_p) = fallback_img
            && self.resolve_target_active_image().is_none()
        {
            self.set_active_comfy_image(Some(img_p.clone()), cx);
        }
        // Leave optional workflow/aspect/mp/batch/scale slots unset so Re-render inherits the
        // current top-row settings (user can still optionally override any slot before running).
        let mut slots: Vec<(&'static str, String)> = Vec::new();
        if matches!(cmd, "/pose-image" | "/edit-image" | "/upscale-image")
            && let Some(ref img_p) = self.resolve_target_active_image().or(fallback_img)
        {
            slots.push(("image", self.image_slug_for_path(img_p)));
        }
        let body = if cmd == "/upscale-image" {
            String::new()
        } else {
            first_card
                .map(|c| c.prompt)
                .or_else(|| fallback_prompt.map(|s| s.trim().to_string()))
                .unwrap_or_default()
        };
        if cmd != "/upscale-image" && body.trim().is_empty() {
            return;
        }
        let focus_body = cmd != "/upscale-image";
        self.prime_command_mode(cmd, &slots, body, focus_body, window, cx);
    }

    pub(crate) fn fork_session_at_turn_by_id(
        &mut self,
        turn_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.llm.busy {
            self.status_text = SharedString::from("Wait for generation to finish before branching");
            cx.notify();
            return;
        }
        match self
            .store
            .fork_session_at_turn(&self.active_session_id, turn_id)
        {
            Ok(branch) => {
                let bname = branch.name.clone();
                self.reload_sessions_sorted();
                self.select_session(branch.id, window, cx);
                self.prompt.input.update(cx, |ed, cx| {
                    ed.set_value("", window, cx);
                    ed.focus(window, cx);
                });
                self.status_text = SharedString::from(format!("Branched into '{bname}'"));
                cx.notify();
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Branch failed: {err}"));
                cx.notify();
            }
        }
    }


    pub(crate) fn request_delete_active_session(&mut self, cx: &mut Context<Self>) {
        if self.llm.busy {
            self.status_text = SharedString::from("Wait for generation to finish before deleting session");
            cx.notify();
            return;
        }
        let sid = self.active_session_id.clone();
        let name = self.active_session_name();
        let count = self.turns.len();
        self.overlays.pending_delete_session = Some((sid, name, count));
        cx.notify();
    }


    pub(crate) fn confirm_delete_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlays.pending_delete_session.take().is_none() {
            return;
        }
        self.delete_active_session(window, cx);
    }


    pub(crate) fn delete_active_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.llm.busy {
            return;
        }
        self.cleanup_active_mode_before_session_switch(window, cx);
        self.renaming_session = false;
        let old_name = self.active_session_name();
        let _ = self.store.delete_session(&self.active_session_id);
        let fallback = self
            .store
            .ensure_default_session()
            .expect("failed to ensure fallback session");
        self.sessions = self
            .store
            .list_sessions()
            .unwrap_or_else(|_| vec![fallback.clone()]);
        sort_sessions_vec(
            &mut self.sessions,
            self.session_sort_by,
            self.session_sort_asc,
        );
        let next = self.sessions.first().cloned().unwrap_or(fallback);
        let _ = self.store.touch_session_accessed(&next.id);
        self.active_session_id = next.id.clone();
        self.turns = self.store.list_turns(&next.id).unwrap_or_default();
        self.workspace.pinned_context = next.pinned_context.clone();
        self.workspace.disk_conflict_file = None;
        self.refresh_pinned_context_cache();
        self.llm.session_thinking_pref = next.thinking;
        self.llm.reasoning_effort = next.reasoning_effort;
        self.sync_thinking_to_active_model();
        self.llm.online_enabled = next.online;
        self.results.images_enabled = next.images;
        self.comfy.diffusion_enabled = next.comfy_enabled;
        self.sync_session_skills_and_comfy_state(&next);
        if !next.model.is_empty() {
            self.llm.selected_model = next.model.clone();
        }
        self.apply_model_profile_for_active_model();
        self.probe_active_model_thinking_async(cx);
        self.apply_session_layout(&next);
        self.workspace.dir = next
            .workspace_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        self.workspace.mode = if next.workspace_mode.eq_ignore_ascii_case("yolo") {
            WorkspaceMode::Yolo
        } else {
            WorkspaceMode::Approval
        };
        self.workspace.active_doc = next.workspace_active_doc.clone();
        self.workspace.discussed_doc_return = None;
        self.workspace.dir_input.update(cx, |inp, cx| {
            inp.set_value(next.workspace_dir.clone().unwrap_or_default(), window, cx);
        });
        self.clear_pending_ws_approvals();
        self.workspace.editing_file = None;
        if self.workspace.dir.is_none() {
            self.ensure_session_workspace_dir(Some(window), cx);
        } else {
            self.refresh_workspace_files();
        }
        self.reset_deck_for_session_switch(cx);
        if let Some(rel) = self.workspace.active_doc.clone() {
            self.restore_workspace_doc(&rel, Some(window), cx);
        } else {
            self.clear_doc_panel(false, Some(window), cx);
        }
        self.prompt.editing_turn = None;
        if self.prompt.armed_action.take().is_some() {
            self.sync_prompt_placeholder(window, cx);
        }
        self.prompt.command_palette_open = false;
        self.prompt.command_palette_anchor = None;
        self.llm.last_tok_per_sec = None;
        self.llm.last_prompt_tokens = None;
        if !next.api_base.is_empty() && next.api_base != self.llm.api_base {
            self.llm.api_base = next.api_base.clone();
            self.llm.api_input.update(cx, |inp, cx| {
                inp.set_value(next.api_base.clone(), window, cx);
            });
        }
        self.reload_session_prompt_intelligence();
        self.sync_results_views(Some(window), cx);
        self.status_text = SharedString::from(format!("Deleted '{old_name}'"));
        cx.notify();
    }


    pub(crate) fn move_active_session(&mut self, delta: i32, cx: &mut Context<Self>) {
        if self.llm.busy {
            return;
        }
        if let Ok(true) = self.store.move_session(&self.active_session_id, delta) {
            self.session_sort_by = SessionSortBy::Manual;
            self.config.ui.session_sort = "manual".to_string();
            self.persist_config();
            self.reload_sessions_sorted();
            self.status_text = SharedString::from(format!(
                "Moved '{}' {}",
                self.active_session_name(),
                if delta < 0 { "up" } else { "down" }
            ));
            cx.notify();
        }
    }


    pub(crate) fn start_rename_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.llm.busy {
            return;
        }
        let cur = self.active_session_name();
        self.renaming_session = true;
        self.layout.sidebar_open = true;
        self.rename_input.update(cx, |inp, cx| {
            inp.set_placeholder("New session name…", window, cx);
            inp.set_value(cur, window, cx);
            inp.focus(window, cx);
        });
        self.persist_session_layout();
        cx.notify();
    }


    pub(crate) fn commit_rename_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let new_name = self.rename_input.read(cx).value().trim().to_string();
        if new_name.is_empty() {
            self.renaming_session = false;
            self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
            cx.notify();
            return;
        }
        let old_name = self.active_session_name();
        match self
            .store
            .rename_session(&self.active_session_id, &new_name)
        {
            Ok(()) => {
                let out_dir = self.config.comfyui.output_dir.clone();
                if let Ok(Some((old_dir, new_dir, old_slug, new_slug))) =
                    rename_session_image_folder(&out_dir, &old_name, &new_name)
                {
                    let _ = self.store.rename_deck_stars_prefix(&old_slug, &new_slug);
                    self.deck.stars = self.store.list_deck_stars().unwrap_or_default();
                    let _ = self.store.rewrite_session_turn_paths(
                        &self.active_session_id,
                        &old_dir,
                        &new_dir,
                    );
                    self.turns = self
                        .store
                        .list_turns(&self.active_session_id)
                        .unwrap_or_default();
                    let remap_path = |slot: &mut Option<PathBuf>| {
                        if let Some(p) = slot.as_ref()
                            && let Ok(rel) = p.strip_prefix(&old_dir)
                        {
                            *slot = Some(new_dir.join(rel));
                        }
                    };
                    remap_path(&mut self.deck.compare_a);
                    remap_path(&mut self.deck.compare_b);
                    self.sync_results_views(Some(window), cx);
                }
                if let Some(cur_ws) = self.workspace.dir.clone() {
                    let ws_root = self.resolved_workspaces_root();
                    if let Ok(Some(new_ws)) =
                        rename_session_workspace_folder(&ws_root, &cur_ws, &old_name, &new_name)
                    {
                        let new_ws_str = new_ws.to_string_lossy().to_string();
                        self.workspace.dir = Some(new_ws);
                        self.workspace.dir_input.update(cx, |inp, cx| {
                            inp.set_value(new_ws_str.clone(), window, cx);
                        });
                        let _ = self.store.update_session_workspace(
                            &self.active_session_id,
                            Some(&new_ws_str),
                            self.layout.doc_col_open,
                            self.workspace.active_doc.as_deref(),
                        );
                        self.refresh_workspace_files();
                        self.trigger_workspace_index_sync(cx);
                    }
                }
                self.reload_sessions_sorted();
                self.refresh_deck_items_async(cx);
                self.renaming_session = false;
                self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                self.status_text = SharedString::from(format!("Renamed session to '{new_name}'"));
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Rename failed: {err}"));
            }
        }
        cx.notify();
    }


    pub(crate) fn format_streaming_thinking_banner(&self) -> String {
        const FRAMES: &[&str] = &["|", "/", "-", "\\"];
        if let Some(done_dur) = self.llm.thinking_finished_elapsed {
            return format!("> *Thought for {}s*\n\n", done_dur.as_secs());
        }
        let secs = self
            .llm.thinking_started_at
            .map(|t| t.elapsed().as_secs())
            .unwrap_or(0);
        let frame = FRAMES[self.llm.thinking_tick % FRAMES.len()];
        if let Some(ref warn) = self.llm.stream_guard_warning {
            format!("> `[{frame}]` *Thinking — {secs}s • ⚠ {warn}*\n\n")
        } else {
            format!("> `[{frame}]` *Thinking — {secs}s*\n\n")
        }
    }


    pub(crate) fn format_live_streaming_assistant(&self, mlabel: &str) -> String {
        const FRAMES: &[&str] = &["|", "/", "-", "\\"];
        let frame = FRAMES[self.llm.thinking_tick % FRAMES.len()];
        let secs = self
            .llm
            .thinking_finished_elapsed
            .or_else(|| self.llm.thinking_started_at.map(|t| t.elapsed()))
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mut out = format!("`[{mlabel}]` *(streaming…)*\n\n");
        let (clean_content, inline_think) =
            extract_inline_think_blocks(&self.llm.streaming_content);
        let combined_think = match (
            self.llm.streaming_thinking.trim(),
            inline_think.trim(),
        ) {
            ("", "") => String::new(),
            (a, "") => a.to_string(),
            ("", b) => b.to_string(),
            (a, b) if a == b || a.contains(b) => a.to_string(),
            (a, b) => format!("{a}\n\n{b}"),
        };
        if !combined_think.is_empty()
            || (self.llm.thinking_enabled && clean_content.trim().is_empty())
        {
            if self.results.brief_mode || combined_think.is_empty() {
                out.push_str(&self.format_streaming_thinking_banner());
            } else if clean_content.trim().is_empty() {
                out.push_str(&format!("> `[{frame}]` **Thinking** *({secs}s)*: "));
                out.push_str(&combined_think.replace('\n', "\n> "));
                out.push_str("\n\n");
            } else {
                out.push_str(&format!("> **Thinking** *({secs}s)*: "));
                out.push_str(&combined_think.replace('\n', "\n> "));
                out.push_str("\n\n");
            }
        } else if clean_content.trim().is_empty() {
            // Non-thinking models (or Thinking OFF): ALWAYS show an animated waiting spinner +
            // elapsed timer in Results until the first response token arrives so the user gets
            // immediate visual confirmation that the prompt went through!
            out.push_str(&format!(
                "> `[{frame}]` *Waiting for {mlabel} — {secs}s…*\n\n"
            ));
        }
        out.push_str(&format_streaming_markdown_for_display(&clean_content));
        out
    }

    fn transcript_static_prefix_signature(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.active_session_id.hash(&mut h);
        self.turns.len().hash(&mut h);
        for t in &self.turns {
            t.id.hash(&mut h);
            t.content.len().hash(&mut h);
            t.thinking.len().hash(&mut h);
        }
        self.results.brief_mode.hash(&mut h);
        self.results.thinking_overrides.len().hash(&mut h);
        for (k, v) in &self.results.thinking_overrides {
            k.hash(&mut h);
            v.hash(&mut h);
        }
        self.results.error_details_expanded.len().hash(&mut h);
        self.results.render_prompt_expanded.len().hash(&mut h);
        self.results.edit_blocks_expanded.len().hash(&mut h);
        self.results.pending_validator_repairs.len().hash(&mut h);
        self.comfy.active_prompt.hash(&mut h);
        self.comfy.active_image.hash(&mut h);
        self.comfy.diffusion_enabled.hash(&mut h);
        self.deck.items.len().hash(&mut h);
        self.deck.trash_count.hash(&mut h);
        self.comfy.progress.as_ref().map(|p| (&p.workflow, &p.stage, p.step, p.max_steps)).hash(&mut h);
        self.comfy.queue.len().hash(&mut h);
        self.comfy.queue_paused.hash(&mut h);
        self.workspace.files.len().hash(&mut h);
        self.llm.selected_model.hash(&mut h);
        self.prompt.in_place_streaming_turn_id.hash(&mut h);
        h.finish()
    }

    /// Cached transcript builder: when streaming a new assistant reply at the end of the session,
    /// reuses the formatted prefix for turns `0..N-1` in O(1) and only formats the live tail!
    pub(crate) fn build_transcript_markdown_cached(&mut self) -> String {
        let can_use_prefix = !self.turns.is_empty()
            && self.prompt.in_place_streaming_turn_id.is_none()
            && self.comfy.progress.is_none();
        if !can_use_prefix {
            return self.build_transcript_markdown();
        }
        let sig = self.transcript_static_prefix_signature();
        let prefix = if sig == self.results.cached_static_prefix_sig
            && !self.results.cached_static_prefix_md.is_empty()
        {
            self.results.cached_static_prefix_md.clone()
        } else {
            let built = self.build_transcript_static_prefix();
            self.results.cached_static_prefix_sig = sig;
            self.results.cached_static_prefix_md = built.clone();
            built
        };
        let mut md = prefix;
        if self.llm.busy
            && !self.llm.compacting
            && (self.llm.thinking_started_at.is_some()
                || self.llm.thinking_enabled
                || !self.llm.streaming_thinking.is_empty()
                || !self.llm.streaming_content.is_empty())
        {
            let mlabel = if self.llm.selected_model.is_empty() {
                "assistant"
            } else {
                self.llm.selected_model.as_str()
            };
            md.push_str(&self.format_live_streaming_assistant(mlabel));
            md.push('\n');
        }
        md
    }

    fn build_transcript_static_prefix(&self) -> String {
        // Temporarily build turns `0..N` without the live streaming assistant tail.
        self.build_transcript_markdown_inner(false)
    }

    pub(crate) fn build_transcript_markdown(&self) -> String {
        self.build_transcript_markdown_inner(true)
    }

    fn build_transcript_markdown_inner(&self, include_live_tail: bool) -> String {
        if self.turns.is_empty()
            && !self.llm.busy
            && self.llm.streaming_content.is_empty()
            && self.llm.streaming_thinking.is_empty()
        {
            let active_prov = self.active_llm_provider();
            let cfg_display = display_config_subpath("config.toml");
            let db_display = display_data_subpath("jinrai.db");
            let quick_hints = sc_hint(
                "- **Quick Start:** Press **`Ctrl+Enter`** to send • Type **`/`** for commands (`/new-file`, `/scaffold`, `/render-image-prompt`, `/draft-image-edit`, `/search-web`, `/guide`)\n- **Providers & Privacy:** Local/LAN servers work immediately; for cloud APIs toggle **Global `Online`** ON (top-left) and open **Providers (`Alt+A`)** (with per-provider **Timeout**)\n- **Docs, Images & Help:** Workspace **`Alt+W`** • ComfyUI **`Alt+G`** • Offline Dictionary **`Alt+L`** • Interactive Guides **`F1`** • Shortcuts **`Ctrl+/`**",
            );
            return format!(
                "*迅雷 (Jinrai) — Fast, private, local-first native Rust + GPUI workstation.*\n\n- **Provider:** {} (`{}`) • **Model:** `{}`\n- **Config:** `{cfg_display}` • **Sessions:** `{db_display}`\n{quick_hints}\n",
                active_prov.name,
                active_prov.base_url,
                if self.llm.selected_model.is_empty() {
                    "(none selected)"
                } else {
                    &self.llm.selected_model
                }
            );
        }

        let mut md = String::new();
        let streaming_in_place_id = self.prompt.in_place_streaming_turn_id.as_deref();
        let mut idx = 0usize;
        while idx < self.turns.len() {
            let t = &self.turns[idx];
            if t.role == "user" {
                let is_streaming_here = self.llm.busy && streaming_in_place_id == Some(t.id.as_str());
                if is_streaming_here {
                    md.push_str("`[prompt]` · *reprocessing in place…*\n\n");
                } else {
                    let ts_seg = {
                        let ts = format_local_iso_minute(&t.created_at);
                        if ts.is_empty() {
                            String::new()
                        } else {
                            format!(" · *{ts}*")
                        }
                    };
                    let direct_comfy_arg = parse_slash_command(t.content.trim())
                        .filter(|(spec, arg)| spec.cmd == "/create-image" && !arg.trim().is_empty())
                        .map(|(_, arg)| arg);
                    if let Some(comfy_arg) = direct_comfy_arg {
                        let is_active_comfy = self
                            .comfy
                            .active_prompt
                            .as_deref()
                            .is_some_and(|ap| ap.trim() == comfy_arg.trim());
                        let active_badge = if is_active_comfy {
                            "**● Active** *(in LLM context)*".to_string()
                        } else {
                            format!("[● Set Directive](jinrai://set-active-prompt/{})", t.id)
                        };
                        md.push_str(&format!(
                            "`[prompt]`{ts_seg} · {active_badge} · [✎ Edit](jinrai://edit-turn/{}) · [🔥 Delete](jinrai://delete-turn/{})\n\n",
                            t.id, t.id
                        ));
                    } else {
                        md.push_str(&format!(
                            "`[prompt]`{ts_seg} · [✎ Edit](jinrai://edit-turn/{}) · [🔥 Delete](jinrai://delete-turn/{})\n\n",
                            t.id, t.id
                        ));
                    }
                }
                if !self.workspace.files.is_empty() {
                    md.push_str(&linkify_workspace_doc_refs(&t.content, &self.workspace.files));
                } else {
                    md.push_str(&t.content);
                }
                if !t.images.is_empty() {
                    md.push_str("\n\n");
                    for img_p in &t.images {
                        let p = std::path::Path::new(img_p);
                        let fname = p
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("image");
                        let uri = path_to_file_uri(p);
                        md.push_str(&format!("[![{fname}]({uri})]({uri}) "));
                    }
                }
                md.push_str("\n\n");

                if is_streaming_here {
                    let mlabel = if self.llm.selected_model.is_empty() {
                        "assistant"
                    } else {
                        self.llm.selected_model.as_str()
                    };
                    md.push_str(&self.format_live_streaming_assistant(mlabel));
                    md.push_str("\n\n---\n\n");
                    // Skip the old paired assistant/error reply while streaming its replacement in place
                    if idx + 1 < self.turns.len()
                        && matches!(self.turns[idx + 1].role.as_str(), "assistant" | "error")
                    {
                        idx += 2;
                        continue;
                    }
                } else {
                    md.push_str("---\n\n");
                }
            } else if t.role == "error" {
                let is_comfy_err = t.model.starts_with("ComfyUI");
                let domain = if is_comfy_err {
                    ErrorDomain::ComfyUi
                } else {
                    ErrorDomain::Llm
                };
                let diag = diagnose_error(domain, &t.content);
                let mlabel = if t.model.is_empty() {
                    if is_comfy_err { "ComfyUI" } else { "provider" }
                } else {
                    t.model.as_str()
                };
                let prev_user_id = if idx > 0 && self.turns[idx - 1].role == "user" {
                    Some(self.turns[idx - 1].id.as_str())
                } else {
                    None
                };

                let mut actions: Vec<String> = Vec::new();
                if let Some(uid) = prev_user_id {
                    let retry_lbl = if is_comfy_err {
                        "↻ Retry Render"
                    } else {
                        "↻ Retry"
                    };
                    actions.push(format!("[{retry_lbl}](jinrai://retry-turn/{uid})"));
                    if is_comfy_err && diag.category == ErrorCategory::OutOfVram {
                        actions.push(format!("[↻ Retry at 1mp](jinrai://retry-comfy-1mp/{uid})"));
                    }
                    if !is_comfy_err && diag.category == ErrorCategory::StreamGuard {
                        actions.push(format!(
                            "[↻ Retry (Thinking OFF)](jinrai://retry-no-think/{uid})"
                        ));
                        actions.push(format!("[↻ Retry (Rep 1.0)](jinrai://retry-rep-1/{uid})"));
                    }
                    if !is_comfy_err
                        && !self.active_llm_provider().is_local()
                        && self.config.providers.llm.iter().any(|p| p.is_local())
                        && matches!(
                            diag.category,
                            ErrorCategory::RateLimited
                                | ErrorCategory::QuotaExhausted
                                | ErrorCategory::ModelUnavailable
                                | ErrorCategory::ColdStartTimeout
                                | ErrorCategory::HostUnreachable
                                | ErrorCategory::AuthRejected
                                | ErrorCategory::GlobalOnlineLocked
                        )
                    {
                        actions.push(format!("[⇄ Retry on Local](jinrai://retry-local/{uid})"));
                    }
                }
                if diag.category == ErrorCategory::GlobalOnlineLocked
                    && !self.config.providers.global_online
                {
                    actions.push("[⚡ Unlock Online](jinrai://unlock-online)".to_string());
                }
                if matches!(
                    diag.category,
                    ErrorCategory::AuthRejected
                        | ErrorCategory::HostUnreachable
                        | ErrorCategory::MissingAssetOrNode
                ) {
                    if is_comfy_err {
                        actions.push("[⚙ Comfy Settings](jinrai://open-providers/comfy)".to_string());
                    } else {
                        actions.push("[⚙ Open Providers](jinrai://open-providers/llm)".to_string());
                    }
                }
                if let Some(uid) = prev_user_id {
                    actions.push(format!("[✕ Dismiss](jinrai://dismiss-err/{uid})"));
                }

                let standalone_err_ts = if prev_user_id.is_none() {
                    let ts = format_local_iso_minute(&t.created_at);
                    if ts.is_empty() {
                        String::new()
                    } else {
                        format!(" · *{ts}*")
                    }
                } else {
                    String::new()
                };
                if actions.is_empty() {
                    md.push_str(&format!("`[{mlabel}]`{standalone_err_ts} · *unavailable*\n\n"));
                } else {
                    md.push_str(&format!(
                        "`[{mlabel}]`{standalone_err_ts} · *unavailable* · {}\n\n",
                        actions.join(" · ")
                    ));
                }
                md.push_str(&format!(
                    "> **{}** — {} *(not included in context)*\n",
                    diag.headline, diag.hint
                ));
                if !diag.raw_details.is_empty() {
                    if self.results.error_details_expanded.contains(&t.id) {
                        md.push_str(&format!(
                            "> [- Hide technical details](jinrai://toggle-err-details/{})\n>\n> `{}`\n\n---\n\n",
                            t.id,
                            diag.raw_details.replace('\n', " ")
                        ));
                    } else {
                        md.push_str(&format!(
                            "> [+ Technical details](jinrai://toggle-err-details/{})\n\n---\n\n",
                            t.id
                        ));
                    }
                } else {
                    md.push_str("\n---\n\n");
                }
            } else {
                let mlabel = if t.model.is_empty() {
                    "assistant"
                } else {
                    t.model.as_str()
                };
                let has_md_table = t.content.contains('|')
                    && !extract_markdown_tables_as_csv(&t.content).is_empty();
                let is_comfy_render =
                    t.kind == TurnKind::ComfyRender || mlabel.starts_with("ComfyUI");
                // Hide ComfyUI render cards whose session output image(s) were moved to Deck Trash
                // or deleted on disk (so Trash/deleted Kōbō milestones never litter Chat Results;
                // restoring from Trash makes the file reappear automatically!).
                if is_comfy_render {
                    let out_root = expand_tilde_path(&self.config.comfyui.output_dir);
                    let render_paths = jinrai_core::extract_local_file_paths(&t.content);
                    if !render_paths.is_empty()
                        && render_paths
                            .iter()
                            .all(|p| p.starts_with(&out_root) && !p.is_file())
                    {
                        idx += 1;
                        continue;
                    }
                }
                let rendered_img_prompt = if is_comfy_render {
                    split_rendered_image_prompt(mlabel, &t.content)
                } else {
                    None
                };
                let is_spark_turn = t.kind == TurnKind::Spark;
                let has_prompt_card = rendered_img_prompt.is_none()
                    && !is_spark_turn
                    && !extract_prompt_cards(&t.content).is_empty();
                let mood_frames = if t.kind == TurnKind::Mood {
                    extract_mood_frames(&t.content)
                } else {
                    Vec::new()
                };
                let diverge_cards =
                    if matches!(t.kind, TurnKind::Diverge | TurnKind::DivergeVisual) {
                        extract_diverge_cards(&t.content)
                    } else {
                        Vec::new()
                    };
                let pending_repair = self.results.pending_validator_repairs.get(&t.id);
                let mut actions: Vec<String> = Vec::new();
                if is_spark_turn {
                    let cat_slug = mlabel
                        .strip_prefix("Spark (")
                        .and_then(|s| s.strip_suffix(')'))
                        .unwrap_or("all");
                    actions.push(format!("[↻ Roll Again](jinrai://spark-reroll/{cat_slug})"));
                    actions.push(format!("[↑ Yank](jinrai://spark-pull/{})", t.id));
                    if self.workspace.dir.is_some() {
                        actions.push(format!("[+ Board](jinrai://board-add-turn/{})", t.id));
                    }
                }
                if mood_frames.len() >= 2 && self.comfy.diffusion_enabled {
                    actions.push(format!(
                        "[🎨 Render All {}](jinrai://mood-render-all/{})",
                        mood_frames.len(),
                        t.id
                    ));
                }
                if has_md_table {
                    actions.push(format!("[⧉ Copy CSV](jinrai://copy-csv/{})", t.id));
                    if self.workspace.dir.is_some() {
                        actions.push(format!("[↓ Save .csv](jinrai://save-csv/{})", t.id));
                    }
                }
                if has_prompt_card && mood_frames.len() < 2 {
                    if t.kind == TurnKind::EditPrompt {
                        actions.push(format!("[✎ Run Edit](jinrai://run-edit-card/{})", t.id));
                        actions.push(format!("[✦ Open in Kōbō](jinrai://kobo-edit-card/{})", t.id));
                        actions.push(format!("[↑ Yank](jinrai://pull-card/{})", t.id));
                        actions.push(format!("[⧉ Copy](jinrai://copy-card/{})", t.id));
                    } else {
                        let card_prompt = extract_prompt_cards(&t.content).into_iter().last();
                        let is_active_card = card_prompt
                            .as_deref()
                            .zip(self.comfy.active_prompt.as_deref())
                            .is_some_and(|(a, b)| a.trim() == b.trim());
                        if is_active_card {
                            actions.push("**● Active**".to_string());
                        } else if self.comfy.diffusion_enabled || t.kind == TurnKind::DrawPrompt {
                            actions.push(format!("[● Set Directive](jinrai://set-active-prompt/{})", t.id));
                        }
                        if self.comfy.diffusion_enabled || t.kind == TurnKind::DrawPrompt {
                            actions.push(format!("[◈ Render](jinrai://render-card/{})", t.id));
                        }
                        actions.push(format!("[↑ Yank](jinrai://pull-card/{})", t.id));
                        actions.push(format!("[⧉ Copy](jinrai://copy-card/{})", t.id));
                    }
                }
                if pending_repair.is_some() {
                    actions.push(format!("[↻ Retry Repair](jinrai://retry-repair/{})", t.id));
                }
                if !is_spark_turn {
                    actions.push(format!("[⑂ Fork](jinrai://fork-turn/{})", t.id));
                }
                let is_standalone_turn = idx == 0 || self.turns[idx - 1].role != "user";
                if t.kind == TurnKind::ComfyRender || is_standalone_turn {
                    actions.push(format!("[🔥 Delete](jinrai://delete-turn/{})", t.id));
                }
                if is_comfy_render {
                    let is_active_render = rendered_img_prompt.is_some_and(|(_, p)| {
                        self.comfy
                            .active_prompt
                            .as_deref()
                            .is_some_and(|ap| ap.trim() == p.trim())
                    });
                    if is_active_render {
                        actions.push("*(in Chat context as Active Directive)*".to_string());
                    } else {
                        actions.push("*(excluded from LLM context)*".to_string());
                    }
                }
                let standalone_ts = if is_standalone_turn {
                    let ts = format_local_iso_minute(&t.created_at);
                    if ts.is_empty() {
                        String::new()
                    } else {
                        format!(" · *{ts}*")
                    }
                } else {
                    String::new()
                };
                if actions.is_empty() {
                    md.push_str(&format!("`[{mlabel}]`{standalone_ts}\n\n"));
                } else {
                    md.push_str(&format!(
                        "`[{mlabel}]`{standalone_ts} · {}\n\n",
                        actions.join(" · ")
                    ));
                }
                if !t.thinking.trim().is_empty() {
                    let words = t.thinking.split_whitespace().count();
                    let est_toks = format_compact_tokens((t.thinking.len() / 4).max(1));
                    let expanded = self
                        .results.thinking_overrides
                        .get(&t.id)
                        .copied()
                        .unwrap_or(!self.results.brief_mode);
                    if !expanded {
                        md.push_str(&format!(
                            "> [+ Thinking ({words} words • ~{est_toks} tk) — click to expand](jinrai://toggle-think/{})\n\n",
                            t.id
                        ));
                    } else {
                        md.push_str(&format!(
                            "> [- Thinking ({words} words • ~{est_toks} tk) — click to collapse](jinrai://toggle-think/{})\n>\n> ",
                            t.id
                        ));
                        md.push_str(&t.thinking.trim().replace('\n', "\n> "));
                        md.push_str("\n\n");
                    }
                }
                if let Some((img_body, prompt_text)) = rendered_img_prompt {
                    md.push_str(&normalize_image_caption_breaks(img_body));
                    let expanded = self.results.render_prompt_expanded.contains(&t.id);
                    let is_active_render = self
                        .comfy
                        .active_prompt
                        .as_deref()
                        .is_some_and(|ap| ap.trim() == prompt_text.trim());
                    let active_action = if is_active_render {
                        "**● Active**".to_string()
                    } else {
                        format!("[● Set Active](jinrai://set-active-prompt/{})", t.id)
                    };
                    let bar_actions = format!(
                        "{active_action} · [↑ Yank](jinrai://pull-card/{id}) · [⧉ Copy](jinrai://copy-card/{id}) · [◈ Re-render](jinrai://render-card/{id})",
                        id = t.id
                    );
                    if !expanded {
                        let preview = format_render_prompt_preview(prompt_text, 76);
                        md.push_str(&format!(
                            "\n\n> [\"{preview}\"](jinrai://toggle-render-prompt/{}) · {bar_actions}",
                            t.id
                        ));
                    } else {
                        md.push_str(&format!(
                            "\n\n> [Hide](jinrai://toggle-render-prompt/{}) · {bar_actions}\n\n```prompt\n{prompt_text}\n```",
                            t.id
                        ));
                    }
                } else {
                    let body = normalize_image_caption_breaks(&t.content);
                    let formatted_body = format_turn_data_blocks_for_display(
                        &t.id,
                        &body,
                        &self.results.edit_blocks_expanded,
                    );
                    if !self.workspace.files.is_empty() {
                        md.push_str(&linkify_workspace_doc_refs(
                            &formatted_body,
                            &self.workspace.files,
                        ));
                    } else {
                        md.push_str(&formatted_body);
                    }
                    if mood_frames.len() >= 2 {
                        md.push_str(&format!(
                            "\n\n> [ⓘ {} frames — Actions ▾](jinrai://turn-actions/{})\n",
                            mood_frames.len(),
                            t.id
                        ));
                    } else if diverge_cards.len() >= 2 {
                        md.push_str(&format!(
                            "\n\n> [ⓘ {} angles — Actions ▾](jinrai://turn-actions/{})\n",
                            diverge_cards.len(),
                            t.id
                        ));
                    }
                }
                if let Some(rep) = pending_repair {
                    md.push_str(&format!(
                        "\n\n> **Validation error (`{}` → `{}`):** {} · [↻ Retry Repair](jinrai://retry-repair/{})",
                        rep.kind.block_tag(),
                        rep.rel_path,
                        rep.error_msg,
                        t.id
                    ));
                }
                md.push_str("\n\n---\n\n");
            }
            idx += 1;
        }

        if let Some(ref prog) = self.comfy.progress {
            let elapsed = self
                .comfy.started_at
                .map(|t| t.elapsed().as_secs())
                .unwrap_or(prog.elapsed_secs);
            let q_note = if self.comfy.queue.is_empty() {
                String::new()
            } else {
                format!(" • +{} queued", self.comfy.queue.len())
            };
            md.push_str(&format!(
                "`[ComfyUI ({})]` *(rendering…{q_note})*\n\n",
                prog.workflow
            ));
            if self.comfy.is_remote
                && elapsed >= 3
                && prog.step.is_none()
                && matches!(
                    prog.stage.as_str(),
                    "queuing" | "re-rendering" | "connecting"
                )
            {
                md.push_str(&format!(
                    "> **Waking remote ComfyUI container…** *({elapsed}s — cold starts can take 15–45s; press Esc to cancel)*\n"
                ));
            } else {
                md.push_str(&format!("> *{}*\n", prog.format_status()));
            }
        }
        if !self.comfy.queue.is_empty() {
            let status_word = if self.comfy.queue_paused {
                "Paused Queue"
            } else {
                "Up Next"
            };
            let parts: Vec<String> = self
                .comfy
                .queue
                .iter()
                .enumerate()
                .map(|(i, e)| {
                    let preview = e.prompt_preview(28);
                    let bump = if i > 0 {
                        format!(" [↑](jinrai://comfy-queue-bump/{})", e.id)
                    } else {
                        String::new()
                    };
                    format!(
                        "**#{}** `{}` {}{} [×](jinrai://comfy-queue-drop/{})",
                        i + 1,
                        e.kind_badge(),
                        preview,
                        bump,
                        e.id
                    )
                })
                .collect();
            md.push_str(&format!(
                "\n> **{status_word} ({}):** {} · [Timeline](jinrai://comfy-queue-open)\n",
                self.comfy.queue.len(),
                parts.join(" • ")
            ));
        }
        if include_live_tail
            && self.llm.busy
            && !self.llm.compacting
            && streaming_in_place_id.is_none()
            && (self.llm.thinking_started_at.is_some()
                || self.llm.thinking_enabled
                || !self.llm.streaming_thinking.is_empty()
                || !self.llm.streaming_content.is_empty())
        {
            let mlabel = if self.llm.selected_model.is_empty() {
                "assistant"
            } else {
                self.llm.selected_model.as_str()
            };
            md.push_str(&self.format_live_streaming_assistant(mlabel));
            md.push('\n');
        }
        md
    }


    pub(crate) fn doc_stats_label(&self) -> String {
        if let Some(wb) = self.doc.active_table.as_ref()
            && self.workspace.pending_approvals.is_empty()
            && self.results.markdown_formatted
            && let Some(sheet) = wb.active_sheet(self.doc.active_table_sheet)
        {
            let delim_tag = wb
                .delimited
                .map(|c| format!(" ({})", c.delimiter_short()))
                .unwrap_or_default();
            let hdr_tag = if !sheet.has_header {
                " • No header"
            } else {
                ""
            };
            return format!(
                "{}{delim_tag} • {} • {} rows × {} cols{hdr_tag} • {:.1} ms",
                wb.kind.label(),
                sheet.name,
                sheet.rows.len(),
                sheet.columns.len(),
                wb.parse_ms
            );
        }
        if let Some(doc) = self.doc.active_structured.as_ref()
            && self.workspace.pending_approvals.is_empty()
            && self.results.markdown_formatted
        {
            return format!(
                "{} • {} lines • {} nodes • {} • {:.1} ms",
                doc.format.label(),
                doc.line_index.line_count(),
                doc.nodes.len(),
                doc.validation.badge(doc.format),
                doc.parse_ms
            );
        }
        if let Some(pdf) = self.doc.active_pdf.as_ref()
            && self.workspace.pending_approvals.is_empty()
        {
            let cur = pdf
                .page(self.doc.active_pdf_page)
                .map(|p| p.page_num)
                .unwrap_or(1);
            let mode = if !self.results.markdown_formatted {
                "Extracted Text"
            } else if self.doc.active_pdf_image_mode && has_pdftoppm() {
                "Page Image"
            } else {
                "Formatted Text"
            };
            return format!(
                "PDF • Page {cur}/{} • {} words • {mode} • Read-Only • {:.1} ms",
                pdf.page_count().max(1),
                pdf.total_words,
                pdf.parse_ms
            );
        }
        if let Some(html) = self.doc.active_html.as_ref()
            && self.workspace.pending_approvals.is_empty()
        {
            let view = if self.results.markdown_formatted {
                "Rendered"
            } else {
                "Raw HTML"
            };
            return format!(
                "HTML ({view}) • {} sections • {} words • Read-Only • {:.1} ms",
                html.sections.len(),
                html.total_words,
                html.parse_ms
            );
        }
        if let Some(word) = self.doc.active_word.as_ref()
            && self.workspace.pending_approvals.is_empty()
        {
            let mut parts = vec![
                word.kind.label().to_string(),
                format!("{} sections", word.sections.len()),
                format!("{} words", word.total_words),
            ];
            if !word.comments.is_empty() {
                parts.push(format!("{} comments", word.comments.len()));
            }
            let tracked = word.tracked_insertions + word.tracked_deletions;
            if tracked > 0 {
                parts.push(format!("{tracked} tracked edits"));
            }
            parts.push("Read-Only".to_string());
            parts.push(format!("{:.1} ms", word.parse_ms));
            return parts.join(" • ");
        }
        if let Some(deck) = self.doc.active_deck.as_ref()
            && self.workspace.pending_approvals.is_empty()
        {
            let cur = deck
                .slide(self.doc.active_deck_slide)
                .map(|s| s.slide_num)
                .unwrap_or(1);
            let mode = if self.results.markdown_formatted {
                if self.doc.active_deck_show_notes {
                    "Slide + Notes"
                } else {
                    "Slide"
                }
            } else {
                "Plain Text"
            };
            return format!(
                "{} • Slide {cur}/{} • {} words • {mode} • Read-Only • {:.1} ms",
                deck.kind.label(),
                deck.slide_count().max(1),
                deck.total_words,
                deck.parse_ms
            );
        }
        let text = self.doc.content.as_ref();
        let lines = text.lines().count();
        let words = text.split_whitespace().count();
        let est_tok = text.len() / 4;
        let view = if self.results.markdown_formatted {
            "Rich"
        } else {
            "Raw"
        };
        let read_part = if words > 0 {
            format!(" • ~{} min read", estimate_reading_minutes(words))
        } else {
            String::new()
        };
        let target_part = self.workspace.target_words.map(|target| {
            let pct = ((words as f64 / target as f64) * 100.0).round() as usize;
            format!(" • Target: {words}/{target} ({pct}%)")
        }).unwrap_or_default();

        if let Some(ms) = self.workspace.manuscript_stats.as_ref()
            && (ms.is_structured || ms.chapter_count > 0)
        {
            let delta = self
                .workspace.manuscript_baseline_words
                .as_ref()
                .map(|(_, base)| ms.total_words as isize - *base as isize)
                .unwrap_or(0);
            let delta_str = if delta > 0 {
                format!(" (+{delta})")
            } else if delta < 0 {
                format!(" ({delta})")
            } else {
                String::new()
            };
            let ch_part = if ms.chapter_count > 0 {
                format!(" • {} ch", ms.chapter_count)
            } else {
                String::new()
            };
            return format!(
                "{view} • {words} words{read_part}{target_part} • Book: {} words{delta_str}{ch_part}",
                ms.chapter_words.max(ms.total_words)
            );
        }
        format!(
            "{view} • {lines} lines • {words} words{read_part}{target_part} • ~{} tk",
            format_compact_tokens(est_tok)
        )
    }

    pub(crate) fn turn_is_visual_diverge(&self, turn_id: &str) -> bool {
        self.turns
            .iter()
            .find(|t| t.id == turn_id)
            .is_some_and(|t| t.kind == TurnKind::DivergeVisual)
    }

    pub(crate) fn turn_is_mood_strip(&self, turn_id: &str) -> bool {
        self.turns
            .iter()
            .find(|t| t.id == turn_id)
            .is_some_and(|t| t.kind == TurnKind::Mood)
    }

    pub(crate) fn find_diverge_card(&self, turn_id: &str, idx: usize) -> Option<DivergeCard> {
        let turn = self.turns.iter().find(|t| t.id == turn_id)?;
        extract_diverge_cards(&turn.content)
            .into_iter()
            .find(|c| c.index == idx)
    }

    pub(crate) fn find_mood_frame(&self, turn_id: &str, idx: usize) -> Option<MoodFrame> {
        let turn = self.turns.iter().find(|t| t.id == turn_id)?;
        extract_mood_frames(&turn.content)
            .into_iter()
            .find(|f| f.index == idx)
    }

    /// Rolls an instant 0-token offline Creative Spark and appends it cleanly into Results.
    pub(crate) fn run_offline_spark_turn(
        &mut self,
        category: SparkCategory,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let seed = self.next_spark_seed();
        let spark = roll_spark(category, seed);
        let sid = self.active_session_id.clone();
        let cmd_text = if category == SparkCategory::All {
            "/spark".to_string()
        } else {
            format!("/spark {}", category.slug())
        };
        if let Ok(u) = self.store.append_turn(&sid, "user", &cmd_text, "", "") {
            self.turns.push(u);
        }
        let model_tag = format!("Spark ({})", category.slug());
        if let Ok(a) = self
            .store
            .append_turn(&sid, "assistant", &spark.to_markdown(), "", &model_tag)
        {
            self.turns.push(a);
        }
        self.sync_results_views(window, cx);
        if self.results.autoscroll {
            self.results.scroll.scroll_to_bottom();
        }
        self.status_text = SharedString::from(format!(
            "✦ {} — {}",
            spark.category.label(),
            spark.title
        ));
        cx.notify();
    }

    pub(crate) fn add_snippet_to_moodboard(
        &mut self,
        title: &str,
        text: &str,
        mut window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.ensure_session_workspace_dir(window.as_deref_mut(), cx) else {
            return;
        };
        match append_moodboard_snippet(&root, title, text) {
            Ok(_) => {
                self.refresh_workspace_files();
                if self.workspace.active_doc.as_deref() == Some(MOODBOARD_FILENAME) {
                    self.open_workspace_doc(MOODBOARD_FILENAME, window, cx);
                }
                self.status_text =
                    SharedString::from(format!("Saved `{title}` to {MOODBOARD_FILENAME}"));
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Moodboard update failed: {err}"));
            }
        }
        cx.notify();
    }

    pub(crate) fn handle_board_slash_command(
        &mut self,
        raw_arg: &str,
        mut window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.ensure_session_workspace_dir(window.as_deref_mut(), cx) else {
            return;
        };
        match parse_board_args(raw_arg) {
            BoardCommand::Open => match ensure_moodboard(&root) {
                Ok(_) => {
                    self.refresh_workspace_files();
                    if !self.layout.doc_col_open {
                        self.layout.doc_col_open = true;
                        self.persist_session_layout();
                    }
                    self.open_workspace_doc(MOODBOARD_FILENAME, window, cx);
                    self.status_text = SharedString::from(format!("Opened {MOODBOARD_FILENAME}"));
                }
                Err(err) => {
                    self.status_text = SharedString::from(format!("Moodboard error: {err}"));
                }
            },
            BoardCommand::Pin => match ensure_moodboard(&root) {
                Ok(_) => {
                    self.refresh_workspace_files();
                    if let Some(pin) = WorkspacePin::parse(MOODBOARD_FILENAME) {
                        let already = self
                            .workspace
                            .pinned_context
                            .iter()
                            .any(|p| p.same_target(&pin));
                        if !already {
                            self.toggle_workspace_pin(pin, cx);
                        } else {
                            self.status_text = SharedString::from(format!(
                                "{MOODBOARD_FILENAME} is already pinned in Context Tray"
                            ));
                        }
                    }
                }
                Err(err) => {
                    self.status_text = SharedString::from(format!("Moodboard error: {err}"));
                }
            },
            BoardCommand::AddNote(note) => match append_moodboard_note(&root, &note) {
                Ok(_) => {
                    self.refresh_workspace_files();
                    if !self.layout.doc_col_open {
                        self.layout.doc_col_open = true;
                        self.persist_session_layout();
                    }
                    self.open_workspace_doc(MOODBOARD_FILENAME, window, cx);
                    self.status_text =
                        SharedString::from(format!("Added note to {MOODBOARD_FILENAME}"));
                }
                Err(err) => {
                    self.status_text = SharedString::from(format!("Moodboard error: {err}"));
                }
            },
            BoardCommand::AddPalette { name, hex_colors } => {
                match append_moodboard_palette(&root, &name, &hex_colors, "") {
                    Ok(_) => {
                        self.refresh_workspace_files();
                        if !self.layout.doc_col_open && !self.layout.collage_mode {
                            self.layout.doc_col_open = true;
                            self.persist_session_layout();
                        }
                        self.open_workspace_doc(MOODBOARD_FILENAME, window, cx);
                        self.status_text = SharedString::from(format!(
                            "Added palette '{name}' to {MOODBOARD_FILENAME}"
                        ));
                    }
                    Err(err) => {
                        self.status_text = SharedString::from(format!("Moodboard error: {err}"));
                    }
                }
            }
        }
        cx.notify();
    }

}

fn parse_turn_and_index_link(rest: &str) -> Option<(&str, usize)> {
    let (tid, idx_s) = rest.rsplit_once('/')?;
    let idx = idx_s.trim().parse::<usize>().ok()?;
    (!tid.is_empty()).then_some((tid, idx))
}
