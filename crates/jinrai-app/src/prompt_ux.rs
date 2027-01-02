use crate::*;

impl JinraiApp {
    pub(crate) fn delete_word_backward_in_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.prompt.input.read(cx).focus_handle(cx).is_focused(window) {
            return;
        }
        if self.prompt.vim_enabled && self.prompt.vim.mode != VimMode::Insert {
            return;
        }
        if self.overlays.active_picker.is_some()
            || self.results.global_search_open
            || self.overlays.help_modal.is_some()
            || self.comfy.modal_open
            || self.overlays.skills_modal_open
            || self.overlays.font_modal_open
            || self.workspace.panel_open
        {
            return;
        }
        let (text, cursor) = {
            let ed = self.prompt.input.read(cx);
            (ed.value().to_string(), ed.cursor())
        };
        let cur = cursor.min(text.len());
        if cur == 0 {
            return;
        }
        let before = &text[..cur];
        let mut chars: Vec<(usize, char)> = before.char_indices().collect();
        let start = if let Some(&(idx, '\n')) = chars.last() {
            idx
        } else {
            // Skip trailing horizontal whitespace before cursor
            while let Some(&(_, ch)) = chars.last() {
                if ch == ' ' || ch == '\t' {
                    chars.pop();
                } else {
                    break;
                }
            }
            if let Some(&(_, last_ch)) = chars.last() {
                let is_word = |c: char| c.is_alphanumeric() || c == '_';
                let target_word = is_word(last_ch);
                let mut cut = 0usize;
                while let Some(&(idx, ch)) = chars.last() {
                    if ch == '\n' || ch == ' ' || ch == '\t' || is_word(ch) != target_word {
                        break;
                    }
                    cut = idx;
                    chars.pop();
                }
                cut
            } else {
                chars.last().map(|(i, _)| *i).unwrap_or(0)
            }
        };
        if start >= cur {
            return;
        }
        if self.prompt.vim_enabled {
            self.prompt.vim_undo_stack.push((text.clone(), cur));
            if self.prompt.vim_undo_stack.len() > 100 {
                self.prompt.vim_undo_stack.remove(0);
            }
            self.prompt.vim_redo_stack.clear();
        }
        let mut next = String::with_capacity(text.len() - (cur - start));
        next.push_str(&text[..start]);
        next.push_str(&text[cur..]);
        self.prompt.history_cursor = None;
        self.set_prompt_text_at(next, start, true, window, cx);
    }


    pub(crate) fn delete_line_start_in_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.prompt.input.read(cx).focus_handle(cx).is_focused(window) {
            return;
        }
        if self.prompt.vim_enabled && self.prompt.vim.mode != VimMode::Insert {
            return;
        }
        if self.overlays.active_picker.is_some()
            || self.results.global_search_open
            || self.overlays.help_modal.is_some()
            || self.comfy.modal_open
            || self.overlays.skills_modal_open
            || self.overlays.font_modal_open
            || self.workspace.panel_open
        {
            return;
        }
        let (text, cursor) = {
            let ed = self.prompt.input.read(cx);
            (ed.value().to_string(), ed.cursor())
        };
        let cur = cursor.min(text.len());
        if cur == 0 {
            return;
        }
        let line_start = text[..cur].rfind('\n').map(|i| i + 1).unwrap_or(0);
        if line_start >= cur {
            return;
        }
        if self.prompt.vim_enabled {
            self.prompt.vim_undo_stack.push((text.clone(), cur));
            if self.prompt.vim_undo_stack.len() > 100 {
                self.prompt.vim_undo_stack.remove(0);
            }
            self.prompt.vim_redo_stack.clear();
        }
        let mut next = String::with_capacity(text.len() - (cur - line_start));
        next.push_str(&text[..line_start]);
        next.push_str(&text[cur..]);
        self.prompt.history_cursor = None;
        self.set_prompt_text_at(next, line_start, true, window, cx);
    }


    /// Home-row `Ctrl+J` (down) / `Ctrl+K` (up) navigation across every interactive popup/picker/search list.
    /// Determines the single frontmost keyboard-owning popover/picker/list (if any).
    /// All root `capture_action` handlers (`MoveDown`, `MoveUp`, `MoveLeft`, `MoveRight`,
    /// `MovePageUp`, `MovePageDown`, `InputEnter`, `IndentInline`, `PopupNavDown`, `PopupNavUp`)
    /// route exclusively through this owner so keys can NEVER bleed through to the editor underneath.
    pub(crate) fn active_keyboard_popover(
        &self,
        window: &Window,
        cx: &App,
    ) -> Option<ActivePopover> {
        if self.overlays.active_picker.is_some() {
            Some(ActivePopover::Picker)
        } else if self.kobo.vision_reader_open {
            Some(ActivePopover::KoboVisionReader)
        } else if self.kobo.sliders_popover_open {
            Some(ActivePopover::KoboSliders)
        } else if self.kobo.export_popover_open {
            Some(ActivePopover::KoboExport)
        } else if self.overlays.pending_clear_history.is_some()
            || self.overlays.pending_delete_turn.is_some()
            || self.overlays.pending_fork_turn.is_some()
            || self.overlays.pending_delete_session.is_some()
            || self.overlays.pending_delete_provider.is_some()
        {
            None
        } else if self
            .prompt
            .armed_action
            .as_ref()
            .is_some_and(|a| a.dropdown_open)
        {
            Some(ActivePopover::ActionRowDropdown)
        } else if self.prompt.command_palette_open {
            Some(ActivePopover::CommandPalette)
        } else if self.prompt.armed_action.is_some()
            && self.prompt.armed_action_focus.is_focused(window)
        {
            Some(ActivePopover::ArmedActionBar)
        } else if self.overlays.help_modal.is_some() {
            Some(ActivePopover::HelpModal)
        } else if self.results.global_search_open {
            Some(ActivePopover::GlobalSearch)
        } else if self.lexicon.open {
            Some(ActivePopover::Lexicon)
        } else if self.renaming_session {
            Some(ActivePopover::SessionRename)
        } else if self.prompt.history_popup_open {
            Some(ActivePopover::HistoryPopup)
        } else if self.prompt.predictive_popup_open && !self.prompt.predictive_items.is_empty() {
            Some(ActivePopover::PredictivePopup)
        } else if !self.prompt.slash_matches.is_empty() {
            Some(ActivePopover::SlashPopup)
        } else if self.ai_drawer.open
            && self
                .ai_drawer
                .input
                .read(cx)
                .focus_handle(cx)
                .is_focused(window)
            && self.ai_drawer.completion_open
            && !self.ai_drawer.completion_items.is_empty()
        {
            Some(ActivePopover::AiDrawerCompletions)
        } else if self.ai_drawer.open
            && self
                .ai_drawer
                .input
                .read(cx)
                .focus_handle(cx)
                .is_focused(window)
            && !filter_slash_commands(&self.ai_drawer.input.read(cx).value()).is_empty()
        {
            Some(ActivePopover::AiDrawerSlash)
        } else if self.layout.zen_mode
            && self.workspace.zen_redline.is_some()
            && !(self.ai_drawer.open
                && self
                    .ai_drawer
                    .input
                    .read(cx)
                    .focus_handle(cx)
                    .is_focused(window))
        {
            Some(ActivePopover::ZenRedline)
        } else {
            None
        }
    }

    /// True when the active popover has no internal text input of its own (it floats over the
    /// Prompt/Zen editor) so horizontal arrow keys (`←`/`→`) must also be swallowed instead of
    /// moving the underlying editor caret out from under the popover.
    pub(crate) fn route_popover_lock_horizontal_nav(&self, window: &Window, cx: &App) -> bool {
        matches!(
            self.active_keyboard_popover(window, cx),
            Some(
                ActivePopover::PredictivePopup
                    | ActivePopover::SlashPopup
                    | ActivePopover::ZenRedline
                    | ActivePopover::KoboSliders
                    | ActivePopover::KoboExport
                    | ActivePopover::KoboVisionReader
            )
        )
    }

    pub(crate) fn route_popover_nav(
        &mut self,
        down: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(pop) = self.active_keyboard_popover(window, cx) else {
            return false;
        };
        match pop {
            ActivePopover::Picker => {
                let len = self.overlays.picker_filtered.len();
                if len > 0 {
                    self.overlays.picker_selected_idx = if down {
                        (self.overlays.picker_selected_idx + 1) % len
                    } else {
                        (self.overlays.picker_selected_idx + len - 1) % len
                    };
                    self.overlays
                        .picker_scroll
                        .scroll_to_item(self.overlays.picker_selected_idx);
                    cx.notify();
                }
                true
            }
            ActivePopover::CommandPalette => {
                if self.prompt.command_palette_matches.is_empty() && down {
                    self.prompt.command_palette_browse_all = true;
                    self.recompute_command_palette_matches(cx);
                    self.prompt.command_palette_idx = 0;
                    self.prompt.command_palette_scroll.scroll_to_item(0);
                    cx.notify();
                    return true;
                }
                let len = self.prompt.command_palette_matches.len();
                if len > 0 {
                    self.prompt.command_palette_idx = if down {
                        (self.prompt.command_palette_idx + 1) % len
                    } else {
                        (self.prompt.command_palette_idx + len - 1) % len
                    };
                    self.prompt
                        .command_palette_scroll
                        .scroll_to_item(self.prompt.command_palette_idx);
                    cx.notify();
                }
                true
            }
            ActivePopover::ArmedActionBar => {
                if down
                    && let Some(slot_idx) = self
                        .prompt
                        .armed_action
                        .as_ref()
                        .and_then(|a| a.focused_slot.filter(|&i| i < a.params.len()))
                {
                    self.open_armed_action_dropdown(slot_idx, "", window, cx);
                }
                true
            }
            ActivePopover::ActionRowDropdown => {
                if let Some(ref mut act) = self.prompt.armed_action {
                    let len = act.dropdown_items.len();
                    if len > 0 {
                        act.dropdown_idx = if down {
                            (act.dropdown_idx + 1) % len
                        } else {
                            (act.dropdown_idx + len - 1) % len
                        };
                        act.dropdown_scroll.scroll_to_item(act.dropdown_idx);
                        cx.notify();
                    }
                }
                true
            }
            ActivePopover::HelpModal => false,
            ActivePopover::GlobalSearch => {
                let len = self.global_search_total_len();
                if len > 0 {
                    self.results.global_search_selected_idx = if down {
                        (self.results.global_search_selected_idx + 1) % len
                    } else {
                        (self.results.global_search_selected_idx + len - 1) % len
                    };
                    self.results
                        .global_search_scroll
                        .scroll_to_item(self.results.global_search_selected_idx);
                    cx.notify();
                }
                true
            }
            ActivePopover::Lexicon => {
                if self.lexicon.help_open {
                    let cur_y: f32 = self.lexicon.scroll.offset().y.into();
                    let max_y: f32 = self.lexicon.scroll.max_offset().y.into();
                    let next_y = (cur_y + if down { -56.0 } else { 56.0 }).clamp(-max_y.max(0.0), 0.0);
                    self.lexicon.scroll.set_offset(point(px(0.), px(next_y)));
                    cx.notify();
                    return true;
                }
                let in_entry_view = self.lexicon.suggestions.is_empty()
                    && self.lexicon.reverse_hits.is_empty()
                    && !self.lexicon.web_mode
                    && self.lexicon.entry.as_ref().is_some_and(|e| !e.is_empty());
                let len = if !self.lexicon.suggestions.is_empty() {
                    self.lexicon.suggestions.len()
                } else if !self.lexicon.reverse_hits.is_empty() {
                    self.lexicon.reverse_hits.len()
                } else if self.lexicon.web_mode {
                    self.lexicon.web_nodes.len()
                } else if in_entry_view {
                    // Index 0 = originating headword (`entry.word`), indices 1..=N = synonyms
                    1 + self.lexicon.candidates.len()
                } else {
                    0
                };
                if len > 0 {
                    self.lexicon.selected_idx = if down {
                        (self.lexicon.selected_idx + 1) % len
                    } else {
                        (self.lexicon.selected_idx + len - 1) % len
                    };
                    if in_entry_view && self.lexicon.selected_idx > 0 {
                        let syn_idx = self.lexicon.selected_idx - 1;
                        if syn_idx + 4 >= self.lexicon.syn_visible_limit
                            && self.lexicon.syn_visible_limit < self.lexicon.candidates.len()
                        {
                            self.lexicon.syn_visible_limit = (syn_idx + 16)
                                .min(self.lexicon.candidates.len());
                            self.hydrate_visible_lexicon_synonyms();
                        }
                    }
                    let child_ix = self.lexicon_scroll_child_index(self.lexicon.selected_idx);
                    self.lexicon.scroll.scroll_to_item(child_ix);
                    cx.notify();
                } else {
                    let cur_y: f32 = self.lexicon.scroll.offset().y.into();
                    let max_y: f32 = self.lexicon.scroll.max_offset().y.into();
                    let next_y = (cur_y + if down { -56.0 } else { 56.0 }).clamp(-max_y.max(0.0), 0.0);
                    self.lexicon.scroll.set_offset(point(px(0.), px(next_y)));
                    cx.notify();
                }
                true
            }
            ActivePopover::SessionRename => true,
            ActivePopover::HistoryPopup => {
                let len = self.prompt.history_matches.len();
                if len > 0 {
                    self.prompt.history_selected_idx = if down {
                        (self.prompt.history_selected_idx + 1) % len
                    } else {
                        (self.prompt.history_selected_idx + len - 1) % len
                    };
                    self.prompt
                        .history_scroll
                        .scroll_to_item(self.prompt.history_selected_idx);
                    cx.notify();
                }
                true
            }
            ActivePopover::PredictivePopup => {
                let len = self.prompt.predictive_items.len();
                if len > 0 {
                    self.prompt.predictive_selected_idx = if down {
                        (self.prompt.predictive_selected_idx + 1) % len
                    } else {
                        (self.prompt.predictive_selected_idx + len - 1) % len
                    };
                    self.prompt
                        .predictive_scroll
                        .scroll_to_item(self.prompt.predictive_selected_idx);
                    cx.notify();
                }
                true
            }
            ActivePopover::SlashPopup => {
                let len = self.prompt.slash_matches.len();
                if len > 0 {
                    self.prompt.slash_selected_idx = if down {
                        (self.prompt.slash_selected_idx + 1) % len
                    } else {
                        (self.prompt.slash_selected_idx + len - 1) % len
                    };
                    self.prompt
                        .slash_scroll
                        .scroll_to_item(self.prompt.slash_selected_idx);
                    cx.notify();
                }
                true
            }
            ActivePopover::AiDrawerCompletions => {
                let len = self.ai_drawer.completion_items.len();
                if len > 0 {
                    self.ai_drawer.completion_idx = if down {
                        (self.ai_drawer.completion_idx + 1) % len
                    } else {
                        (self.ai_drawer.completion_idx + len - 1) % len
                    };
                    self.ai_drawer
                        .completion_scroll
                        .scroll_to_item(self.ai_drawer.completion_idx);
                    cx.notify();
                }
                true
            }
            ActivePopover::AiDrawerSlash => {
                let live_val = self.ai_drawer.input.read(cx).value().to_string();
                let len = filter_slash_commands(&live_val).len();
                if len > 0 {
                    self.ai_drawer.slash_idx = if down {
                        (self.ai_drawer.slash_idx + 1) % len
                    } else {
                        (self.ai_drawer.slash_idx + len - 1) % len
                    };
                    self.ai_drawer
                        .slash_scroll
                        .scroll_to_item(self.ai_drawer.slash_idx);
                    cx.notify();
                }
                true
            }
            ActivePopover::ZenRedline => {
                self.step_zen_redline(down, cx);
                true
            }
            ActivePopover::KoboSliders
            | ActivePopover::KoboExport
            | ActivePopover::KoboVisionReader => true,
        }
    }

    pub(crate) fn route_popover_accept(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(pop) = self.active_keyboard_popover(window, cx) else {
            return false;
        };
        match pop {
            ActivePopover::Picker => {
                self.confirm_selected_picker_item(window, cx);
                true
            }
            ActivePopover::CommandPalette => {
                self.accept_command_palette_item(
                    self.prompt.command_palette_idx,
                    true,
                    window,
                    cx,
                );
                true
            }
            ActivePopover::ArmedActionBar => {
                // Enter on the horizontal function bar (dropdown closed) NEVER traps you walking
                // unused parameters — it immediately drops to Line 1 of Prompt (or runs if no body).
                self.confirm_armed_action_bar(window, cx);
                true
            }
            ActivePopover::ActionRowDropdown => {
                self.commit_armed_action_dropdown(None, window, cx);
                true
            }
            ActivePopover::HelpModal => false,
            ActivePopover::GlobalSearch => {
                self.accept_selected_global_search(window, cx);
                true
            }
            ActivePopover::Lexicon => {
                if self.lexicon_search_focused(window, cx) {
                    self.submit_lexicon_search(window, cx);
                } else if !self.lexicon.reverse_hits.is_empty() {
                    self.accept_lexicon_reverse_hit(self.lexicon.selected_idx, window, cx);
                } else if !self.lexicon.suggestions.is_empty() {
                    self.accept_lexicon_suggestion(self.lexicon.selected_idx, window, cx);
                } else if self.lexicon.web_mode && !self.lexicon.web_nodes.is_empty() {
                    self.accept_lexicon_web_node(self.lexicon.selected_idx, window, cx);
                } else if self.lexicon.entry.as_ref().is_some_and(|e| !e.is_empty()) {
                    self.accept_lexicon_entry_selection(self.lexicon.selected_idx, window, cx);
                }
                true
            }
            ActivePopover::SessionRename => {
                self.commit_rename_session(window, cx);
                true
            }
            ActivePopover::HistoryPopup => {
                if !self.prompt.history_matches.is_empty() {
                    self.accept_selected_history(window, cx);
                }
                true
            }
            ActivePopover::PredictivePopup => {
                self.accept_predictive_item(self.prompt.predictive_selected_idx, window, cx);
                true
            }
            ActivePopover::SlashPopup => {
                self.accept_slash_item(self.prompt.slash_selected_idx, false, window, cx);
                true
            }
            ActivePopover::AiDrawerCompletions => {
                self.accept_ai_drawer_completion(self.ai_drawer.completion_idx, window, cx);
                true
            }
            ActivePopover::AiDrawerSlash => {
                let live_val = self.ai_drawer.input.read(cx).value().to_string();
                let matches = filter_slash_commands(&live_val);
                if let Some(spec) = matches
                    .get(self.ai_drawer.slash_idx.min(matches.len().saturating_sub(1)))
                    .copied()
                {
                    if spec.needs_arg {
                        let fill = format!("{} ", spec.cmd);
                        let end_pos = fill.len();
                        self.ai_drawer.input.update(cx, |inp, cx| {
                            inp.set_value(fill, window, cx);
                            inp.set_selections(vec![(end_pos..end_pos, false)], cx);
                        });
                        self.on_ai_drawer_changed(cx);
                    } else {
                        self.run_ai_drawer_command(spec.cmd.to_string(), window, cx);
                    }
                    true
                } else {
                    false
                }
            }
            ActivePopover::ZenRedline => {
                self.resolve_zen_redline_active(true, window, cx);
                true
            }
            ActivePopover::KoboSliders | ActivePopover::KoboVisionReader => true,
            ActivePopover::KoboExport => {
                self.kobo_run_smart_export(window, cx);
                true
            }
        }
    }

    pub(crate) fn route_popover_tab(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(pop) = self.active_keyboard_popover(window, cx) else {
            return false;
        };
        match pop {
            ActivePopover::Lexicon => self.kbd_focus_step_control(true, window, cx),
            ActivePopover::Picker => {
                self.confirm_selected_picker_item(window, cx);
                true
            }
            ActivePopover::CommandPalette => {
                self.accept_command_palette_item(
                    self.prompt.command_palette_idx,
                    true,
                    window,
                    cx,
                );
                true
            }
            ActivePopover::ArmedActionBar => {
                self.step_armed_action_slot(true, window, cx);
                true
            }
            ActivePopover::ActionRowDropdown => {
                self.commit_armed_action_dropdown(None, window, cx);
                true
            }
            ActivePopover::HelpModal => {
                if let Some(cur) = self.overlays.help_modal {
                    self.clear_shortcut_recording_state();
                    self.overlays.help_modal = Some(cur.next());
                    self.overlays.help_search_input.update(cx, |inp, cx| {
                        inp.focus(window, cx);
                    });
                    cx.notify();
                }
                true
            }
            ActivePopover::GlobalSearch => {
                self.cycle_global_search_scope(true, window, cx);
                true
            }
            ActivePopover::SessionRename => true,
            ActivePopover::HistoryPopup => {
                if !self.prompt.history_matches.is_empty() {
                    self.accept_selected_history(window, cx);
                }
                true
            }
            ActivePopover::PredictivePopup => {
                self.accept_predictive_item(self.prompt.predictive_selected_idx, window, cx);
                true
            }
            ActivePopover::SlashPopup => {
                self.accept_slash_item(self.prompt.slash_selected_idx, false, window, cx);
                true
            }
            ActivePopover::AiDrawerCompletions => {
                self.accept_ai_drawer_completion(self.ai_drawer.completion_idx, window, cx);
                true
            }
            ActivePopover::AiDrawerSlash => {
                let live_val = self.ai_drawer.input.read(cx).value().to_string();
                let matches = filter_slash_commands(&live_val);
                if let Some(spec) = matches
                    .get(self.ai_drawer.slash_idx.min(matches.len().saturating_sub(1)))
                    .copied()
                {
                    let fill = if spec.needs_arg {
                        format!("{} ", spec.cmd)
                    } else {
                        spec.cmd.to_string()
                    };
                    let end_pos = fill.len();
                    self.ai_drawer.input.update(cx, |inp, cx| {
                        inp.set_value(fill, window, cx);
                        inp.set_selections(vec![(end_pos..end_pos, false)], cx);
                    });
                    self.on_ai_drawer_changed(cx);
                }
                true
            }
            ActivePopover::ZenRedline => {
                self.step_zen_redline(true, cx);
                true
            }
            ActivePopover::KoboSliders
            | ActivePopover::KoboExport
            | ActivePopover::KoboVisionReader => true,
        }
    }

    pub(crate) fn route_popover_shift_tab(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match self.active_keyboard_popover(window, cx) {
            Some(ActivePopover::ArmedActionBar) => {
                self.step_armed_action_slot(false, window, cx);
                true
            }
            Some(ActivePopover::HelpModal) => {
                if let Some(cur) = self.overlays.help_modal {
                    self.clear_shortcut_recording_state();
                    self.overlays.help_modal = Some(cur.prev());
                    self.overlays.help_search_input.update(cx, |inp, cx| {
                        inp.focus(window, cx);
                    });
                    cx.notify();
                }
                true
            }
            Some(ActivePopover::GlobalSearch) => {
                self.cycle_global_search_scope(false, window, cx);
                true
            }
            Some(ActivePopover::Lexicon) => self.kbd_focus_step_control(false, window, cx),
            _ => false,
        }
    }

    /// Rebuilds the gated predictive sources for all assets in the active session:
    /// - Workspace docs & active document structural symbols ONLY when Document is visible (or Collage layout is active)
    /// - ComfyUI images (both rendered turns in this session + session output folder, newest-first) ONLY when Diffusion is enabled
    pub(crate) fn refresh_predictive_sources(&mut self) {
        let doc_visible = self.layout.doc_col_open;
        if doc_visible {
            let ws_dir = self.workspace.dir.clone().or_else(|| {
                self.sessions
                    .iter()
                    .find(|s| s.id == self.active_session_id)
                    .and_then(|s| s.workspace_dir.as_deref())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from)
            });
            self.prompt.cached_workspace_docs = ws_dir
                .and_then(|root| list_workspace_files(&root, 200).ok())
                .map(|entries| entries.into_iter().map(|e| e.rel).collect())
                .unwrap_or_default();
            self.prompt.cached_doc_structures = self.build_active_doc_structures();
        } else {
            self.prompt.cached_workspace_docs.clear();
            self.prompt.cached_doc_structures.clear();
        }

        let sess_name = self.active_session_name();
        if self.comfy.diffusion_enabled {
            let mut merged = extract_session_turn_images(&self.turns, 100);
            let mut seen: std::collections::HashSet<String> =
                merged.iter().map(|s| s.to_lowercase()).collect();
            for img in list_comfy_session_images(&self.config.comfyui.output_dir, &sess_name, 100) {
                if seen.insert(img.to_lowercase()) {
                    merged.push(img);
                }
            }
            self.prompt.cached_comfy_images = merged;
        } else {
            self.prompt.cached_comfy_images.clear();
        }
        self.refresh_session_image_descriptors(&sess_name);
        self.prompt.cached_file_structures.clear();
        if let Some(active_rel) = self.workspace.active_doc.clone()
            && doc_visible
            && !self.prompt.cached_doc_structures.is_empty()
        {
            self.prompt.cached_file_structures.insert(
                active_rel.to_ascii_lowercase(),
                self.prompt.cached_doc_structures.clone(),
            );
            if let Some(base) = std::path::Path::new(&active_rel)
                .file_name()
                .and_then(|n| n.to_str())
            {
                self.prompt.cached_file_structures.insert(
                    base.to_ascii_lowercase(),
                    self.prompt.cached_doc_structures.clone(),
                );
            }
        }
    }

    /// Rebuilds the zero-render-IO session image descriptor index (human slugs, original prompt
    /// text, workflow/role, `HH:MM` timestamps, and Active/A/B/Favorite slots) for Layer 3
    /// natural-language image resolution.
    pub(crate) fn refresh_session_image_descriptors(&mut self, sess_name: &str) {
        let mut turn_prompts: HashMap<String, String> = HashMap::new();
        for t in &self.turns {
            if t.kind != TurnKind::ComfyRender {
                continue;
            }
            let prompt_body = extract_prompt_cards(&t.content)
                .into_iter()
                .next()
                .unwrap_or_default();
            if prompt_body.trim().is_empty() {
                continue;
            }
            for p in extract_local_file_paths(&t.content) {
                if let Some(fname) = p.file_name().and_then(|n| n.to_str()) {
                    turn_prompts
                        .entry(fname.to_ascii_lowercase())
                        .or_insert_with(|| prompt_body.clone());
                }
            }
        }

        let mut items = scan_deck_items(
            &self.config.comfyui.output_dir,
            sess_name,
            DeckScope::Session,
            &self.deck.stars,
            None,
            0,
            &mut self.deck.meta_cache,
        );
        // Derive slugs chronologically (oldest -> newest) so the first render owns the base slug
        // and subsequent iterations receive `-2`, `-3`, etc.
        items.sort_by(|a, b| {
            a.mtime_secs
                .cmp(&b.mtime_secs)
                .then_with(|| a.filename.cmp(&b.filename))
        });

        let mut used_slugs: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut seen_paths: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
        let mut descs: Vec<SessionImageDescriptor> = Vec::with_capacity(items.len() + 3);

        for item in items {
            seen_paths.insert(item.path.clone());
            let prompt_text = if !item.meta.prompt_text.trim().is_empty() {
                item.meta.prompt_text.clone()
            } else {
                turn_prompts
                    .get(&item.filename.to_ascii_lowercase())
                    .cloned()
                    .unwrap_or_default()
            };
            let workflow = if !item.meta.workflow.trim().is_empty() {
                item.meta.workflow.clone()
            } else {
                extract_workflow_from_filename(&item.filename)
            };
            let role = infer_image_role(&workflow, &item.filename);
            let time_hhmm = extract_image_time_hhmm(&item.filename, item.mtime_secs);
            let slug = derive_image_slug(
                &prompt_text,
                &item.filename,
                &workflow,
                time_hhmm.as_deref(),
                &mut used_slugs,
            );
            descs.push(SessionImageDescriptor {
                path: item.path.to_string_lossy().to_string(),
                filename: item.filename,
                slug,
                prompt_text,
                workflow,
                role,
                time_hhmm,
                mtime_secs: item.mtime_secs,
                is_active: false,
                is_compare_a: false,
                is_compare_b: false,
                is_favorite: item.starred,
            });
        }

        // Include pinned Active / Compare A / Compare B images if they live outside the session dir
        for extra_opt in [
            self.comfy.active_image.clone(),
            self.deck.compare_a.clone(),
            self.deck.compare_b.clone(),
        ] {
            if let Some(p) = extra_opt
                && p.is_file()
                && seen_paths.insert(p.clone())
            {
                let filename = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("image")
                    .to_string();
                let mtime_secs = std::fs::metadata(&p)
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let prompt_text = turn_prompts
                    .get(&filename.to_ascii_lowercase())
                    .cloned()
                    .unwrap_or_default();
                let workflow = extract_workflow_from_filename(&filename);
                let role = infer_image_role(&workflow, &filename);
                let time_hhmm = extract_image_time_hhmm(&filename, mtime_secs);
                let slug = derive_image_slug(
                    &prompt_text,
                    &filename,
                    &workflow,
                    time_hhmm.as_deref(),
                    &mut used_slugs,
                );
                descs.push(SessionImageDescriptor {
                    path: p.to_string_lossy().to_string(),
                    filename,
                    slug,
                    prompt_text,
                    workflow,
                    role,
                    time_hhmm,
                    mtime_secs,
                    is_active: false,
                    is_compare_a: false,
                    is_compare_b: false,
                    is_favorite: false,
                });
            }
        }

        // Store newest-first for recency lookups
        descs.sort_by(|a, b| {
            b.mtime_secs
                .cmp(&a.mtime_secs)
                .then_with(|| b.filename.cmp(&a.filename))
        });
        self.prompt.session_images = descs;
        self.sync_session_image_slots();
    }

    /// O(N) zero-disk-IO sync of `is_active` / `is_compare_a` / `is_compare_b` slot flags.
    pub(crate) fn sync_session_image_slots(&mut self) {
        let active_s = self
            .comfy
            .active_image
            .as_ref()
            .map(|p| p.to_string_lossy().to_string());
        let cmp_a_s = self
            .deck
            .compare_a
            .as_ref()
            .map(|p| p.to_string_lossy().to_string());
        let cmp_b_s = self
            .deck
            .compare_b
            .as_ref()
            .map(|p| p.to_string_lossy().to_string());

        for desc in &mut self.prompt.session_images {
            desc.is_active = active_s.as_deref() == Some(desc.path.as_str());
            desc.is_compare_a = cmp_a_s.as_deref() == Some(desc.path.as_str());
            desc.is_compare_b = cmp_b_s.as_deref() == Some(desc.path.as_str());
        }
        // If an external file was just pinned/assigned and isn't in the list yet, append cleanly
        for (slot_path, is_act, is_a, is_b) in [
            (active_s, true, false, false),
            (cmp_a_s, false, true, false),
            (cmp_b_s, false, false, true),
        ] {
            if let Some(p_str) = slot_path
                && !self.prompt.session_images.iter().any(|d| d.path == p_str)
            {
                let p = PathBuf::from(&p_str);
                let filename = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(&p_str)
                    .to_string();
                let workflow = extract_workflow_from_filename(&filename);
                let role = infer_image_role(&workflow, &filename);
                let time_hhmm = extract_image_time_hhmm(&filename, 0);
                let mut used: std::collections::HashSet<String> = self
                    .prompt
                    .session_images
                    .iter()
                    .map(|d| d.slug.clone())
                    .collect();
                let slug = derive_image_slug(
                    "",
                    &filename,
                    &workflow,
                    time_hhmm.as_deref(),
                    &mut used,
                );
                self.prompt.session_images.insert(
                    0,
                    SessionImageDescriptor {
                        path: p_str,
                        filename,
                        slug,
                        prompt_text: String::new(),
                        workflow,
                        role,
                        time_hhmm,
                        mtime_secs: 0,
                        is_active: is_act,
                        is_compare_a: is_a,
                        is_compare_b: is_b,
                        is_favorite: false,
                    },
                );
            }
        }
    }


    pub(crate) fn record_prompt_history_entry(&mut self, entry: &str) {
        let trimmed = entry.trim();
        if trimmed.is_empty() {
            return;
        }
        let sid = self.active_session_id.clone();
        let _ = self.store.push_prompt_history(&sid, trimmed);
        if self.prompt.history.last().map(String::as_str) != Some(trimmed) {
            self.prompt.history.push(trimmed.to_string());
        }
    }


    pub(crate) fn reload_session_prompt_intelligence(&mut self) {
        let db_hist = self
            .store
            .list_prompt_history(&self.active_session_id, 200)
            .unwrap_or_default();
        self.prompt.history = if self
            .store
            .is_prompt_history_seeded(&self.active_session_id)
            .unwrap_or(false)
        {
            db_hist
        } else {
            merge_session_prompt_history(&self.turns, &db_hist)
        };
        self.prompt.history_cursor = None;
        self.prompt.history_saved_draft.clear();
        self.prompt.session_vocab = extract_session_vocab(&self.turns, &self.prompt.history, 300);
        self.refresh_predictive_sources();
        self.prompt.slash_matches.clear();
        self.prompt.ghost_suggestion = None;
    }


    pub(crate) fn set_prompt_text_at(
        &mut self,
        text: String,
        cursor: usize,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut safe_cur = cursor.min(text.len());
        while safe_cur > 0 && !text.is_char_boundary(safe_cur) {
            safe_cur -= 1;
        }
        self.prompt.last_observed_prompt_text = text.clone();
        self.prompt.input.update(cx, |ed, cx| {
            ed.set_value(text, window, cx);
            ed.set_selections(vec![(safe_cur..safe_cur, false)], cx);
            if focus {
                ed.focus(window, cx);
            }
        });
    }


    pub(crate) fn set_prompt_text_at_end(
        &mut self,
        text: String,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let end = text.len();
        self.set_prompt_text_at(text, end, focus, window, cx);
    }


    pub(crate) fn prompt_at_end_unselected(&self, cx: &App) -> bool {
        let ed = self.prompt.input.read(cx);
        let len = ed.value().len();
        len > 0 && ed.cursor() >= len && ed.selected_range().is_empty()
    }


    pub(crate) fn dict_completions_for_cursor(
        &self,
        prompt: &str,
        cursor: usize,
        limit: usize,
    ) -> Vec<String> {
        let (ws, _, raw_tok) = token_at_cursor(prompt, cursor);
        if raw_tok.is_empty()
            || raw_tok.starts_with('/')
            || raw_tok.starts_with('@')
            || raw_tok.contains("://")
            || raw_tok.contains(':')
            || raw_tok.contains('.')
            || raw_tok.contains('/')
            || raw_tok.contains('_')
            || raw_tok.contains('<')
            || raw_tok.contains('[')
            || raw_tok.contains('!')
        {
            return Vec::new();
        }
        let cur = cursor.min(prompt.len());
        if cur <= ws {
            return Vec::new();
        }
        let typed = &prompt[ws..cur];
        let core = typed.trim_matches(|c: char| !(c.is_alphabetic() || c == '\'' || c == '’'));
        if core.chars().count() < 2
            || core
                .chars()
                .any(|c| !(c.is_alphabetic() || c == '\'' || c == '’'))
        {
            return Vec::new();
        }
        self.prompt.spell_checker
            .lock()
            .map(|c| c.complete_prefix(core, limit))
            .unwrap_or_default()
    }


    pub(crate) fn spell_suggestions_for_cursor(
        &self,
        prompt: &str,
        cursor: usize,
        include_when_disabled: bool,
    ) -> Vec<String> {
        if !self.prompt.spell_enabled && !include_when_disabled {
            return Vec::new();
        }
        let (_, _, raw_tok) = token_at_cursor(prompt, cursor);
        if raw_tok.is_empty()
            || raw_tok.starts_with('/')
            || raw_tok.starts_with('@')
            || raw_tok.contains("://")
            || raw_tok.contains(':')
            || raw_tok.contains('.')
            || raw_tok.contains('/')
            || raw_tok.contains('_')
            || raw_tok.contains('<')
            || raw_tok.contains('[')
            || raw_tok.contains('!')
        {
            return Vec::new();
        }
        let core = raw_tok.trim_matches(|c: char| !(c.is_alphabetic() || c == '\'' || c == '’'));
        if core.chars().count() < 2
            || core.chars().any(|c| !(c.is_alphabetic() || c == '\'' || c == '’'))
        {
            return Vec::new();
        }
        // Skip ALL_CAPS acronyms & camelCase identifiers (matching check_text rules)
        if core.chars().all(|c| !c.is_alphabetic() || c.is_uppercase()) {
            return Vec::new();
        }
        let mut chars = core.chars();
        let _first = chars.next();
        if chars.any(char::is_uppercase) {
            return Vec::new();
        }
        let Ok(checker) = self.prompt.spell_checker.lock() else {
            return Vec::new();
        };
        if !checker.has_dictionary() || checker.is_word_correct(core) {
            return Vec::new();
        }
        let mut suggs = checker.suggest(core, 6);
        if let Ok(map) = self.prompt.learned_typo_pairs.lock()
            && let Some((preferred, _)) = map.get(&core.to_ascii_lowercase())
        {
            let cased = match_replacement_case(core, preferred);
            suggs.retain(|s| !s.eq_ignore_ascii_case(&cased));
            suggs.insert(0, cased);
            suggs.truncate(6);
        }
        suggs
    }


    pub(crate) fn can_arrow_navigate_history(&self, cx: &App) -> bool {
        if self.layout.zen_mode
            || self.workspace.editing_file.is_some()
            || self.prompt.history.is_empty()
        {
            return false;
        }
        if self.prompt.vim_enabled && self.prompt.vim.mode != VimMode::Insert {
            return false;
        }
        self.prompt.input.read(cx).value().is_empty()
    }


    pub(crate) fn record_accepted_typo_pair(&mut self, from_word: &str, to_word: &str) {
        let from = from_word.trim().to_ascii_lowercase();
        let to = to_word.trim().to_ascii_lowercase();
        if from.is_empty()
            || to.is_empty()
            || from == to
            || !from.chars().all(|c| c.is_alphabetic() || c == '\'' || c == '-')
            || !to.chars().all(|c| c.is_alphabetic() || c == '\'' || c == '-' || c == ' ')
        {
            return;
        }
        if let Ok(cnt) = self.store.record_typo_pair(&from, &to)
            && let Ok(mut map) = self.prompt.learned_typo_pairs.lock()
        {
            let replace_best = map
                .get(&from)
                .map(|(_, existing)| cnt >= *existing)
                .unwrap_or(true);
            if replace_best {
                map.insert(from, (to, cnt));
            }
        }
    }

    pub(crate) fn commit_pending_autocorrect_analytics(&mut self) {
        if let Some(last) = self.prompt.last_autocorrect.take() {
            self.record_accepted_typo_pair(&last.original, &last.corrected);
        }
    }

    pub(crate) fn toggle_autocorrect(&mut self, cx: &mut Context<Self>) {
        self.set_autocorrect(!self.prompt.autocorrect_enabled, cx);
    }

    pub(crate) fn set_autocorrect(&mut self, on: bool, cx: &mut Context<Self>) {
        self.prompt.autocorrect_enabled = on;
        if !on {
            self.prompt.last_autocorrect = None;
        }
        self.persist_config();
        self.status_text = SharedString::from(if on {
            "Safe Auto-Correct ON (Backspace immediately undoes) — saved"
        } else {
            "Safe Auto-Correct OFF — saved"
        });
        cx.notify();
    }

    pub(crate) fn reset_writing_analytics(&mut self, cx: &mut Context<Self>) {
        let _ = self.store.reset_writing_analytics();
        if let Ok(mut map) = self.prompt.learned_typo_pairs.lock() {
            map.clear();
        }
        self.prompt.last_autocorrect = None;
        self.status_text = SharedString::from("Cleared local writing analytics & learned typo pairs");
        cx.notify();
    }

    /// #17: Undo the immediately preceding safe auto-correct on a single plain `Backspace` press
    /// without deleting the word.
    pub(crate) fn try_undo_last_autocorrect(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.prompt.vim_enabled && self.prompt.vim.mode != VimMode::Insert {
            return false;
        }
        let Some(last) = self.prompt.last_autocorrect.clone() else {
            return false;
        };
        let (text, cursor, sel_empty) = {
            let ed = self.prompt.input.read(cx);
            (ed.value().to_string(), ed.cursor(), ed.selected_range().is_empty())
        };
        if !sel_empty
            || cursor != last.cursor_after
            || last.corrected_end > text.len()
            || !text.is_char_boundary(last.word_start)
            || !text.is_char_boundary(last.corrected_end)
            || &text[last.word_start..last.corrected_end] != last.corrected.as_str()
        {
            self.commit_pending_autocorrect_analytics();
            return false;
        }
        self.prompt.last_autocorrect = None;
        let mut restored = String::with_capacity(text.len() + last.original.len());
        restored.push_str(&text[..last.word_start]);
        restored.push_str(&last.original);
        restored.push_str(&text[last.corrected_end..]);
        let cursor_after = last.word_start + last.original.len() + last.trigger_len;
        self.prompt.suppress_next_autocorrect = true;
        self.set_prompt_text_at(restored, cursor_after, true, window, cx);
        self.prompt.suppress_next_autocorrect = false;
        self.on_prompt_changed(cx);
        self.status_text = SharedString::from(format!(
            "Reverted auto-correct → “{}”",
            last.original
        ));
        cx.notify();
        true
    }

    /// #17: Detects opt-in safe inline auto-correct synchronously inside the non-window editor
    /// observer ONLY when the user freshly typed a single delimiter character (` `, `.`, `,`, `!`,
    /// `?`, `;`, `:`) — never on paste, file load, deletion, or Backspace undo.
    pub(crate) fn detect_pending_autocorrect(
        &mut self,
        prev_text: &str,
        text: &str,
        cursor: usize,
        sel_empty: bool,
        cx: &mut Context<Self>,
    ) {
        if self.prompt.suppress_next_autocorrect {
            return;
        }
        if let Some(ref last) = self.prompt.last_autocorrect
            && cursor != last.cursor_after
        {
            self.commit_pending_autocorrect_analytics();
        }
        if !self.prompt.autocorrect_enabled
            || !sel_empty
            || (self.prompt.vim_enabled && self.prompt.vim.mode != VimMode::Insert)
        {
            return;
        }
        if text.len() <= prev_text.len() || text.len() > prev_text.len() + 4 {
            return;
        }
        let personal_auto: HashMap<String, String> = self
            .prompt
            .learned_typo_pairs
            .lock()
            .map(|m| {
                m.iter()
                    .filter(|(_, (_, cnt))| *cnt >= 3)
                    .map(|(k, (to, _))| (k.clone(), to.clone()))
                    .collect()
            })
            .unwrap_or_default();
        if let Some(edit) = check_safe_autocorrect(text, cursor, &personal_auto) {
            self.prompt.pending_autocorrect = Some(edit);
            cx.notify();
        }
    }

    /// Applies any queued safe auto-correct edit cleanly during `render(window, cx)` with zero
    /// window re-entrancy, recording `last_autocorrect` so a single `Backspace` immediately undoes it.
    pub(crate) fn apply_pending_autocorrect(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.prompt.pending_autocorrect.is_none() {
            let (text, cursor, sel_empty) = {
                let ed = self.prompt.input.read(cx);
                (ed.value().to_string(), ed.cursor(), ed.selected_range().is_empty())
            };
            if text != self.prompt.last_observed_prompt_text {
                let prev = std::mem::replace(
                    &mut self.prompt.last_observed_prompt_text,
                    text.clone(),
                );
                self.detect_pending_autocorrect(&prev, &text, cursor, sel_empty, cx);
            }
        }
        let Some(edit) = self.prompt.pending_autocorrect.take() else {
            return;
        };
        let text = self.prompt.input.read(cx).value().to_string();
        if edit.word_range.end > text.len()
            || !text.is_char_boundary(edit.word_range.start)
            || !text.is_char_boundary(edit.word_range.end)
            || &text[edit.word_range.clone()] != edit.original.as_str()
        {
            return;
        }
        let mut next = String::with_capacity(text.len() + edit.corrected.len());
        next.push_str(&text[..edit.word_range.start]);
        next.push_str(&edit.corrected);
        next.push_str(&text[edit.word_range.end..]);
        let corrected_end = edit.word_range.start + edit.corrected.len();
        let cursor_after = corrected_end + edit.trigger_len;
        self.prompt.last_autocorrect = Some(LastAutocorrect {
            word_start: edit.word_range.start,
            corrected_end,
            trigger_len: edit.trigger_len,
            original: edit.original.clone(),
            corrected: edit.corrected.clone(),
            cursor_after,
        });
        self.prompt.suppress_next_autocorrect = true;
        self.set_prompt_text_at(next, cursor_after, true, window, cx);
        self.prompt.suppress_next_autocorrect = false;
        self.on_prompt_changed(cx);
        self.status_text = SharedString::from(format!(
            "Auto-corrected “{}” → “{}” (Backspace to undo)",
            edit.original, edit.corrected
        ));
    }

    /// Phase 1.2: Snapshots live Workspace, Table, Dataspace, and ComfyUI state so
    /// `jinrai_core::command_schema` can drive typed signature help, argument autocomplete,
    /// and Rust-validated LLM `jinrai-action` blocks without touching UI state directly.
    pub(crate) fn with_command_runtime_context<R>(
        &self,
        f: impl FnOnce(&CommandRuntimeContext<'_>) -> R,
    ) -> R {
        let workspace_files: Vec<String> = self
            .workspace
            .files
            .iter()
            .map(|f| f.rel.clone())
            .collect();
        let mut dataspace_addresses: Vec<String> = self.prompt.cached_doc_structures.clone();
        for file in &workspace_files {
            if !dataspace_addresses.iter().any(|a| a == file) {
                dataspace_addresses.push(file.clone());
            }
        }
        let (table_columns, table_sheets) = if let Some(ref wb) = self.doc.active_table {
            let cols = wb
                .active_sheet(self.doc.active_table_sheet)
                .map(|sh| sh.columns.iter().map(|c| c.key.clone()).collect())
                .unwrap_or_default();
            let sheets = wb.sheets.iter().map(|s| s.name.clone()).collect();
            (cols, sheets)
        } else {
            (Vec::new(), Vec::new())
        };
        let comfy_workflows: Vec<String> = workflows_for_role(&self.comfy.workflows, WorkflowRole::Create)
            .into_iter()
            .map(|w| w.stem)
            .collect();
        let comfy_edit_workflows: Vec<String> =
            workflows_for_role(&self.comfy.workflows, WorkflowRole::Edit)
                .into_iter()
                .map(|w| w.stem)
                .collect();
        let comfy_pose_workflows: Vec<String> =
            workflows_for_role(&self.comfy.workflows, WorkflowRole::Pose)
                .into_iter()
                .map(|w| w.stem)
                .collect();
        let comfy_inpaint_workflows: Vec<String> =
            workflows_for_role(&self.comfy.workflows, WorkflowRole::Inpaint)
                .into_iter()
                .map(|w| w.stem)
                .collect();
        let comfy_cutout_workflows: Vec<String> =
            workflows_for_role(&self.comfy.workflows, WorkflowRole::Cutout)
                .into_iter()
                .map(|w| w.stem)
                .collect();
        let comfy_upscale_workflows: Vec<String> =
            workflows_for_role(&self.comfy.workflows, WorkflowRole::Upscale)
                .into_iter()
                .map(|w| w.stem)
                .collect();
        let ctx = CommandRuntimeContext {
            workspace_files: &workspace_files,
            dataspace_addresses: &dataspace_addresses,
            table_columns: &table_columns,
            table_sheets: &table_sheets,
            comfy_workflows: &comfy_workflows,
            comfy_edit_workflows: &comfy_edit_workflows,
            comfy_pose_workflows: &comfy_pose_workflows,
            comfy_inpaint_workflows: &comfy_inpaint_workflows,
            comfy_cutout_workflows: &comfy_cutout_workflows,
            comfy_upscale_workflows: &comfy_upscale_workflows,
        };
        f(&ctx)
    }

    pub(crate) fn inspect_active_command_signature(
        &self,
        prompt: &str,
        cursor: usize,
    ) -> Option<ActiveSignatureHelp> {
        if self.workspace.editing_file.is_some() {
            return None;
        }
        self.with_command_runtime_context(|rt| inspect_command_at_cursor(prompt, cursor, rt))
    }

    /// Executes a single Rust-validated LLM `jinrai-action` command cleanly.
    pub(crate) fn execute_validated_llm_action(
        &mut self,
        action: &ValidatedLlmAction,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> bool {
        let args = action
            .command_line
            .strip_prefix(action.cmd)
            .unwrap_or("")
            .trim();
        match action.cmd {
            "/go" => {
                self.navigate_to_dataspace_address(args, false, window, cx);
                true
            }
            "/pin" => {
                self.handle_pin_slash_command(args, cx);
                true
            }
            "/chart" => {
                self.run_chart_command(args, window, cx);
                true
            }
            "/filter" => {
                self.set_table_filter_query(args, window, cx);
                true
            }
            "/export" => {
                let msg = match self.run_unified_export_command(args, window, cx) {
                    Ok(m) | Err(m) => m,
                };
                self.status_text = SharedString::from(msg);
                cx.notify();
                true
            }
            "/deck" => {
                self.handle_deck_slash_command(args, window, cx);
                true
            }
            "/spark" => {
                let cat = SparkCategory::parse(args);
                self.run_offline_spark_turn(cat, window, cx);
                true
            }
            "/moodboard" => {
                self.handle_board_slash_command(args, window, cx);
                true
            }
            "/grammar" => {
                match parse_grammar_args(args) {
                    GrammarCommand::SetEnabled(on) => {
                        if self.prompt.grammar_enabled != on {
                            self.toggle_grammar(cx);
                        }
                    }
                    GrammarCommand::SetMode(mode) => self.set_grammar_mode(mode, true, cx),
                    GrammarCommand::SetDialect(dialect) => self.set_grammar_dialect(dialect, cx),
                    GrammarCommand::IgnoreRule(rule) => self.ignore_grammar_rule(&rule, cx),
                    GrammarCommand::ResetIgnored => self.reset_ignored_grammar_rules(cx),
                    GrammarCommand::SetAutocorrect(on) => self.set_autocorrect(on, cx),
                    GrammarCommand::ResetAnalytics => self.reset_writing_analytics(cx),
                    _ => {}
                }
                true
            }
            "/preflight" => {
                if let Some(w) = window {
                    let _ = self.run_preflight_check(false, w, cx);
                } else {
                    self.prompt.preflight_open = true;
                    cx.notify();
                }
                true
            }
            "/radar" => {
                let banned = self
                    .workspace
                    .dir
                    .as_deref()
                    .and_then(read_style_guide)
                    .map(|sg| parse_style_guide_banned_words(&sg))
                    .unwrap_or_default();
                let txt = self.doc.content.to_string();
                let report = analyze_prose(&txt, &banned);
                self.status_text = SharedString::from(format!(
                    "Prose Radar: {} words • {} sentences • {} echoes",
                    report.word_count,
                    report.sentence_count,
                    report.echoes.len()
                ));
                cx.notify();
                true
            }
            _ => false,
        }
    }

    /// Extracts Rust-validated `jinrai-action` blocks from an assistant reply:
    /// - Strictly non-destructive view actions (`auto_executable == true`) execute immediately.
    /// - File-writing actions (`auto_executable == false`, e.g. `/export`, `/moodboard`) are queued
    ///   in `self.results.pending_llm_actions` for 1-click user confirmation.
    pub(crate) fn apply_validated_llm_actions_from_reply(
        &mut self,
        reply: &str,
        mut window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let actions = self
            .with_command_runtime_context(|rt| extract_validated_llm_actions(reply, rt));
        if actions.is_empty() {
            return;
        }
        let mut auto_ran: Vec<String> = Vec::new();
        let mut confirm_queue: Vec<ValidatedLlmAction> = Vec::new();
        for act in actions {
            if act.auto_executable {
                if self.execute_validated_llm_action(&act, window.as_deref_mut(), cx) {
                    auto_ran.push(act.command_line.clone());
                }
            } else {
                confirm_queue.push(act);
            }
        }
        if !confirm_queue.is_empty() {
            self.results.pending_llm_actions = confirm_queue;
        }
        if !auto_ran.is_empty() {
            self.status_text = SharedString::from(format!(
                "Smart action ran: {}",
                auto_ran.join(" • ")
            ));
        }
        cx.notify();
    }

    pub(crate) fn on_prompt_changed(&mut self, cx: &mut Context<Self>) {
        self.workspace.edit_commit_error = None;
        let (prompt, cursor) = {
            let ed = self.prompt.input.read(cx);
            (ed.value().to_string(), ed.cursor())
        };
        self.sync_editor_underlines(cx);
        self.schedule_grammar_check(cx);
        if let Some(cur) = self.prompt.history_cursor
            && self
                .prompt.history
                .get(cur)
                .map(String::as_str)
                != Some(prompt.as_str())
        {
            self.prompt.history_cursor = None;
        }
        if self.workspace.editing_file.is_some() {
            self.prompt.slash_matches.clear();
            self.prompt.active_signature_help = None;
            self.prompt.ghost_suggestion = None;
            if self.workspace.editing_snippet.is_none() {
                self.doc.content = SharedString::from(prompt);
                self.prompt.doc_preview_debounce_seq =
                    self.prompt.doc_preview_debounce_seq.wrapping_add(1);
                let seq = self.prompt.doc_preview_debounce_seq;
                if cfg!(test) {
                    self.sync_doc_views(None, cx);
                } else {
                    cx.spawn(async move |this, cx| {
                        cx.background_executor()
                            .timer(Duration::from_millis(120))
                            .await;
                        let _ = this.update(cx, |app, cx| {
                            if app.prompt.doc_preview_debounce_seq == seq
                                && app.workspace.editing_file.is_some()
                                && app.workspace.editing_snippet.is_none()
                            {
                                app.sync_doc_views(None, cx);
                                cx.notify();
                            }
                        });
                    })
                    .detach();
                }
            }
            cx.notify();
            return;
        }
        // Unified `/` + `Ctrl+K` command popover replaces the legacy main-prompt SlashPopup.
        self.prompt.slash_matches.clear();
        self.prompt.slash_selected_idx = 0;
        self.prompt.active_signature_help = self.inspect_active_command_signature(&prompt, cursor);

        let spell_suggs = if self.prompt.predictive_popup_open {
            self.spell_suggestions_for_cursor(&prompt, cursor, true)
        } else {
            Vec::new()
        };
        let dict_suggs = self.dict_completions_for_cursor(&prompt, cursor, 10);
        let active_doc_structs = self.doc_structures_for_prompt_cursor(&prompt, cursor);
        let pctx = PredictiveContext {
            prompt: &prompt,
            cursor: Some(cursor),
            history: &self.prompt.history,
            session_vocab: &self.prompt.session_vocab,
            workspace_docs: if self.layout.doc_col_open {
                &self.prompt.cached_workspace_docs
            } else {
                &[]
            },
            doc_structures: &active_doc_structs,
            comfy_images: if self.comfy.diffusion_enabled {
                &self.prompt.cached_comfy_images
            } else {
                &[]
            },
            spell_suggestions: &spell_suggs,
            dict_completions: &dict_suggs,
        };
        let on_multiline_slash_header = self
            .prompt
            .active_signature_help
            .as_ref()
            .is_some_and(|sig| {
                find_command_schema(sig.cmd).is_some_and(jinrai_core::CommandSchema::body_on_newline)
            })
            && !prompt[..cursor.min(prompt.len())].contains('\n');
        let in_slash_cmd_token = prompt.trim_start().starts_with('/')
            && !prompt.trim_start().contains(char::is_whitespace);
        self.prompt.ghost_suggestion = if on_multiline_slash_header || in_slash_cmd_token {
            // Slash command discovery routes exclusively through the unified `/` + `Ctrl+K`
            // popover and docked `/cmd` header — never legacy inline `/command` ghost text.
            None
        } else if cursor >= prompt.len() {
            compute_ghost_suggestion(&pctx)
                .filter(|g| g.source != SuggestionSource::SlashCommand)
        } else {
            None
        };
        if self.prompt.predictive_popup_open {
            if prompt.trim_start().starts_with('/') {
                self.prompt.predictive_popup_open = false;
                self.prompt.predictive_items.clear();
                self.prompt.predictive_selected_idx = 0;
            } else {
                let mut merged: Vec<CompletionItem> = Vec::new();
                for item in suggest_completions(&pctx, 10) {
                    if item.source == SuggestionSource::SlashCommand {
                        continue;
                    }
                    if !merged.iter().any(|m| m.full_text == item.full_text) {
                        merged.push(item);
                    }
                }
                merged.truncate(12);
                self.prompt.predictive_items = merged;
                if self.prompt.predictive_items.is_empty() {
                    self.prompt.predictive_popup_open = false;
                    self.prompt.predictive_selected_idx = 0;
                } else {
                    self.prompt.predictive_selected_idx = self
                        .prompt.predictive_selected_idx
                        .min(self.prompt.predictive_items.len() - 1);
                }
            }
        }
        cx.notify();
    }


    pub(crate) fn open_history_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Context-aware Ctrl+R: in Vim Normal mode with Prompt focused, perform Vim Redo!
        if !self.prompt.history_popup_open
            && self.prompt.vim_enabled
            && self.prompt.vim.mode == VimMode::Normal
            && self.prompt.input.read(cx).focus_handle(cx).is_focused(window)
        {
            self.perform_vim_redo(window, cx);
            return;
        }
        // Pressing Ctrl+R while already open advances to the next older match (bash/fish style)
        if self.prompt.history_popup_open {
            if !self.prompt.history_matches.is_empty() {
                self.prompt.history_selected_idx =
                    (self.prompt.history_selected_idx + 1) % self.prompt.history_matches.len();
                cx.notify();
            }
            return;
        }
        self.prompt.slash_matches.clear();
        self.reload_session_prompt_intelligence();
        if self.prompt.history.is_empty() {
            self.status_text = SharedString::from("No prompt history yet in this session");
            cx.notify();
            return;
        }
        self.prompt.history_popup_open = true;
        self.prompt.history_selected_idx = 0;
        self.prompt.history_search_input.update(cx, |inp, cx| {
            inp.set_value("", window, cx);
            inp.focus(window, cx);
        });
        self.recompute_history_matches(cx);
    }


    pub(crate) fn handle_history_keydown(
        &mut self,
        ev: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.prompt.history_popup_open || self.overlays.pending_clear_history.is_some() {
            return;
        }
        // `down`, `up`, `enter`, `tab`, `escape` are owned exclusively by the root
        // `ActivePopover` router (`main.rs`), and `Shift+Delete`/`Shift+Backspace` is owned by
        // root `capture_key_down` so they never double-fire or bleed through.
        // Only handle Emacs-style Ctrl+N/R/P chords here.
        let key = ev.keystroke.key.as_str();
        let ctrl = ev.keystroke.modifiers.control;
        if ctrl && (key == "n" || key == "r") {
            if !self.prompt.history_matches.is_empty() {
                self.prompt.history_selected_idx =
                    (self.prompt.history_selected_idx + 1) % self.prompt.history_matches.len();
                self.prompt
                    .history_scroll
                    .scroll_to_item(self.prompt.history_selected_idx);
                cx.notify();
            }
            cx.stop_propagation();
        } else if ctrl && key == "p" {
            if !self.prompt.history_matches.is_empty() {
                let len = self.prompt.history_matches.len();
                self.prompt.history_selected_idx = (self.prompt.history_selected_idx + len - 1) % len;
                self.prompt
                    .history_scroll
                    .scroll_to_item(self.prompt.history_selected_idx);
                cx.notify();
            }
            cx.stop_propagation();
        }
    }


    pub(crate) fn recompute_history_matches(&mut self, cx: &mut Context<Self>) {
        let q = self.prompt.history_search_input.read(cx).value().to_string();
        self.prompt.history_matches = search_prompt_history(&self.prompt.history, &q, 60);
        self.prompt.history_selected_idx = 0;
        self.prompt.history_scroll.scroll_to_item(0);
        cx.notify();
    }


    pub(crate) fn accept_history_item(&mut self, idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(chosen) = self.prompt.history_matches.get(idx).cloned() {
            self.prompt.history_popup_open = false;
            self.prompt.history_cursor = None;
            if chosen.trim_start().starts_with('/')
                && self.prime_prompt_from_slash_text(&chosen, true, window, cx)
            {
                self.status_text = SharedString::from("Loaded command from history");
                cx.notify();
                return;
            }
            self.set_prompt_text_at_end(chosen, true, window, cx);
            self.on_prompt_changed(cx);
            self.sync_vim_cursor(cx);
            self.status_text = SharedString::from("Loaded prompt from history");
            cx.notify();
        }
    }


    pub(crate) fn accept_selected_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.prompt.history_popup_open && !self.prompt.history_matches.is_empty() {
            self.accept_history_item(self.prompt.history_selected_idx, window, cx);
        }
    }

    pub(crate) fn delete_history_item_at(
        &mut self,
        idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(entry) = self.prompt.history_matches.get(idx).cloned() else {
            return;
        };
        let sid = self.active_session_id.clone();
        if !self.store.is_prompt_history_seeded(&sid).unwrap_or(false) {
            let _ = self
                .store
                .seed_prompt_history_from_turns(&sid, &self.prompt.history);
        }
        let _ = self.store.delete_prompt_history_entry(&sid, &entry);
        let prev_sel = self.prompt.history_selected_idx;
        self.reload_session_prompt_intelligence();
        let q = self.prompt.history_search_input.read(cx).value().to_string();
        self.prompt.history_matches = search_prompt_history(&self.prompt.history, &q, 60);
        self.prompt.history_selected_idx = if self.prompt.history_matches.is_empty() {
            0
        } else {
            prev_sel.min(self.prompt.history_matches.len() - 1)
        };
        self.prompt
            .history_scroll
            .scroll_to_item(self.prompt.history_selected_idx);
        if self.prompt.history_popup_open {
            self.prompt
                .history_search_input
                .update(cx, |inp, cx| inp.focus(window, cx));
        }
        self.status_text = SharedString::from("Removed entry from prompt history");
        cx.notify();
    }

    pub(crate) fn request_clear_prompt_history(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let unique_count = search_prompt_history(&self.prompt.history, "", usize::MAX).len();
        if unique_count == 0 {
            return;
        }
        self.overlays.pending_clear_history = Some((self.active_session_name(), unique_count));
        self.root_focus_handle.focus(window, cx);
        cx.notify();
    }

    pub(crate) fn cancel_clear_prompt_history(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlays.pending_clear_history.take().is_some() {
            if self.prompt.history_popup_open {
                self.prompt
                    .history_search_input
                    .update(cx, |inp, cx| inp.focus(window, cx));
            } else {
                self.focus_after_overlay(window, cx);
            }
            cx.notify();
        }
    }

    pub(crate) fn confirm_clear_prompt_history(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((sess_name, count)) = self.overlays.pending_clear_history.take() else {
            return;
        };
        let sid = self.active_session_id.clone();
        match self.store.clear_prompt_history(&sid) {
            Ok(_) => {
                self.prompt.history.clear();
                self.prompt.history_matches.clear();
                self.prompt.history_cursor = None;
                self.prompt.history_saved_draft.clear();
                self.prompt.history_selected_idx = 0;
                self.prompt.history_popup_open = false;
                self.prompt.session_vocab =
                    extract_session_vocab(&self.turns, &self.prompt.history, 300);
                self.refresh_predictive_sources();
                self.focus_after_overlay(window, cx);
                self.status_text = SharedString::from(format!(
                    "Cleared prompt history for \"{sess_name}\" ({count} {} removed)",
                    if count == 1 { "entry" } else { "entries" }
                ));
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Clear history failed: {err}"));
            }
        }
        cx.notify();
    }


    pub(crate) fn step_history(&mut self, older: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.prompt.history.is_empty() {
            return;
        }
        let len = self.prompt.history.len();
        if older {
            let next_idx = match self.prompt.history_cursor {
                None => {
                    self.prompt.history_saved_draft = self.prompt.input.read(cx).value().to_string();
                    len - 1
                }
                Some(0) => 0,
                Some(i) => i - 1,
            };
            self.prompt.history_cursor = Some(next_idx);
            let text = self.prompt.history[next_idx].clone();
            self.set_prompt_text_at_end(text, false, window, cx);
            self.on_prompt_changed(cx);
        } else if let Some(cur) = self.prompt.history_cursor {
            if cur + 1 < len {
                let next_idx = cur + 1;
                self.prompt.history_cursor = Some(next_idx);
                let text = self.prompt.history[next_idx].clone();
                self.set_prompt_text_at_end(text, false, window, cx);
            } else {
                self.prompt.history_cursor = None;
                let restored = std::mem::take(&mut self.prompt.history_saved_draft);
                self.set_prompt_text_at_end(restored, false, window, cx);
            }
            self.on_prompt_changed(cx);
        }
    }


    /// Returns true when the Prompt caret sits at a standalone command-trigger boundary:
    /// empty/whitespace before AND empty/whitespace after (shared by `/` and `Ctrl+Space` so
    /// mid-word slashes like `and/or`, `2026/12/31`, or URLs stay untouched plain text).
    pub(crate) fn is_prompt_command_trigger_boundary(&self, cx: &Context<Self>) -> bool {
        let vim_normal = self.prompt.vim_enabled && self.prompt.vim.mode != VimMode::Insert;
        if vim_normal
            || self.workspace.editing_file.is_some()
            || self.doc.active_table_editor.is_some()
        {
            return false;
        }
        let ed = self.prompt.input.read(cx);
        if !ed.selected_range().is_empty() {
            return false;
        }
        let prompt = ed.value().to_string();
        let cur = ed.cursor().min(prompt.len());
        let prev_ws = cur == 0
            || prompt[..cur]
                .chars()
                .next_back()
                .is_some_and(char::is_whitespace);
        let next_ws = cur >= prompt.len()
            || prompt[cur..]
                .chars()
                .next()
                .is_some_and(char::is_whitespace);
        prev_ws && next_ws
    }

    pub(crate) fn open_floating_completions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Strict separation (Option A): `Ctrl+Space` is exclusively for text/spelling/grammar/doc/image
        // completions — never opening the Command Popover or legacy slash-command autocomplete
        // (commands are triggered exclusively via `/`, `Ctrl+K`, or Vim `:`).
        if self.prompt.command_palette_open {
            return;
        }
        self.prompt.history_popup_open = false;
        self.prompt.slash_matches.clear();
        self.refresh_predictive_sources();
        let (prompt, cursor) = {
            let ed = self.prompt.input.read(cx);
            (ed.value().to_string(), ed.cursor())
        };
        let spell_suggs = self.spell_suggestions_for_cursor(&prompt, cursor, true);
        let dict_suggs = self.dict_completions_for_cursor(&prompt, cursor, 10);
        let active_doc_structs = self.doc_structures_for_prompt_cursor(&prompt, cursor);
        let pctx = PredictiveContext {
            prompt: &prompt,
            cursor: Some(cursor),
            history: &self.prompt.history,
            session_vocab: &self.prompt.session_vocab,
            workspace_docs: if self.layout.doc_col_open {
                &self.prompt.cached_workspace_docs
            } else {
                &[]
            },
            doc_structures: &active_doc_structs,
            comfy_images: if self.comfy.diffusion_enabled {
                &self.prompt.cached_comfy_images
            } else {
                &[]
            },
            spell_suggestions: &spell_suggs,
            dict_completions: &dict_suggs,
        };
        let mut items: Vec<CompletionItem> = suggest_completions(&pctx, 10)
            .into_iter()
            .filter(|i| i.source != SuggestionSource::SlashCommand)
            .collect();
        let mut learned_target_word: Option<String> = None;
        if !spell_suggs.is_empty() {
            let (_, _, raw_tok) = token_at_cursor(&prompt, cursor);
            let core = raw_tok
                .trim_matches(|c: char| !(c.is_alphabetic() || c == '\'' || c == '’'));
            if core.chars().count() >= 2 {
                learned_target_word = Some(core.to_string());
            }
        }

        // If cursor is on a grammar or Comfy lint issue, prioritize its fixes + Mute rule action.
        let mut mute_grammar_rule: Option<String> = None;
        if self.prompt.grammar_enabled || !self.prompt.grammar_issues.is_empty() {
            let grammar_items = self.grammar_completions_for_cursor(&prompt, cursor);
            if !grammar_items.is_empty() {
                if let Some(issue) = self.grammar_issue_at_offset(cursor) {
                    mute_grammar_rule = Some(issue.rule_name);
                }
                let mut merged = grammar_items;
                merged.extend(items);
                merged.truncate(12);
                items = merged;
            }
        }

        // Recent-typo auto-targeting: if cursor isn't on a misspelling or grammar note
        // (e.g. you typed 2-3 words past a typo on the current line), surface fixes for
        // that most recent misspelling right at the top and keep your caret where you are!
        if spell_suggs.is_empty() && mute_grammar_rule.is_none() && self.prompt.spell_enabled {
            let line_start = prompt[..cursor].rfind('\n').map_or(0, |i| i + 1);
            let search_floor = cursor.saturating_sub(96).max(line_start);
            let recent_typo: Option<(std::ops::Range<usize>, String, Vec<String>)> =
                if let Ok(checker) = self.prompt.spell_checker.lock()
                    && checker.has_dictionary()
                {
                    let bad_ranges = checker.check_text(&prompt);
                    bad_ranges
                        .into_iter()
                        .rev()
                        .find(|r| r.end <= cursor && r.start >= search_floor)
                        .and_then(|r| {
                            let bad = prompt.get(r.clone())?.to_string();
                            let suggs = checker.suggest(&bad, 5);
                            (!suggs.is_empty()).then_some((r, bad, suggs))
                        })
                } else {
                    None
                };

            if let Some((range, bad_word, suggs)) = recent_typo {
                learned_target_word = Some(bad_word.clone());
                let mut recent_items: Vec<CompletionItem> = suggs
                    .into_iter()
                    .map(|s| {
                        let mut full_text = String::with_capacity(prompt.len() + s.len());
                        full_text.push_str(&prompt[..range.start]);
                        full_text.push_str(&s);
                        full_text.push_str(&prompt[range.end..]);
                        let delta = s.len() as isize - (range.end - range.start) as isize;
                        let cursor_after = (cursor as isize + delta).clamp(0, full_text.len() as isize) as usize;
                        CompletionItem {
                            label: format!("{s}  (fixes \"{bad_word}\")"),
                            full_text,
                            cursor_after,
                            ghost_suffix: String::new(),
                            source: SuggestionSource::Spelling,
                        }
                    })
                    .collect();
                recent_items.extend(items);
                recent_items.truncate(12);
                items = recent_items;
            }
        }

        if let Some(word) = learned_target_word {
            if self.workspace.dir.is_some() {
                items.push(CompletionItem {
                    label: format!("Add \"{word}\" to Project Dict (.jinrai/dictionary.txt)"),
                    full_text: format!("__JINRAI_LEARN_WS__:{word}"),
                    cursor_after: cursor,
                    ghost_suffix: String::new(),
                    source: SuggestionSource::Spelling,
                });
            }
            items.push(CompletionItem {
                label: format!("Add \"{word}\" to Global Dictionary"),
                full_text: format!("__JINRAI_LEARN__:{word}"),
                cursor_after: cursor,
                ghost_suffix: String::new(),
                source: SuggestionSource::Spelling,
            });
            items.push(CompletionItem {
                label: format!("Ignore \"{word}\" for this Session"),
                full_text: format!("__JINRAI_IGNORE_SESSION__:{word}"),
                cursor_after: cursor,
                ghost_suffix: String::new(),
                source: SuggestionSource::Spelling,
            });
        }
        if let Some(rule) = mute_grammar_rule {
            if rule == RULE_WORD_ECHO {
                let lex_key = if cfg!(target_os = "macos") {
                    "⌘⌥L"
                } else {
                    "Alt+L"
                };
                items.push(CompletionItem {
                    label: format!("Open in Lexicon for Synonyms ({lex_key})"),
                    full_text: "__JINRAI_LEXICON__".to_string(),
                    cursor_after: cursor,
                    ghost_suffix: String::new(),
                    source: SuggestionSource::Grammar,
                });
            }
            items.push(CompletionItem {
                label: format!("Mute grammar rule ({rule})"),
                full_text: format!("__JINRAI_MUTE_GRAMMAR__:{rule}"),
                cursor_after: cursor,
                ghost_suffix: String::new(),
                source: SuggestionSource::Grammar,
            });
        }

        if items.is_empty() {
            self.prompt.predictive_popup_open = false;
            self.prompt.predictive_items.clear();
            self.status_text = SharedString::from("No predictive completions for current input");
        } else {
            self.prompt.predictive_items = items;
            self.prompt.predictive_selected_idx = 0;
            self.prompt.predictive_popup_open = true;
            self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
        }
        cx.notify();
    }


    pub(crate) fn accept_predictive_item(&mut self, idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(item) = self.prompt.predictive_items.get(idx).cloned() {
            self.prompt.predictive_popup_open = false;
            self.prompt.predictive_items.clear();
            self.prompt.predictive_selected_idx = 0;
            if let Some(word) = item.full_text.strip_prefix("__JINRAI_LEARN_WS__:") {
                self.learn_workspace_word_string(word, cx);
                self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                cx.notify();
                return;
            }
            if let Some(word) = item.full_text.strip_prefix("__JINRAI_LEARN__:") {
                self.learn_word_string(word, cx);
                self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                cx.notify();
                return;
            }
            if let Some(word) = item.full_text.strip_prefix("__JINRAI_IGNORE_SESSION__:") {
                self.ignore_session_word_string(word, cx);
                self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                cx.notify();
                return;
            }
            if item.full_text == "__JINRAI_LEXICON__" {
                self.open_lexicon_at_cursor(window, cx);
                return;
            }
            if let Some(rule) = item.full_text.strip_prefix("__JINRAI_MUTE_GRAMMAR__:") {
                self.ignore_grammar_rule(rule, cx);
                self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                cx.notify();
                return;
            }
            if item.source == SuggestionSource::SlashCommand
                && let Some((spec, _)) = parse_slash_command(&item.full_text)
            {
                self.prompt.input.update(cx, |ed, cx| {
                    ed.set_value("", window, cx);
                    ed.set_selections(vec![(0..0, false)], cx);
                });
                self.arm_command_in_action_row(spec.cmd, true, window, cx);
                return;
            }
            if item.source == SuggestionSource::Spelling {
                let (old_text, old_cursor) = {
                    let ed = self.prompt.input.read(cx);
                    (ed.value().to_string(), ed.cursor())
                };
                let (_, _, old_tok) = token_at_cursor(&old_text, old_cursor);
                let old_word =
                    old_tok.trim_matches(|c: char| !(c.is_alphabetic() || c == '\'' || c == '’'));
                let new_word = item
                    .label
                    .trim_matches(|c: char| !(c.is_alphabetic() || c == '\'' || c == '’'));
                if !old_word.is_empty() && !new_word.is_empty() {
                    self.record_accepted_typo_pair(old_word, new_word);
                }
            }
            self.prompt.suppress_next_autocorrect = true;
            self.set_prompt_text_at(item.full_text, item.cursor_after, true, window, cx);
            self.prompt.suppress_next_autocorrect = false;
            self.on_prompt_changed(cx);
            self.sync_vim_cursor(cx);
            cx.notify();
        }
    }


    pub(crate) fn handle_predictive_keydown(
        &mut self,
        ev: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.prompt.predictive_popup_open {
            return false;
        }
        // `down`, `up`, `left`, `right`, `enter`, `tab`, `escape` are owned exclusively by
        // the root `ActivePopover` router (`main.rs`) so they never bleed into the editor or
        // double-fire. Only handle Emacs-style Ctrl+N/P chords here.
        let key = ev.keystroke.key.as_str();
        let ctrl = ev.keystroke.modifiers.control;
        let len = self.prompt.predictive_items.len();
        if ctrl && key == "n" {
            if len > 0 {
                self.prompt.predictive_selected_idx = (self.prompt.predictive_selected_idx + 1) % len;
                self.prompt
                    .predictive_scroll
                    .scroll_to_item(self.prompt.predictive_selected_idx);
                cx.notify();
            }
            cx.stop_propagation();
            return true;
        }
        if ctrl && key == "p" {
            if len > 0 {
                self.prompt.predictive_selected_idx = (self.prompt.predictive_selected_idx + len - 1) % len;
                self.prompt
                    .predictive_scroll
                    .scroll_to_item(self.prompt.predictive_selected_idx);
                cx.notify();
            }
            cx.stop_propagation();
            return true;
        }
        false
    }


    pub(crate) fn toggle_spellcheck(&mut self, cx: &mut Context<Self>) {
        self.prompt.spell_enabled = !self.prompt.spell_enabled;
        let checker = if self.prompt.spell_enabled {
            Some(GpuSpellChecker {
                inner: self.prompt.spell_checker.clone(),
                learned_typos: self.prompt.learned_typo_pairs.clone(),
            })
        } else {
            None
        };
        self.prompt.input.update(cx, |ed, cx| {
            if let Some(c) = checker {
                ed.set_spell_checker(Some(Rc::new(c)), cx);
            } else {
                ed.set_spell_checker(None, cx);
            }
        });
        self.sync_editor_underlines(cx);
        self.persist_config();
        let uses_hunspell = self
            .prompt.spell_checker
            .lock()
            .map(|c| c.uses_hunspell())
            .unwrap_or(false);
        let spell_key = if cfg!(target_os = "macos") {
            "⌘⌥⇧S"
        } else {
            "Alt+Shift+S"
        };
        self.status_text = SharedString::from(if self.prompt.spell_enabled {
            if uses_hunspell {
                format!("Spellcheck ON ({spell_key} • Unified dictionary + Hunspell)")
            } else {
                format!("Spellcheck ON ({spell_key} • Built-in English dictionary + Lexicon)")
            }
        } else {
            format!("Spellcheck OFF ({spell_key} to re-enable)")
        });
        cx.notify();
    }

    pub(crate) fn toggle_grammar(&mut self, cx: &mut Context<Self>) {
        self.prompt.grammar_enabled = !self.prompt.grammar_enabled;
        self.persist_config();
        if self.prompt.grammar_enabled {
            self.run_grammar_check_now(false, cx);
            self.status_text = SharedString::from(format!(
                "Grammar ON ({} • {} • /grammar light|standard|strict|off)",
                self.prompt.grammar_mode.label(),
                self.prompt.grammar_dialect.label()
            ));
        } else {
            self.clear_grammar_diagnostics(cx);
            self.status_text = SharedString::from("Grammar OFF (quiet canvas)");
        }
        cx.notify();
    }

    pub(crate) fn set_grammar_mode(
        &mut self,
        mode: GrammarMode,
        enable_if_off: bool,
        cx: &mut Context<Self>,
    ) {
        self.prompt.grammar_mode = mode;
        if enable_if_off {
            self.prompt.grammar_enabled = true;
        }
        self.persist_config();
        if self.prompt.grammar_enabled {
            self.run_grammar_check_now(false, cx);
        }
        self.status_text = SharedString::from(format!(
            "Grammar mode: {} — {}",
            mode.label(),
            mode.description()
        ));
        cx.notify();
    }

    pub(crate) fn cycle_grammar_mode(&mut self, cx: &mut Context<Self>) {
        let next = self.prompt.grammar_mode.next();
        self.set_grammar_mode(next, true, cx);
    }

    pub(crate) fn set_grammar_dialect(&mut self, dialect: GrammarDialect, cx: &mut Context<Self>) {
        self.prompt.grammar_dialect = dialect;
        if let Ok(mut g) = self.prompt.grammar_checker.lock() {
            g.set_dialect(dialect);
        }
        self.persist_config();
        if self.prompt.grammar_enabled {
            self.run_grammar_check_now(false, cx);
        }
        self.status_text = SharedString::from(format!("Grammar dialect: {}", dialect.label()));
        cx.notify();
    }

    pub(crate) fn ignore_grammar_rule(&mut self, rule_name: &str, cx: &mut Context<Self>) {
        let trimmed = rule_name.trim();
        if trimmed.is_empty() {
            return;
        }
        if !self
            .prompt
            .grammar_ignored_rules
            .iter()
            .any(|r| r.eq_ignore_ascii_case(trimmed))
        {
            self.prompt.grammar_ignored_rules.push(trimmed.to_string());
            self.persist_config();
        }
        let _ = self.store.record_rule_dismissal(trimmed);
        if self.prompt.grammar_enabled || !self.prompt.grammar_issues.is_empty() {
            self.run_grammar_check_now(false, cx);
        }
        self.status_text = SharedString::from(format!(
            "Muted grammar rule `{trimmed}` (restore with `/grammar reset-ignored`)"
        ));
        cx.notify();
    }

    pub(crate) fn reset_ignored_grammar_rules(&mut self, cx: &mut Context<Self>) {
        self.prompt.grammar_ignored_rules.clear();
        self.persist_config();
        if self.prompt.grammar_enabled || self.comfy.diffusion_enabled {
            self.run_grammar_check_now(false, cx);
        }
        self.status_text = SharedString::from("Restored all muted grammar & Comfy lint rules");
        cx.notify();
    }

    pub(crate) fn clear_grammar_diagnostics(&mut self, cx: &mut Context<Self>) {
        self.prompt.grammar_debounce_seq = self.prompt.grammar_debounce_seq.wrapping_add(1);
        self.prompt.grammar_issues.clear();
        self.prompt.grammar_nav_idx = 0;
        self.prompt.grammar_hover = None;
        if let Ok(mut shared) = self.prompt.grammar_issues_shared.lock() {
            shared.clear();
        }
        self.prompt.input.update(cx, |ed, cx| {
            let rope = ed.text().clone();
            if let Some(ds) = ed.diagnostics_mut() {
                ds.reset(&rope);
            }
            cx.notify();
        });
        self.sync_editor_underlines(cx);
    }

    /// Unified underline renderer using `EditorState::set_decorations` (`TextDecoration`), which
    /// `gpui-base` ALWAYS paints even when no tree-sitter syntax highlighter is attached to the
    /// prose editor:
    /// - Red wavy underlines for Hunspell misspellings (`spell_enabled`), quietly suppressing the
    ///   word actively being typed mid-word in Insert mode so `FontRun` boundaries never jitter
    /// - Amber wavy underlines for mechanical grammar catches (`grammar_enabled`)
    /// - Primary/accent wavy underlines for gentle style suggestions (`grammar_enabled`)
    /// Diff-guarded so unchanged ranges never trigger redundant `Editor` re-layouts.
    pub(crate) fn sync_editor_underlines(&mut self, cx: &mut Context<Self>) {
        let theme = cx.theme();
        let danger = theme.danger;
        let warning = theme.warning;
        let info_col = theme.primary;
        let (text, cursor) = {
            let ed = self.prompt.input.read(cx);
            (ed.value().to_string(), ed.cursor())
        };
        let trimmed = text.trim_start();
        let skip_spell = trimmed.is_empty()
            || (!trimmed.contains('\n') && (trimmed.starts_with('/') || trimmed.starts_with(':')));
        let typing_in_insert = !self.prompt.vim_enabled || self.prompt.vim.mode == VimMode::Insert;
        let actively_typing_word = typing_in_insert
            && cursor > 0
            && cursor <= text.len()
            && text.is_char_boundary(cursor)
            && text[..cursor]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '\'' || c == '’');

        let mut spell_ranges: Vec<std::ops::Range<usize>> = Vec::new();
        let mut grammar_ranges: Vec<(std::ops::Range<usize>, GrammarSeverity)> = Vec::new();
        if !skip_spell
            && self.prompt.spell_enabled
            && let Ok(checker) = self.prompt.spell_checker.lock()
        {
            let file_ctx = self.workspace.editing_file.as_deref();
            for range in checker.check_text_for_file(&text, file_ctx) {
                if range.start < range.end && range.end <= text.len() {
                    if actively_typing_word && cursor >= range.start && cursor <= range.end {
                        continue;
                    }
                    spell_ranges.push(range);
                }
            }
        }
        if !trimmed.is_empty()
            && (self.prompt.grammar_enabled || !self.prompt.grammar_issues.is_empty())
        {
            for issue in &self.prompt.grammar_issues {
                if !self.prompt.grammar_enabled && !is_comfy_lint_rule(&issue.rule_name) {
                    continue;
                }
                if issue.byte_range.start < issue.byte_range.end
                    && issue.byte_range.end <= text.len()
                {
                    grammar_ranges.push((issue.byte_range.clone(), issue.severity));
                }
            }
        }
        let personal_cnt = self
            .prompt
            .spell_checker
            .lock()
            .map(|c| {
                c.personal_word_count()
                    + c.workspace_word_count()
                    + c.session_ignored_count()
                    + c.project_term_count()
            })
            .unwrap_or(self.prompt.last_personal_word_count);
        let theme_changed = self.prompt.last_underline_dark_mode != self.layout.dark_mode;
        self.prompt.last_underline_text = text;
        self.prompt.last_underline_cursor = cursor;
        self.prompt.last_personal_word_count = personal_cnt;
        self.prompt.last_underline_count = spell_ranges.len() + grammar_ranges.len();
        self.prompt.last_underline_dark_mode = self.layout.dark_mode;

        if theme_changed || spell_ranges != self.prompt.last_spell_ranges {
            let spell_style = HighlightStyle {
                underline: Some(UnderlineStyle {
                    color: Some(danger),
                    thickness: px(1.5),
                    wavy: true,
                }),
                ..Default::default()
            };
            let spell_decos: Vec<TextDecoration> = spell_ranges
                .iter()
                .cloned()
                .map(|r| TextDecoration::new(r, spell_style))
                .collect();
            self.prompt.last_spell_ranges = spell_ranges;
            self.prompt.spell_decorations.set(spell_decos, cx);
        }

        if theme_changed || grammar_ranges != self.prompt.last_grammar_ranges {
            let grammar_style = HighlightStyle {
                underline: Some(UnderlineStyle {
                    color: Some(warning),
                    thickness: px(1.5),
                    wavy: true,
                }),
                ..Default::default()
            };
            let style_hint_style = HighlightStyle {
                underline: Some(UnderlineStyle {
                    color: Some(info_col),
                    thickness: px(1.5),
                    wavy: true,
                }),
                ..Default::default()
            };
            let grammar_decos: Vec<TextDecoration> = grammar_ranges
                .iter()
                .map(|(r, sev)| {
                    let st = match sev {
                        GrammarSeverity::Grammar => grammar_style,
                        GrammarSeverity::Style => style_hint_style,
                    };
                    TextDecoration::new(r.clone(), st)
                })
                .collect();
            self.prompt.last_grammar_ranges = grammar_ranges;
            self.prompt.grammar_decorations.set(grammar_decos, cx);
        }
    }

    pub(crate) fn handle_popover_resize_move(
        &mut self,
        ev: &MouseMoveEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((kind, edge, start_pos, start_w, start_h)) = self.overlays.popover_resize_drag
        else {
            return false;
        };
        if !ev.dragging() {
            self.finish_popover_resize(cx);
            return true;
        }
        let dx: f32 = (ev.position.x - start_pos.x).into();
        let dy: f32 = (ev.position.y - start_pos.y).into();
        let (min_w, max_w, min_h, max_h) = match kind {
            PopoverResizeKind::History => (380.0, 1080.0, 200.0, 680.0),
            PopoverResizeKind::Predictive => (320.0, 920.0, 180.0, 640.0),
            PopoverResizeKind::Picker(_) => (260.0, 1080.0, 180.0, 680.0),
        };
        let new_w = match edge {
            LexiconResizeEdge::Right
            | LexiconResizeEdge::TopRight
            | LexiconResizeEdge::BottomRight => (start_w + dx).clamp(min_w, max_w),
            LexiconResizeEdge::Top | LexiconResizeEdge::Bottom => start_w,
        };
        let new_h = match edge {
            LexiconResizeEdge::Top | LexiconResizeEdge::TopRight => {
                (start_h - dy).clamp(min_h, max_h)
            }
            LexiconResizeEdge::Bottom | LexiconResizeEdge::BottomRight => {
                (start_h + dy).clamp(min_h, max_h)
            }
            LexiconResizeEdge::Right => start_h,
        };
        match kind {
            PopoverResizeKind::History => self.prompt.history_size = (new_w, new_h),
            PopoverResizeKind::Predictive => self.prompt.predictive_size = (new_w, new_h),
            PopoverResizeKind::Picker(pk) => {
                self.overlays.picker_custom_sizes.insert(pk, (new_w, new_h));
            }
        }
        cx.notify();
        true
    }

    pub(crate) fn select_menu_width(&self, base_px: f32) -> Pixels {
        let scale = (self.config.ui.font_size.clamp(10.0, 28.0) / 14.0).max(1.0);
        px((base_px * scale).round())
    }

    pub(crate) fn finish_popover_resize(&mut self, cx: &mut Context<Self>) {
        if self.overlays.popover_resize_drag.take().is_some() {
            cx.notify();
        }
    }

    pub(crate) fn modal_rect(&self, kind: ModalKind) -> ModalRect {
        self.overlays
            .modal_rects
            .get(&kind)
            .copied()
            .unwrap_or_else(|| kind.default_rect())
    }

    pub(crate) fn modal_bounds_cell(&self, kind: ModalKind) -> Rc<Cell<Bounds<Pixels>>> {
        self.overlays
            .modal_bounds
            .get(&kind)
            .cloned()
            .unwrap_or_else(|| Rc::new(Cell::new(Bounds::default())))
    }

    pub(crate) fn reset_modal_rect(&mut self, kind: ModalKind, cx: &mut Context<Self>) {
        self.overlays.modal_rects.remove(&kind);
        self.overlays.modal_drag = None;
        cx.notify();
    }

    pub(crate) fn start_modal_drag(
        &mut self,
        kind: ModalKind,
        mode: ModalDragMode,
        ev: &MouseDownEvent,
        cx: &mut Context<Self>,
    ) {
        if ev.click_count >= 2 {
            self.reset_modal_rect(kind, cx);
            return;
        }
        let mut rect = self.modal_rect(kind);
        // Capture the live rendered height before vertical resize so dragging never jumps!
        if !matches!(
            mode,
            ModalDragMode::Move | ModalDragMode::ResizeLeft | ModalDragMode::ResizeRight
        ) && rect.height.is_none()
        {
            let measured: f32 = self
                .overlays
                .modal_bounds
                .get(&kind)
                .map(|c| c.get().size.height.into())
                .unwrap_or(0.0);
            rect.height = Some(if measured > 120.0 {
                measured
            } else {
                kind.fallback_height()
            });
        }
        self.overlays.modal_drag = Some(ModalDragState {
            kind,
            mode,
            start_mouse: ev.position,
            start_rect: rect,
        });
        cx.notify();
    }

    pub(crate) fn handle_modal_drag_move(
        &mut self,
        ev: &MouseMoveEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(drag) = self.overlays.modal_drag else {
            return false;
        };
        if !ev.dragging() {
            self.finish_modal_drag(cx);
            return true;
        }
        let mx: f32 = (ev.position.x - drag.start_mouse.x).into();
        let my: f32 = (ev.position.y - drag.start_mouse.y).into();
        let (min_w, max_w, min_h, max_h) = drag.kind.size_limits();
        let sr = drag.start_rect;
        let mut next = sr;

        match drag.mode {
            ModalDragMode::Move => {
                next.dx = (sr.dx + mx).clamp(-1400.0, 1400.0);
                next.dy = (sr.dy + my).clamp(-800.0, 800.0);
            }
            mode => {
                let resizes_right = matches!(
                    mode,
                    ModalDragMode::ResizeRight
                        | ModalDragMode::ResizeTopRight
                        | ModalDragMode::ResizeBottomRight
                );
                let resizes_left = matches!(
                    mode,
                    ModalDragMode::ResizeLeft
                        | ModalDragMode::ResizeTopLeft
                        | ModalDragMode::ResizeBottomLeft
                );
                let resizes_bottom = matches!(
                    mode,
                    ModalDragMode::ResizeBottom
                        | ModalDragMode::ResizeBottomLeft
                        | ModalDragMode::ResizeBottomRight
                );
                let resizes_top = matches!(
                    mode,
                    ModalDragMode::ResizeTop
                        | ModalDragMode::ResizeTopLeft
                        | ModalDragMode::ResizeTopRight
                );

                if resizes_right {
                    let nw = (sr.width + mx).clamp(min_w, max_w);
                    let dw = nw - sr.width;
                    next.width = nw;
                    next.dx = sr.dx + dw * 0.5;
                } else if resizes_left {
                    let nw = (sr.width - mx).clamp(min_w, max_w);
                    let dw = nw - sr.width;
                    next.width = nw;
                    next.dx = sr.dx - dw * 0.5;
                }

                if resizes_bottom || resizes_top {
                    let sh = sr.height.unwrap_or_else(|| drag.kind.fallback_height());
                    if resizes_bottom {
                        let nh = (sh + my).clamp(min_h, max_h);
                        let dh = nh - sh;
                        next.height = Some(nh);
                        next.dy = if drag.kind.is_bottom_anchored() {
                            sr.dy + dh
                        } else {
                            sr.dy + dh * 0.5
                        };
                    } else {
                        let nh = (sh - my).clamp(min_h, max_h);
                        let dh = nh - sh;
                        next.height = Some(nh);
                        next.dy = if drag.kind.is_bottom_anchored() {
                            sr.dy
                        } else {
                            sr.dy - dh * 0.5
                        };
                    }
                }
            }
        }

        self.overlays.modal_rects.insert(drag.kind, next);
        cx.notify();
        true
    }

    pub(crate) fn finish_modal_drag(&mut self, cx: &mut Context<Self>) {
        if self.overlays.modal_drag.take().is_some() {
            cx.notify();
        }
    }

    /// Detects the active ComfyUI prompt-lint profile (`Qwen`, `Moss`, or `Generic`) and whether
    /// the active workflow exposes a negative-prompt node.
    pub(crate) fn active_comfy_lint_profile(&self) -> (ComfyPromptProfile, bool) {
        let active_stem = if !self.comfy.posing_source_images.is_empty() {
            self.comfy
                .pose_override_workflow
                .as_deref()
                .or(self.comfy.active_pose_workflow.as_deref())
        } else if self.comfy.editing_source_image.is_some() {
            self.comfy
                .edit_override_workflow
                .as_deref()
                .or(self.comfy.active_edit_workflow.as_deref())
        } else {
            self.comfy.active_workflow.as_deref()
        }
        .or_else(|| self.comfy.workflows.first().map(|w| w.stem.as_str()));
        let profile = ComfyPromptProfile::from_workflow_name(active_stem);
        let has_neg = active_stem
            .and_then(|stem| self.comfy.workflows.iter().find(|w| w.stem == stem))
            .is_some_and(|wf| wf.info.negative_id.is_some());
        (profile, has_neg)
    }

    pub(crate) fn comfy_lint_active_for_text(&self, text: &str) -> bool {
        let armed_is_comfy = self.prompt.armed_action.as_ref().is_some_and(|a| {
            matches!(
                a.cmd,
                "/create-image"
                    | "/pose-image"
                    | "/edit-image"
                    | "/render-image-prompt"
                    | "/draft-image-prompt"
                    | "/render-image-edit"
                    | "/draft-image-edit"
            )
        });
        !extract_comfy_lint_segments(text, self.comfy.diffusion_enabled || armed_is_comfy)
            .is_empty()
    }

    fn merge_comfy_lint_issues(&self, text: &str, issues: &mut Vec<GrammarIssue>) {
        let (profile, has_neg) = self.active_comfy_lint_profile();
        let armed_is_comfy = self.prompt.armed_action.as_ref().is_some_and(|a| {
            matches!(
                a.cmd,
                "/create-image"
                    | "/pose-image"
                    | "/edit-image"
                    | "/render-image-prompt"
                    | "/draft-image-prompt"
                    | "/render-image-edit"
                    | "/draft-image-edit"
            )
        });
        let armed_is_pose = self
            .prompt
            .armed_action
            .as_ref()
            .is_some_and(|a| a.cmd == "/pose-image");
        let mut comfy_issues = lint_comfy_prompt_draft(
            text,
            self.comfy.diffusion_enabled || armed_is_comfy,
            profile,
            has_neg,
            &self.prompt.grammar_ignored_rules,
        );
        if let Some(pose_issue) = lint_comfy_pose_subject(
            text,
            !self.comfy.posing_source_images.is_empty() || armed_is_pose,
            &self.prompt.grammar_ignored_rules,
        ) {
            comfy_issues.push(pose_issue);
        }
        if comfy_issues.is_empty() {
            return;
        }
        // Let Comfy-specific rules supersede overlapping generic prose diagnostics on the same span
        issues.retain(|existing| {
            !comfy_issues.iter().any(|c| {
                c.byte_range.start < existing.byte_range.end
                    && c.byte_range.end > existing.byte_range.start
            })
        });
        issues.extend(comfy_issues);
        issues.sort_by_key(|i| (i.byte_range.start, i.byte_range.end));
    }

    /// Quiet, debounced background trigger so typing stays completely calm (never chirps mid-word).
    pub(crate) fn schedule_grammar_check(&mut self, cx: &mut Context<Self>) {
        let text = self.prompt.input.read(cx).value().to_string();
        let comfy_active = self.comfy_lint_active_for_text(&text);
        if !self.prompt.grammar_enabled && !comfy_active {
            if !self.prompt.grammar_issues.is_empty() {
                self.clear_grammar_diagnostics(cx);
            }
            return;
        }
        self.prompt.grammar_debounce_seq = self.prompt.grammar_debounce_seq.wrapping_add(1);
        let seq = self.prompt.grammar_debounce_seq;
        if cfg!(test) {
            self.run_grammar_check_now(false, cx);
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(450))
                .await;
            // Snapshot immutable inputs on the UI thread, then run Hunspell + Harper + Editorial +
            // SQLite Lexicon synonym lookups on the background blocking pool (zero UI stalls!).
            let job = this.update(cx, |app, cx| {
                let (cur_text, cur_cursor) = {
                    let ed = app.prompt.input.read(cx);
                    (ed.value().to_string(), ed.cursor())
                };
                let cur_comfy = app.comfy_lint_active_for_text(&cur_text);
                if (!app.prompt.grammar_enabled && !cur_comfy)
                    || app.prompt.grammar_debounce_seq != seq
                {
                    return None;
                }
                Some((
                    app.rt.clone(),
                    cur_text,
                    cur_cursor,
                    app.prompt.grammar_enabled,
                    cur_comfy,
                    app.workspace.editing_file.clone(),
                    app.prompt.grammar_mode,
                    app.prompt.grammar_dialect,
                    app.prompt.grammar_ignored_rules.clone(),
                    app.prompt.workspace_style_baseline.clone(),
                    app.prompt.style_guide_rules.clone(),
                    app.prompt.spell_checker.clone(),
                    app.prompt.grammar_checker.clone(),
                    app.lexicon.db_path.clone(),
                    app.lexicon.store.is_some(),
                    app.lexicon.register,
                    app.workspace.dir.clone(),
                ))
            });
            let Ok(Some((
                rt,
                cur_text,
                cur_cursor,
                grammar_enabled,
                cur_comfy,
                file_ctx,
                mode,
                dialect,
                ignored_rules,
                ws_baseline,
                style_rules,
                spell_arc,
                grammar_arc,
                lex_db_path,
                has_lexicon,
                lex_register,
                ws_dir,
            ))) = job
            else {
                return;
            };
            let bg_issues = rt
                .spawn_blocking(move || {
                    if !grammar_enabled {
                        return Vec::new();
                    }
                    let (personal, spell_ranges, spell_hints, project_typo_map) = spell_arc
                        .lock()
                        .map(|c| {
                            let ranges = c.check_text_for_file(&cur_text, file_ctx.as_deref());
                            let mut pt_map: HashMap<String, ProjectTerm> = HashMap::new();
                            for r in &ranges {
                                if let Some(w) = cur_text.get(r.clone())
                                    && !pt_map.contains_key(w)
                                    && let Some(pt) = c.find_project_typo_match(w)
                                {
                                    pt_map.insert(w.to_string(), pt);
                                }
                            }
                            (c.personal_words(), ranges, c.spell_hints(&cur_text, 32), pt_map)
                        })
                        .unwrap_or_default();
                    let bg_lex = if has_lexicon {
                        LexiconStore::open_readonly(&lex_db_path).ok()
                    } else {
                        None
                    };
                    let lookup_syns = |word: &str| -> Vec<String> {
                        let Some(ref store) = bg_lex else {
                            return Vec::new();
                        };
                        let entry = store.lookup(word, lex_register, ws_dir.as_deref());
                        let mut out: Vec<String> = Vec::new();
                        for sense in &entry.senses {
                            for syn in &sense.synonyms {
                                if !syn.word.eq_ignore_ascii_case(word)
                                    && !out.iter().any(|w| w.eq_ignore_ascii_case(&syn.word))
                                {
                                    out.push(syn.word.clone());
                                    if out.len() >= 3 {
                                        return out;
                                    }
                                }
                            }
                        }
                        for syn in &entry.related_synonyms {
                            if !syn.word.eq_ignore_ascii_case(word)
                                && !out.iter().any(|w| w.eq_ignore_ascii_case(&syn.word))
                            {
                                out.push(syn.word.clone());
                                if out.len() >= 3 {
                                    return out;
                                }
                            }
                        }
                        out
                    };
                    if let Ok(mut checker) = grammar_arc.lock() {
                        checker.set_dialect(dialect);
                        checker.sync_personal_words(personal);
                        checker.check_text_with_editorial_full(
                            &cur_text,
                            mode,
                            &ignored_rules,
                            true,
                            Some(cur_cursor),
                            &spell_hints,
                            ws_baseline.as_ref(),
                            style_rules.as_ref(),
                            file_ctx.as_deref(),
                            &spell_ranges,
                            lookup_syns,
                            |w| project_typo_map.get(w).cloned(),
                        )
                    } else {
                        Vec::new()
                    }
                })
                .await
                .unwrap_or_default();

            let _ = this.update(cx, |app, cx| {
                if app.prompt.grammar_debounce_seq != seq {
                    return;
                }
                let live_text = app.prompt.input.read(cx).value().to_string();
                let mut issues = bg_issues;
                if cur_comfy {
                    app.merge_comfy_lint_issues(&live_text, &mut issues);
                }
                app.apply_computed_grammar_issues(issues, cx);
            });
        })
        .detach();
    }

    fn lookup_lexicon_echo_synonyms(&self, word: &str) -> Vec<String> {
        let Some(ref store) = self.lexicon.store else {
            return Vec::new();
        };
        let entry = store.lookup(word, self.lexicon.register, self.workspace.dir.as_deref());
        let mut out: Vec<String> = Vec::new();
        for sense in &entry.senses {
            for syn in &sense.synonyms {
                if !syn.word.eq_ignore_ascii_case(word)
                    && !out.iter().any(|w| w.eq_ignore_ascii_case(&syn.word))
                {
                    out.push(syn.word.clone());
                    if out.len() >= 3 {
                        return out;
                    }
                }
            }
        }
        for syn in &entry.related_synonyms {
            if !syn.word.eq_ignore_ascii_case(word)
                && !out.iter().any(|w| w.eq_ignore_ascii_case(&syn.word))
            {
                out.push(syn.word.clone());
                if out.len() >= 3 {
                    return out;
                }
            }
        }
        out
    }

    pub(crate) fn check_text_grammar_snapshot(&self, text: &str) -> Vec<GrammarIssue> {
        self.check_text_grammar_snapshot_for_file(text, self.workspace.active_doc.as_deref())
    }

    pub(crate) fn check_text_grammar_snapshot_for_file(
        &self,
        text: &str,
        file_path: Option<&str>,
    ) -> Vec<GrammarIssue> {
        let (personal, spell_ranges, spell_hints, project_typo_map) = self
            .prompt
            .spell_checker
            .lock()
            .map(|c| {
                let ranges = c.check_text_for_file(text, file_path);
                let mut pt_map: HashMap<String, ProjectTerm> = HashMap::new();
                for r in &ranges {
                    if let Some(w) = text.get(r.clone())
                        && !pt_map.contains_key(w)
                        && let Some(pt) = c.find_project_typo_match(w)
                    {
                        pt_map.insert(w.to_string(), pt);
                    }
                }
                (c.personal_words(), ranges, c.spell_hints(text, 32), pt_map)
            })
            .unwrap_or_default();
        let mut issues = if let Ok(mut checker) = self.prompt.grammar_checker.lock() {
            checker.set_dialect(self.prompt.grammar_dialect);
            checker.sync_personal_words(personal);
            checker.check_text_with_editorial_full(
                text,
                self.prompt.grammar_mode,
                &self.prompt.grammar_ignored_rules,
                true,
                None,
                &spell_hints,
                self.prompt.workspace_style_baseline.as_ref(),
                self.prompt.style_guide_rules.as_ref(),
                file_path,
                &spell_ranges,
                |w| self.lookup_lexicon_echo_synonyms(w),
                |w| project_typo_map.get(w).cloned(),
            )
        } else {
            Vec::new()
        };
        if file_path.is_none() {
            self.merge_comfy_lint_issues(text, &mut issues);
        }
        issues
    }

    pub(crate) fn run_grammar_check_now(&mut self, quiet_cursor: bool, cx: &mut Context<Self>) {
        let (text, cursor) = {
            let ed = self.prompt.input.read(cx);
            (ed.value().to_string(), ed.cursor())
        };
        let comfy_active = self.comfy_lint_active_for_text(&text);
        if !self.prompt.grammar_enabled && !comfy_active {
            self.clear_grammar_diagnostics(cx);
            return;
        }
        let mut issues = if self.prompt.grammar_enabled {
            let file_ctx = self.workspace.editing_file.as_deref();
            let (personal, spell_ranges, spell_hints, project_typo_map) = self
                .prompt
                .spell_checker
                .lock()
                .map(|c| {
                    let ranges = c.check_text_for_file(&text, file_ctx);
                    let mut pt_map: HashMap<String, ProjectTerm> = HashMap::new();
                    for r in &ranges {
                        if let Some(w) = text.get(r.clone())
                            && !pt_map.contains_key(w)
                            && let Some(pt) = c.find_project_typo_match(w)
                        {
                            pt_map.insert(w.to_string(), pt);
                        }
                    }
                    (c.personal_words(), ranges, c.spell_hints(&text, 32), pt_map)
                })
                .unwrap_or_default();
            let active_cur = if quiet_cursor { Some(cursor) } else { None };
            if let Ok(mut checker) = self.prompt.grammar_checker.lock() {
                checker.set_dialect(self.prompt.grammar_dialect);
                checker.sync_personal_words(personal);
                checker.check_text_with_editorial_full(
                    &text,
                    self.prompt.grammar_mode,
                    &self.prompt.grammar_ignored_rules,
                    true,
                    active_cur,
                    &spell_hints,
                    self.prompt.workspace_style_baseline.as_ref(),
                    self.prompt.style_guide_rules.as_ref(),
                    file_ctx,
                    &spell_ranges,
                    |w| self.lookup_lexicon_echo_synonyms(w),
                    |w| project_typo_map.get(w).cloned(),
                )
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        };
        if comfy_active {
            self.merge_comfy_lint_issues(&text, &mut issues);
        }
        self.apply_computed_grammar_issues(issues, cx);
    }

    pub(crate) fn apply_computed_grammar_issues(
        &mut self,
        issues: Vec<GrammarIssue>,
        cx: &mut Context<Self>,
    ) {
        self.prompt.grammar_issues = issues.clone();
        // Preserve any open hover card across background debounce refreshes so reading/clicking
        // never gets interrupted mid-hover!
        if let Some(prev_hover) = self.prompt.grammar_hover.clone() {
            match prev_hover {
                EditorHoverIssue::Grammar {
                    byte_range,
                    rule_name,
                    anchor_bounds,
                    ..
                } => {
                    if let Some((new_idx, _)) = self
                        .prompt
                        .grammar_issues
                        .iter()
                        .enumerate()
                        .find(|(_, i)| i.rule_name == rule_name && i.byte_range == byte_range)
                    {
                        self.prompt.grammar_hover = Some(EditorHoverIssue::Grammar {
                            issue_idx: new_idx,
                            byte_range,
                            rule_name,
                            anchor_bounds,
                        });
                    } else {
                        self.prompt.grammar_hover = None;
                        self.prompt.grammar_hover_card_bounds.set(Bounds::default());
                    }
                }
                EditorHoverIssue::Spelling { .. } => {
                    // Keep active spelling hover card alive until user acts or moves away.
                }
            }
        }
        if self.prompt.grammar_nav_idx >= self.prompt.grammar_issues.len() {
            self.prompt.grammar_nav_idx = 0;
        }
        if let Ok(mut shared) = self.prompt.grammar_issues_shared.lock() {
            *shared = issues.clone();
        }

        // Keep gpui-component's native EditorState diagnostics empty: its built-in DiagnosticPopover
        // mounts as a non-absolute flex child inside Editor's `h_flex().gap(gap_x)`, shrinking the
        // text viewport by `gap_x` on hover and causing the whole text block to reflow/shift.
        // Instead, Jinrai paints wavy grammar underlines via `grammar_decorations` and renders its
        // own truly floating `deferred(anchored(...))` grammar hover popover at the root layer.
        self.prompt.input.update(cx, |ed, cx| {
            let rope = ed.text().clone();
            if let Some(ds) = ed.diagnostics_mut() {
                if !ds.is_empty() {
                    ds.reset(&rope);
                    cx.notify();
                }
            }
        });
        self.sync_editor_underlines(cx);
        cx.notify();
    }

    pub(crate) fn dismiss_grammar_hover(&mut self, cx: &mut Context<Self>) {
        self.prompt.grammar_hover_leave_seq = self.prompt.grammar_hover_leave_seq.wrapping_add(1);
        self.prompt.grammar_hover_card_bounds.set(Bounds::default());
        if self.prompt.grammar_hover.take().is_some() {
            cx.notify();
        }
    }

    pub(crate) fn update_grammar_hover(
        &mut self,
        pos: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let suppress = (!self.prompt.grammar_enabled
            && !self.prompt.spell_enabled
            && self.prompt.grammar_issues.is_empty())
            || self.has_blocking_modal_overlay()
            || self.overlays.active_picker.is_some()
            || self.doc.active_table_editor.is_some()
            || self.prompt.predictive_popup_open
            || self.prompt.history_popup_open
            || !self.prompt.slash_matches.is_empty();
        if suppress {
            self.dismiss_grammar_hover(cx);
            return;
        }

        // 1. Check if pointer is currently inside the open hover card or the bridge corridor
        //    connecting the underlined word to the card (so moving the cursor up to read or click
        //    never collapses the popover!).
        let pointer_in_active_card_or_bridge = if let Some(ref active) = self.prompt.grammar_hover {
            let word_b = active.anchor_bounds();
            let card_b = self.prompt.grammar_hover_card_bounds.get();
            let card_valid = card_b.size.width > px(1.) && card_b.size.height > px(1.);
            let pad = px(12.);
            let in_card = card_valid
                && pos.x >= card_b.origin.x - pad
                && pos.x <= card_b.right() + pad
                && pos.y >= card_b.origin.y - pad
                && pos.y <= card_b.bottom() + pad;
            let in_bridge = if card_valid {
                let min_x = word_b.origin.x.min(card_b.origin.x) - px(10.);
                let max_x = word_b.right().max(card_b.right()) + px(10.);
                let min_y = word_b.origin.y.min(card_b.origin.y) - px(8.);
                let max_y = word_b.bottom().max(card_b.bottom()) + px(8.);
                pos.x >= min_x && pos.x <= max_x && pos.y >= min_y && pos.y <= max_y
            } else {
                pos.x >= word_b.origin.x - px(10.)
                    && pos.x <= word_b.right() + px(10.)
                    && pos.y >= word_b.origin.y - px(24.)
                    && pos.y <= word_b.bottom() + px(10.)
            };
            in_card || in_bridge
        } else {
            false
        };

        // If cursor is directly inside the painted card itself, freeze the active card and cancel
        // any pending leave timer so the user can comfortably read and click any button.
        if let Some(ref active) = self.prompt.grammar_hover {
            let card_b = self.prompt.grammar_hover_card_bounds.get();
            let card_valid = card_b.size.width > px(1.) && card_b.size.height > px(1.);
            let pad = px(10.);
            if card_valid
                && pos.x >= card_b.origin.x - pad
                && pos.x <= card_b.right() + pad
                && pos.y >= card_b.origin.y - pad
                && pos.y <= card_b.bottom() + pad
            {
                let _ = active;
                self.prompt.grammar_hover_leave_seq =
                    self.prompt.grammar_hover_leave_seq.wrapping_add(1);
                return;
            }
        }

        // Fast O(1) early-exit: never clone editor text or hit-test when no checks are enabled
        // or when the pointer is outside the prompt editor bounds (e.g. hovering Results/Deck/Doc).
        if self.prompt.grammar_hover.is_none() {
            if !self.prompt.grammar_enabled
                && self.prompt.grammar_issues.is_empty()
                && !self.prompt.spell_enabled
            {
                return;
            }
            let ed_b = self.prompt.editor_bounds.get();
            if ed_b.size.width > px(0.) && ed_b.size.height > px(0.) {
                let pad = px(16.);
                if pos.x < ed_b.origin.x - pad
                    || pos.x > ed_b.right() + pad
                    || pos.y < ed_b.origin.y - pad
                    || pos.y > ed_b.bottom() + pad
                {
                    return;
                }
            }
        }

        // 2. Hit-test both Grammar/Style issues AND cached Spelling misspellings at `pos`
        //    (NEVER runs a full-buffer Hunspell pass on mouse movement!).
        let next_hover: Option<EditorHoverIssue> = {
            let ed = self.prompt.input.read(cx);
            let text = ed.value().to_string();
            let (offset, _) = ed.index_for_mouse_position(pos);
            let tol = px(5.);

            let grammar_hit = if self.prompt.grammar_enabled || !self.prompt.grammar_issues.is_empty() {
                self.prompt
                    .grammar_issues
                    .iter()
                    .enumerate()
                    .find_map(|(idx, issue)| {
                        if offset < issue.byte_range.start || offset > issue.byte_range.end {
                            return None;
                        }
                        let b = ed.range_to_bounds(&issue.byte_range)?;
                        let hit = pos.x >= b.origin.x - tol
                            && pos.x <= b.right() + tol
                            && pos.y >= b.origin.y - tol
                            && pos.y <= b.bottom() + tol;
                        hit.then(|| EditorHoverIssue::Grammar {
                            issue_idx: idx,
                            byte_range: issue.byte_range.clone(),
                            rule_name: issue.rule_name.clone(),
                            anchor_bounds: b,
                        })
                    })
            } else {
                None
            };

            grammar_hit.or_else(|| {
                if !self.prompt.spell_enabled {
                    return None;
                }
                let range_match = self
                    .prompt
                    .last_spell_ranges
                    .iter()
                    .find(|r| offset >= r.start && offset <= r.end && r.end <= text.len())
                    .cloned()?;
                let b = ed.range_to_bounds(&range_match)?;
                let hit = pos.x >= b.origin.x - tol
                    && pos.x <= b.right() + tol
                    && pos.y >= b.origin.y - tol
                    && pos.y <= b.bottom() + tol;
                if !hit {
                    return None;
                }
                let word = text.get(range_match.clone())?.to_string();
                let checker = self.prompt.spell_checker.lock().ok()?;
                if !checker.has_dictionary() {
                    return None;
                }
                let suggestions = checker.suggest(&word, 4);
                Some(EditorHoverIssue::Spelling {
                    byte_range: range_match,
                    word,
                    suggestions,
                    anchor_bounds: b,
                })
            })
        };

        if let Some(next) = next_hover {
            // Cancel any pending leave timer since we're directly over an issue
            self.prompt.grammar_hover_leave_seq =
                self.prompt.grammar_hover_leave_seq.wrapping_add(1);
            let same = self
                .prompt
                .grammar_hover
                .as_ref()
                .is_some_and(|cur| cur.same_target(&next));
            if !same {
                self.prompt.grammar_hover_card_bounds.set(Bounds::default());
                self.prompt.grammar_hover = Some(next);
                cx.notify();
            }
            return;
        }

        // 3. Not hovering any underlined word:
        //    - Keep open indefinitely while crossing the bridge corridor or inside the card.
        //    - If pointer drifted slightly outside (within ~80px of word or card, e.g. diagonal
        //      reach or hand jitter), arm a forgiving 420ms grace timer before dismissing.
        //    - If pointer moved far away (>80px from both word and card), dismiss immediately so
        //      moving to another pane never leaves a stale card floating behind.
        if pointer_in_active_card_or_bridge {
            self.prompt.grammar_hover_leave_seq =
                self.prompt.grammar_hover_leave_seq.wrapping_add(1);
            return;
        }
        if let Some(ref active) = self.prompt.grammar_hover {
            let word_b = active.anchor_bounds();
            let card_b = self.prompt.grammar_hover_card_bounds.get();
            let card_valid = card_b.size.width > px(1.) && card_b.size.height > px(1.);
            let near = px(80.);
            let near_word = pos.x >= word_b.origin.x - near
                && pos.x <= word_b.right() + near
                && pos.y >= word_b.origin.y - near
                && pos.y <= word_b.bottom() + near;
            let near_card = card_valid
                && pos.x >= card_b.origin.x - near
                && pos.x <= card_b.right() + near
                && pos.y >= card_b.origin.y - near
                && pos.y <= card_b.bottom() + near;

            if !near_word && !near_card {
                self.dismiss_grammar_hover(cx);
                return;
            }
            self.prompt.grammar_hover_leave_seq =
                self.prompt.grammar_hover_leave_seq.wrapping_add(1);
            let seq = self.prompt.grammar_hover_leave_seq;
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(420))
                    .await;
                let _ = this.update(cx, |app, cx| {
                    if app.prompt.grammar_hover_leave_seq == seq
                        && app.prompt.grammar_hover.take().is_some()
                    {
                        app.prompt.grammar_hover_card_bounds.set(Bounds::default());
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }

    pub(crate) fn grammar_issue_at_offset(&self, offset: usize) -> Option<GrammarIssue> {
        self.prompt
            .grammar_issues
            .iter()
            .find(|i| offset >= i.byte_range.start && offset <= i.byte_range.end)
            .cloned()
    }

    pub(crate) fn grammar_completions_for_cursor(
        &self,
        prompt: &str,
        cursor: usize,
    ) -> Vec<CompletionItem> {
        let Some(issue) = self.grammar_issue_at_offset(cursor) else {
            return Vec::new();
        };
        if issue.byte_range.end > prompt.len()
            || !prompt.is_char_boundary(issue.byte_range.start)
            || !prompt.is_char_boundary(issue.byte_range.end)
        {
            return Vec::new();
        }
        issue
            .suggestions
            .iter()
            .take(3)
            .map(|sg| {
                let mut full_text = String::with_capacity(prompt.len() + sg.replacement.len());
                full_text.push_str(&prompt[..issue.byte_range.start]);
                full_text.push_str(&sg.replacement);
                full_text.push_str(&prompt[issue.byte_range.end..]);
                let cursor_after = issue.byte_range.start + sg.replacement.len();
                CompletionItem {
                    label: sg.label.clone(),
                    full_text,
                    cursor_after,
                    ghost_suffix: String::new(),
                    source: SuggestionSource::Grammar,
                }
            })
            .collect()
    }

    pub(crate) fn jump_to_prompt_byte_range(
        &mut self,
        start: usize,
        end: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.prompt.input.update(cx, |ed, cx| {
            let text = ed.value().to_string();
            let s = clamp_char_boundary(&text, start);
            let e = clamp_char_boundary(&text, end).max(s);
            ed.set_selections(vec![(s..e, false)], cx);
            ed.focus(window, cx);
        });
        cx.notify();
    }

    pub(crate) fn learn_word_string(&mut self, word: &str, cx: &mut Context<Self>) {
        let clean = word.trim();
        if clean.is_empty() {
            return;
        }
        if let Ok(mut checker) = self.prompt.spell_checker.lock() {
            let _ = checker.learn(clean);
        }
        self.prompt.last_underline_text.clear();
        self.sync_editor_underlines(cx);
        if self.prompt.grammar_enabled {
            self.run_grammar_check_now(false, cx);
        }
        self.status_text = SharedString::from(format!("Added “{clean}” to Global dictionary"));
        cx.notify();
    }

    pub(crate) fn learn_workspace_word_string(&mut self, word: &str, cx: &mut Context<Self>) {
        let clean = word.trim();
        if clean.is_empty() {
            return;
        }
        let saved_to_ws = if let Ok(mut checker) = self.prompt.spell_checker.lock() {
            if self.workspace.dir.is_some() {
                let _ = checker.learn_workspace(clean);
                true
            } else {
                let _ = checker.learn(clean);
                false
            }
        } else {
            false
        };
        self.prompt.last_underline_text.clear();
        self.sync_editor_underlines(cx);
        if self.prompt.grammar_enabled {
            self.run_grammar_check_now(false, cx);
        }
        self.status_text = SharedString::from(if saved_to_ws {
            format!("Added “{clean}” to Project dictionary (.jinrai/dictionary.txt)")
        } else {
            format!("No Workspace attached — added “{clean}” to Global dictionary")
        });
        cx.notify();
    }

    pub(crate) fn ignore_session_word_string(&mut self, word: &str, cx: &mut Context<Self>) {
        let clean = word.trim();
        if clean.is_empty() {
            return;
        }
        if let Ok(mut checker) = self.prompt.spell_checker.lock() {
            checker.ignore_for_session(clean);
        }
        self.prompt.last_underline_text.clear();
        self.sync_editor_underlines(cx);
        if self.prompt.grammar_enabled {
            self.run_grammar_check_now(false, cx);
        }
        self.status_text = SharedString::from(format!("Ignored “{clean}” for this session"));
        cx.notify();
    }

    pub(crate) fn learn_word_at_cursor(&mut self, cx: &mut Context<Self>) {
        let (text, cursor) = {
            let ed = self.prompt.input.read(cx);
            (
                ed.value().to_string(),
                ed.context_menu_offset().unwrap_or_else(|| ed.cursor()),
            )
        };
        let (_, _, raw_tok) = token_at_cursor(&text, cursor);
        let core = raw_tok.trim_matches(|c: char| !(c.is_alphabetic() || c == '\'' || c == '’'));
        if core.chars().count() < 2 {
            self.status_text = SharedString::from("Place cursor on a word to add it to dictionary");
            cx.notify();
            return;
        }
        self.learn_word_string(core, cx);
    }

    pub(crate) fn learn_word_project_at_cursor(&mut self, cx: &mut Context<Self>) {
        let (text, cursor) = {
            let ed = self.prompt.input.read(cx);
            (
                ed.value().to_string(),
                ed.context_menu_offset().unwrap_or_else(|| ed.cursor()),
            )
        };
        let (_, _, raw_tok) = token_at_cursor(&text, cursor);
        let core = raw_tok.trim_matches(|c: char| !(c.is_alphabetic() || c == '\'' || c == '’'));
        if core.chars().count() < 2 {
            self.status_text =
                SharedString::from("Place cursor on a word to add it to Project dictionary");
            cx.notify();
            return;
        }
        self.learn_workspace_word_string(core, cx);
    }

    pub(crate) fn ignore_word_session_at_cursor(&mut self, cx: &mut Context<Self>) {
        let (text, cursor) = {
            let ed = self.prompt.input.read(cx);
            (
                ed.value().to_string(),
                ed.context_menu_offset().unwrap_or_else(|| ed.cursor()),
            )
        };
        let (_, _, raw_tok) = token_at_cursor(&text, cursor);
        let core = raw_tok.trim_matches(|c: char| !(c.is_alphabetic() || c == '\'' || c == '’'));
        if core.chars().count() < 2 {
            self.status_text =
                SharedString::from("Place cursor on a word to ignore it for this session");
            cx.notify();
            return;
        }
        self.ignore_session_word_string(core, cx);
    }

    pub(crate) fn collect_writing_issues(&self, text: &str) -> Vec<WritingIssue> {
        let mut out: Vec<WritingIssue> = Vec::new();
        if self.prompt.grammar_enabled || !self.prompt.grammar_issues.is_empty() {
            for issue in &self.prompt.grammar_issues {
                if !self.prompt.grammar_enabled && !is_comfy_lint_rule(&issue.rule_name) {
                    continue;
                }
                let word = text
                    .get(issue.byte_range.clone())
                    .unwrap_or("")
                    .to_string();
                let suggestions: Vec<String> = issue
                    .suggestions
                    .iter()
                    .take(3)
                    .map(|s| s.replacement.clone())
                    .collect();
                let top_suggestion = issue.suggestions.first().map(|s| s.label.clone());
                let is_project_typo = issue.rule_name == RULE_PROJECT_TYPO;
                out.push(WritingIssue {
                    byte_range: issue.byte_range.clone(),
                    message: issue.message.clone(),
                    rule_name: issue.rule_name.clone(),
                    word,
                    suggestions,
                    top_suggestion,
                    is_spelling: is_project_typo,
                    is_project_typo,
                });
            }
        }
        if self.prompt.spell_enabled
            && let Ok(checker) = self.prompt.spell_checker.lock()
            && checker.has_dictionary()
        {
            let file_ctx = self.workspace.editing_file.as_deref();
            for range in checker.check_text_for_file(text, file_ctx) {
                let duplicate = out
                    .iter()
                    .any(|w| w.byte_range.start == range.start && w.byte_range.end == range.end);
                if duplicate {
                    continue;
                }
                if let Some(word) = text.get(range.clone()) {
                    let suggestions = checker.suggest(word, 3);
                    let top = suggestions.first().cloned();
                    let project_match = checker.find_project_typo_match(word);
                    let message = if let Some(ref pm) = project_match {
                        format!(
                            "Did you mean “{}” from `{}`?",
                            pm.display, pm.source_rel
                        )
                    } else {
                        format!("Spelling: “{word}”")
                    };
                    out.push(WritingIssue {
                        byte_range: range,
                        message,
                        rule_name: if project_match.is_some() {
                            RULE_PROJECT_TYPO.to_string()
                        } else {
                            "Spelling".to_string()
                        },
                        word: word.to_string(),
                        suggestions,
                        top_suggestion: top,
                        is_spelling: true,
                        is_project_typo: project_match.is_some(),
                    });
                }
            }
        }
        out.sort_by_key(|i| (i.byte_range.start, i.byte_range.end));
        out
    }

    pub(crate) fn current_triage_issue(&self, cx: &App) -> Option<(usize, usize, WritingIssue)> {
        let text = self.prompt.input.read(cx).value().to_string();
        let issues = self.collect_writing_issues(&text);
        if issues.is_empty() {
            return None;
        }
        let idx = self.prompt.triage_idx.min(issues.len() - 1);
        Some((idx, issues.len(), issues[idx].clone()))
    }

    /// Jumps to the next (`forward == true`) or previous (`forward == false`) spelling or grammar
    /// issue relative to the editor caret, wrapping smoothly across the draft and opening the
    /// compact Triage Walk Bar.
    pub(crate) fn jump_to_writing_issue(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (text, sel_range) = {
            let ed = self.prompt.input.read(cx);
            (ed.value().to_string(), ed.selected_range())
        };
        if self.prompt.grammar_enabled || self.comfy_lint_active_for_text(&text) {
            self.run_grammar_check_now(false, cx);
        }
        let issues = self.collect_writing_issues(&text);
        if issues.is_empty() {
            self.prompt.triage_open = false;
            self.prompt.triage_idx = 0;
            self.status_text = SharedString::from("Writing check — clean");
            cx.notify();
            return;
        }
        let chosen_idx = if forward {
            if sel_range.is_empty() {
                issues
                    .iter()
                    .position(|i| i.byte_range.start >= sel_range.start)
                    .unwrap_or(0)
            } else {
                issues
                    .iter()
                    .position(|i| i.byte_range.start > sel_range.start)
                    .unwrap_or(0)
            }
        } else {
            issues
                .iter()
                .rposition(|i| i.byte_range.start < sel_range.start)
                .unwrap_or(issues.len() - 1)
        };
        let issue = issues[chosen_idx].clone();
        self.prompt.triage_open = true;
        self.prompt.triage_focused = true;
        self.prompt.triage_idx = chosen_idx;
        // Highlight the span in the editor AND focus the Triage Walk Bar (Option A) so
        // 1-3 / d / D / i / r / l / a / n / p work hands-free right after F8; `e` or `Esc` returns to typing.
        self.prompt.input.update(cx, |ed, cx| {
            let cur_txt = ed.value().to_string();
            let s = clamp_char_boundary(&cur_txt, issue.byte_range.start);
            let e = clamp_char_boundary(&cur_txt, issue.byte_range.end).max(s);
            ed.set_selections(vec![(s..e, false)], cx);
        });
        window.focus(&self.prompt.triage_focus, cx);
        let hint = issue
            .top_suggestion
            .as_deref()
            .map(|s| format!(" → {s} (1 fix · d proj · i ignore · e edit · Esc)"))
            .unwrap_or_else(|| " (d proj · i ignore · r mute · e edit · Esc)".to_string());
        self.status_text = SharedString::from(format!(
            "[{}/{}] {}{hint}",
            chosen_idx + 1,
            issues.len(),
            issue.message
        ));
        cx.notify();
    }

    fn sync_triage_after_mutation(
        &mut self,
        keep_triage_focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = self.prompt.input.read(cx).value().to_string();
        let issues = self.collect_writing_issues(&text);
        if issues.is_empty() {
            self.prompt.triage_open = false;
            self.prompt.triage_idx = 0;
            self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
            self.status_text = SharedString::from("Triage complete — clean!");
            cx.notify();
            return;
        }
        let next_idx = self.prompt.triage_idx.min(issues.len() - 1);
        self.prompt.triage_idx = next_idx;
        let next_issue = issues[next_idx].clone();
        self.jump_to_prompt_byte_range(
            next_issue.byte_range.start,
            next_issue.byte_range.end,
            window,
            cx,
        );
        if keep_triage_focus {
            window.focus(&self.prompt.triage_focus, cx);
        }
        cx.notify();
    }

    pub(crate) fn triage_step(
        &mut self,
        forward: bool,
        keep_triage_focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = self.prompt.input.read(cx).value().to_string();
        let issues = self.collect_writing_issues(&text);
        if issues.is_empty() {
            self.prompt.triage_open = false;
            self.prompt.triage_idx = 0;
            self.status_text = SharedString::from("Writing check — clean");
            cx.notify();
            return;
        }
        let len = issues.len();
        let cur = self.prompt.triage_idx.min(len - 1);
        let next = if forward {
            (cur + 1) % len
        } else {
            (cur + len - 1) % len
        };
        self.prompt.triage_idx = next;
        let issue = issues[next].clone();
        self.jump_to_prompt_byte_range(issue.byte_range.start, issue.byte_range.end, window, cx);
        if keep_triage_focus {
            window.focus(&self.prompt.triage_focus, cx);
        }
        self.status_text = SharedString::from(format!("[{}/{}] {}", next + 1, len, issue.message));
        cx.notify();
    }

    pub(crate) fn triage_apply_suggestion(
        &mut self,
        slot: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keep_focus = self.prompt.triage_focus.is_focused(window);
        let Some((_, _, issue)) = self.current_triage_issue(cx) else {
            return;
        };
        let Some(replacement) = issue.suggestions.get(slot).cloned() else {
            return;
        };
        self.apply_grammar_replacement_range(
            issue.byte_range.start,
            issue.byte_range.end,
            &replacement,
            window,
            cx,
        );
        self.sync_triage_after_mutation(keep_focus, window, cx);
    }

    pub(crate) fn triage_learn_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let keep_focus = self.prompt.triage_focus.is_focused(window);
        let Some((_, _, issue)) = self.current_triage_issue(cx) else {
            return;
        };
        let clean = issue
            .word
            .trim_matches(|c: char| !(c.is_alphabetic() || c == '\'' || c == '’'));
        if clean.is_empty() {
            return;
        }
        self.learn_workspace_word_string(clean, cx);
        self.sync_triage_after_mutation(keep_focus, window, cx);
    }

    pub(crate) fn triage_learn_global(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let keep_focus = self.prompt.triage_focus.is_focused(window);
        let Some((_, _, issue)) = self.current_triage_issue(cx) else {
            return;
        };
        let clean = issue
            .word
            .trim_matches(|c: char| !(c.is_alphabetic() || c == '\'' || c == '’'));
        if clean.is_empty() {
            return;
        }
        self.learn_word_string(clean, cx);
        self.sync_triage_after_mutation(keep_focus, window, cx);
    }

    pub(crate) fn triage_ignore_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let keep_focus = self.prompt.triage_focus.is_focused(window);
        let Some((_, _, issue)) = self.current_triage_issue(cx) else {
            return;
        };
        let clean = issue
            .word
            .trim_matches(|c: char| !(c.is_alphabetic() || c == '\'' || c == '’'));
        if clean.is_empty() {
            return;
        }
        self.ignore_session_word_string(clean, cx);
        self.sync_triage_after_mutation(keep_focus, window, cx);
    }

    pub(crate) fn triage_mute_rule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let keep_focus = self.prompt.triage_focus.is_focused(window);
        let Some((_, _, issue)) = self.current_triage_issue(cx) else {
            return;
        };
        if issue.rule_name == "Spelling" {
            return;
        }
        let rule = issue.rule_name.clone();
        self.ignore_grammar_rule(&rule, cx);
        self.sync_triage_after_mutation(keep_focus, window, cx);
    }

    pub(crate) fn triage_open_lexicon(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, _, issue)) = self.current_triage_issue(cx) else {
            return;
        };
        self.jump_to_prompt_byte_range(issue.byte_range.start, issue.byte_range.end, window, cx);
        self.open_lexicon_at_cursor(window, cx);
    }

    pub(crate) fn triage_ask_ai_sentence(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, _, issue)) = self.current_triage_issue(cx) else {
            return;
        };
        let text = self.prompt.input.read(cx).value().to_string();
        let sentence = extract_sentence_at_cursor(&text, issue.byte_range.start);
        let prompt_prefill = if sentence.trim().is_empty() {
            format!("Help revise this phrasing ({})", issue.message)
        } else {
            format!(
                "Suggest 2 crisp rewrites preserving my voice for this sentence ({}):\n\n{}",
                issue.message,
                sentence.trim()
            )
        };
        self.ai_drawer.open = true;
        self.ai_drawer.input.update(cx, |inp, cx| {
            inp.set_value(prompt_prefill, window, cx);
            inp.focus(window, cx);
        });
        cx.notify();
    }

    pub(crate) fn close_triage_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.prompt.triage_open = false;
        self.prompt.triage_focused = false;
        self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
        cx.notify();
    }

    pub(crate) fn handle_triage_keydown(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let ks = &ev.keystroke;
        if ks.modifiers.control || ks.modifiers.alt || ks.modifiers.platform {
            return false;
        }
        match ks.key.as_str() {
            "escape" | "e" | "enter" => {
                // Return directly to the Prompt editor with the current issue span selected!
                self.close_triage_bar(window, cx);
                true
            }
            "1" => {
                self.triage_apply_suggestion(0, window, cx);
                true
            }
            "2" => {
                self.triage_apply_suggestion(1, window, cx);
                true
            }
            "3" => {
                self.triage_apply_suggestion(2, window, cx);
                true
            }
            "d" if ks.modifiers.shift => {
                self.triage_learn_global(window, cx);
                true
            }
            "d" => {
                self.triage_learn_workspace(window, cx);
                true
            }
            "i" => {
                self.triage_ignore_session(window, cx);
                true
            }
            "r" => {
                self.triage_mute_rule(window, cx);
                true
            }
            "l" => {
                self.triage_open_lexicon(window, cx);
                true
            }
            "a" => {
                self.triage_ask_ai_sentence(window, cx);
                true
            }
            "n" | "right" | "down" => {
                self.triage_step(true, true, window, cx);
                true
            }
            "p" | "left" | "up" => {
                self.triage_step(false, true, window, cx);
                true
            }
            _ => false,
        }
    }

    pub(crate) fn run_preflight_check(
        &mut self,
        post_to_results: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PreflightReport {
        let prompt_val = self.prompt.input.read(cx).value().to_string();
        let use_prompt = self.workspace.editing_file.is_some()
            || self.layout.zen_mode
            || (!prompt_val.trim().is_empty() && !prompt_val.trim_start().starts_with('/'));

        let (label, target_text, file_path, is_prompt_target) = if use_prompt {
            let lbl = self
                .workspace
                .editing_file
                .clone()
                .unwrap_or_else(|| "Draft".to_string());
            let fp = self.workspace.editing_file.clone();
            (lbl, prompt_val, fp, true)
        } else if let (Some(root), Some(rel)) = (
            self.workspace.dir.as_ref(),
            self.workspace.active_doc.as_deref(),
        ) {
            let content = read_workspace_file(root, rel)
                .map(|(_, c)| c)
                .unwrap_or_else(|_| self.doc.content.to_string());
            (rel.to_string(), content, Some(rel.to_string()), false)
        } else {
            ("Document Preview".to_string(), self.doc.content.to_string(), None, false)
        };

        let (spell_ranges, spell_suggestions): (
            Vec<std::ops::Range<usize>>,
            Vec<(std::ops::Range<usize>, Option<String>)>,
        ) = self
            .prompt
            .spell_checker
            .lock()
            .map(|c| {
                let ranges = c.check_text_for_file(&target_text, file_path.as_deref());
                let suggs = ranges
                    .iter()
                    .map(|r| {
                        let top = target_text
                            .get(r.clone())
                            .and_then(|w| c.suggest(w, 1).into_iter().next());
                        (r.clone(), top)
                    })
                    .collect();
                (ranges, suggs)
            })
            .unwrap_or_default();

        let grammar_issues =
            self.check_text_grammar_snapshot_for_file(&target_text, file_path.as_deref());
        let report = build_preflight_report(
            &label,
            &target_text,
            &spell_ranges,
            &spell_suggestions,
            &grammar_issues,
        );

        self.prompt.preflight_report = Some(report.clone());
        self.prompt.preflight_open = true;
        self.prompt.preflight_target_is_prompt = is_prompt_target;

        if post_to_results && !self.layout.zen_mode {
            let sid = self.active_session_id.clone();
            if let Ok(u) = self.store.append_turn(&sid, "user", "/preflight", "", "") {
                self.turns.push(u);
            }
            let md = report.format_markdown();
            if let Ok(a) = self
                .store
                .append_turn(&sid, "assistant", &md, "", "Pre-Flight")
            {
                self.turns.push(a);
            }
            self.sync_results_views(Some(window), cx);
            if self.results.autoscroll {
                self.results.scroll.scroll_to_bottom();
            }
        }

        self.status_text = SharedString::from(format!(
            "Pre-Flight ({label}): {}",
            report.counts.summary_strip()
        ));
        cx.notify();
        report
    }

    pub(crate) fn jump_to_preflight_item(
        &mut self,
        idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(item) = self
            .prompt
            .preflight_report
            .as_ref()
            .and_then(|r| r.items.get(idx))
            .cloned()
        else {
            return;
        };
        if self.prompt.preflight_target_is_prompt {
            if self.prompt.grammar_enabled {
                self.run_grammar_check_now(false, cx);
            }
            self.jump_to_prompt_byte_range(item.byte_range.start, item.byte_range.end, window, cx);
            let text = self.prompt.input.read(cx).value().to_string();
            let issues = self.collect_writing_issues(&text);
            if let Some(pos) = issues
                .iter()
                .position(|w| w.byte_range.start == item.byte_range.start)
            {
                self.prompt.triage_open = true;
                self.prompt.triage_idx = pos;
            }
            self.status_text = SharedString::from(format!(
                "Pre-Flight L{}: {}",
                item.line, item.message
            ));
        } else if let Some(rel) = self.workspace.active_doc.clone() {
            // Open active workspace document in Prompt editor and jump straight to the issue!
            self.start_edit_ws_file_in_prompt(Some(rel.clone()), window, cx);
            if self.prompt.grammar_enabled {
                self.run_grammar_check_now(false, cx);
            }
            self.jump_to_prompt_byte_range(item.byte_range.start, item.byte_range.end, window, cx);
            self.prompt.preflight_target_is_prompt = true;
            self.status_text = SharedString::from(format!(
                "Editing `{rel}` at L{}: {}",
                item.line, item.message
            ));
        }
        cx.notify();
    }

    pub(crate) fn apply_grammar_replacement_range(
        &mut self,
        start: usize,
        end: usize,
        replacement: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cur_text = self.prompt.input.read(cx).value().to_string();
        if start > cur_text.len()
            || end > cur_text.len()
            || start > end
            || !cur_text.is_char_boundary(start)
            || !cur_text.is_char_boundary(end)
        {
            self.status_text = SharedString::from(
                "Text changed since report was generated — run `/grammar` to refresh",
            );
            cx.notify();
            return;
        }
        let replaced_orig = cur_text[start..end].to_string();
        let mut next = String::with_capacity(cur_text.len() + replacement.len());
        next.push_str(&cur_text[..start]);
        next.push_str(replacement);
        next.push_str(&cur_text[end..]);
        let cursor_after = start + replacement.len();
        self.prompt.suppress_next_autocorrect = true;
        self.set_prompt_text_at(next, cursor_after, true, window, cx);
        self.prompt.suppress_next_autocorrect = false;
        self.record_accepted_typo_pair(&replaced_orig, replacement);
        self.on_prompt_changed(cx);
        if self.prompt.grammar_enabled {
            self.run_grammar_check_now(false, cx);
        }
        self.status_text = SharedString::from(if replacement.is_empty() {
            "Applied grammar removal".to_string()
        } else {
            format!("Applied grammar fix → “{replacement}”")
        });
        cx.notify();
    }

    pub(crate) fn apply_grammar_fix_at_cursor(
        &mut self,
        suggestion_idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target_offset = {
            let ed = self.prompt.input.read(cx);
            ed.context_menu_offset().unwrap_or_else(|| ed.cursor())
        };
        let Some(issue) = self.grammar_issue_at_offset(target_offset) else {
            return;
        };
        let Some(sg) = issue.suggestions.get(suggestion_idx) else {
            return;
        };
        self.apply_grammar_replacement_range(
            issue.byte_range.start,
            issue.byte_range.end,
            &sg.replacement,
            window,
            cx,
        );
    }

    pub(crate) fn ignore_grammar_rule_at_cursor(&mut self, cx: &mut Context<Self>) {
        let target_offset = {
            let ed = self.prompt.input.read(cx);
            ed.context_menu_offset().unwrap_or_else(|| ed.cursor())
        };
        if let Some(issue) = self.grammar_issue_at_offset(target_offset) {
            self.ignore_grammar_rule(&issue.rule_name, cx);
        }
    }


    /// Keeps Editor selection collapsed in Normal/Insert modes while `render_chat_column`
    /// paints a real pixel-exact solid accent block cursor at `EditorState::cursor_layout()`
    /// in Vim Normal mode (so Normal = solid block, Insert = crisp thin I-beam bar!).
    pub(crate) fn sync_vim_cursor(&mut self, cx: &mut Context<Self>) {
        if !self.prompt.vim_enabled || matches!(self.prompt.vim.mode, VimMode::Normal | VimMode::Insert) {
            self.prompt.input.update(cx, |ed, cx| {
                let pos = ed.selected_range().start;
                ed.set_selections(vec![(pos..pos, false)], cx);
            });
        }
    }


    pub(crate) fn toggle_vim_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.prompt.vim_enabled = !self.prompt.vim_enabled;
        self.prompt.vim.reset_pending();
        self.prompt.vim.cmdline.clear();
        self.prompt.vim.mode = VimMode::Normal;
        let show_lines = self.prompt.vim_enabled;
        self.prompt.input.update(cx, |ed, cx| {
            ed.set_line_number(show_lines, window, cx);
        });
        self.sync_vim_cursor(cx);
        self.persist_config();
        self.status_text = SharedString::from(if self.prompt.vim_enabled {
            "Prompt Vim mode ON (Alt+Shift+V • Esc=Normal block, i=Insert bar, ?=Help)"
        } else {
            "Prompt Vim mode OFF (Alt+Shift+V to re-enable)"
        });
        cx.notify();
    }


    pub(crate) fn show_vim_help_doc(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.overlays.help_modal = Some(HelpModalKind::Vim);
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


    pub(crate) fn clear_vim_cmd_tab_state(&mut self) {
        self.prompt.vim_cmd_tab_seed = None;
        self.prompt.vim_cmd_tab_matches.clear();
        self.prompt.vim_cmd_tab_idx = 0;
        self.prompt.vim_cmd_tab_applying = false;
    }

    /// Vim `:` Ex-command Tab / Shift+Tab autocomplete across built-in Ex commands (`w`, `wq`,
    /// `set ...`) and all Jinr.ai slash commands (`edit-image`, `create-image`, `pose-image`, etc.).
    pub(crate) fn step_vim_ex_completion(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.prompt.vim_enabled || self.prompt.vim.mode != VimMode::Command {
            return false;
        }
        if self.prompt.vim_cmd_tab_seed.is_none() {
            let cur = self.prompt.vim_cmd_input.read(cx).value().to_string();
            let matches = complete_vim_ex_commands(&cur);
            if matches.is_empty() {
                return true;
            }
            self.prompt.vim_cmd_tab_seed = Some(cur);
            self.prompt.vim_cmd_tab_matches = matches;
            self.prompt.vim_cmd_tab_idx = if forward {
                0
            } else {
                self.prompt.vim_cmd_tab_matches.len() - 1
            };
        } else {
            let len = self.prompt.vim_cmd_tab_matches.len();
            if len == 0 {
                return true;
            }
            self.prompt.vim_cmd_tab_idx = if forward {
                (self.prompt.vim_cmd_tab_idx + 1) % len
            } else {
                (self.prompt.vim_cmd_tab_idx + len - 1) % len
            };
        }
        if let Some(chosen) = self
            .prompt
            .vim_cmd_tab_matches
            .get(self.prompt.vim_cmd_tab_idx)
            .cloned()
        {
            self.prompt.vim_cmd_tab_applying = true;
            self.prompt.vim.cmdline = chosen.clone();
            let end = chosen.len();
            self.prompt.vim_cmd_input.update(cx, |inp, cx| {
                inp.set_value(chosen, window, cx);
                inp.set_selections(vec![(end..end, false)], cx);
                inp.focus(window, cx);
            });
            self.prompt.vim_cmd_tab_applying = false;
        }
        cx.notify();
        true
    }

    pub(crate) fn commit_vim_command(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let cmd = self.prompt.vim_cmd_input.read(cx).value().to_string();
        self.clear_vim_cmd_tab_state();
        self.prompt.vim.mode = VimMode::Normal;
        self.prompt.vim.cmdline.clear();
        self.prompt.vim.reset_pending();
        self.prompt.vim_cmd_input.update(cx, |inp, cx| {
            inp.set_value("", window, cx);
        });
        let (text, cursor) = {
            let ed = self.prompt.input.read(cx);
            (ed.value().to_string(), ed.selected_range().start)
        };
        let effects = self.prompt.vim.execute_ex_command(&cmd, &text, cursor);
        self.apply_vim_effects(effects, &text, cursor, window, cx);
        // Return focus straight back to the Prompt editor (unless `:help` opened a modal
        // or a delegated command like `:edit-image` focused the docked `/cmd` header bar).
        let armed_bar_focused = self
            .prompt
            .armed_action
            .as_ref()
            .is_some_and(|a| a.focused_slot.is_some() || a.dropdown_open);
        if self.overlays.help_modal.is_none() && !armed_bar_focused {
            self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
        }
        cx.notify();
    }


    /// Surgically replaces only the changed span between the current prompt text and `new_text`
    /// via `EditorState::replace(...)` instead of `set_value(...)`. Preserves scroll position,
    /// avoids full-rope/layout rebuilds, and keeps grammar/spell diagnostics rock-steady.
    pub(crate) fn replace_prompt_text_in_place(
        &mut self,
        new_text: &str,
        new_cur: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let clamped_cur = new_cur.min(new_text.len());
        self.prompt.input.update(cx, |ed, cx| {
            let old = ed.value().to_string();
            if old == new_text {
                ed.set_selections(vec![(clamped_cur..clamped_cur, false)], cx);
                return;
            }
            let mut prefix = 0usize;
            for (oc, nc) in old.chars().zip(new_text.chars()) {
                if oc == nc {
                    prefix += oc.len_utf8();
                } else {
                    break;
                }
            }
            let mut suffix = 0usize;
            for (oc, nc) in old[prefix..].chars().rev().zip(new_text[prefix..].chars().rev()) {
                if oc == nc {
                    suffix += oc.len_utf8();
                } else {
                    break;
                }
            }
            let old_end = old.len() - suffix;
            let new_end = new_text.len() - suffix;
            let replacement = new_text[prefix..new_end].to_string();
            ed.set_selections(vec![(prefix..old_end, false)], cx);
            ed.replace(replacement, window, cx);
            ed.set_selections(vec![(clamped_cur..clamped_cur, false)], cx);
        });
    }

    pub(crate) fn apply_vim_effects(
        &mut self,
        effects: Vec<VimEffect>,
        text: &str,
        cursor: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for eff in effects {
            match eff {
                VimEffect::None => {}
                VimEffect::UpdateBuffer {
                    text: new_text,
                    cursor: new_cur,
                } => {
                    if new_text != text {
                        self.prompt.vim_undo_stack.push((text.to_string(), cursor));
                        if self.prompt.vim_undo_stack.len() > 64 {
                            self.prompt.vim_undo_stack.remove(0);
                        }
                        self.prompt.vim_redo_stack.clear();
                    }
                    self.replace_prompt_text_in_place(&new_text, new_cur, window, cx);
                    self.on_prompt_changed(cx);
                }
                VimEffect::MoveCursor(pos) => {
                    self.prompt.input.update(cx, |ed, cx| {
                        ed.set_selections(vec![(pos..pos, false)], cx);
                    });
                }
                VimEffect::SelectRange { anchor, head } => {
                    let (start, end, reversed) = if anchor <= head {
                        (anchor, head, false)
                    } else {
                        (head, anchor, true)
                    };
                    self.prompt.input.update(cx, |ed, cx| {
                        ed.set_selections(vec![(start..end, reversed)], cx);
                    });
                }
                VimEffect::Yank(yanked) => {
                    cx.write_to_clipboard(ClipboardItem::new_string(yanked));
                }
                VimEffect::Undo => {
                    if let Some((prev_text, prev_cur)) = self.prompt.vim_undo_stack.pop() {
                        self.prompt.vim_redo_stack.push((text.to_string(), cursor));
                        self.replace_prompt_text_in_place(&prev_text, prev_cur, window, cx);
                        self.on_prompt_changed(cx);
                    }
                }
                VimEffect::Redo => {
                    self.perform_vim_redo(window, cx);
                }
                VimEffect::ShowHelp => {
                    self.show_vim_help_doc(window, cx);
                }
                VimEffect::LookupLexicon => {
                    self.open_lexicon_at_cursor(window, cx);
                }
                VimEffect::NextWritingIssue => {
                    self.jump_to_writing_issue(true, window, cx);
                }
                VimEffect::PrevWritingIssue => {
                    self.jump_to_writing_issue(false, window, cx);
                }
                VimEffect::QuickFixSpelling => {
                    self.open_floating_completions(window, cx);
                }
                VimEffect::LearnWordAtCursor => {
                    self.learn_word_at_cursor(cx);
                }
                VimEffect::ExAction(act) => match act {
                    VimExAction::SendOrSave { close_after } => {
                        if self.workspace.editing_file.is_some() {
                            self.save_ws_file_from_prompt(close_after, false, window, cx);
                        } else {
                            self.send_prompt(window, cx);
                        }
                    }
                    VimExAction::ClearOrQuit { .. } => {
                        if self.workspace.editing_file.is_some() {
                            self.cancel_edit_ws_file(window, cx);
                        } else {
                            self.clear_prompt_undoable(window, cx);
                        }
                    }
                    VimExAction::SetSpell(on) => {
                        if self.prompt.spell_enabled != on {
                            self.toggle_spellcheck(cx);
                        }
                    }
                    VimExAction::SetGrammar(on) => {
                        if self.prompt.grammar_enabled != on {
                            self.toggle_grammar(cx);
                        }
                    }
                    VimExAction::DisableVim => {
                        if self.prompt.vim_enabled {
                            self.toggle_vim_mode(window, cx);
                        }
                    }
                    VimExAction::DelegateSlash(cmd, arg) => {
                        let schema_opt = find_command_schema(&cmd);
                        let is_multiline_body = schema_opt
                            .is_some_and(jinrai_core::CommandSchema::body_on_newline);
                        let should_prime_header = if let Some(schema) = schema_opt {
                            if arg.is_empty() {
                                !schema.params.is_empty()
                            } else {
                                is_multiline_body
                            }
                        } else {
                            false
                        };
                        if should_prime_header
                            && let Some(schema) = schema_opt
                        {
                            let prefill_tokens: Vec<String> = arg
                                .split_whitespace()
                                .map(ToString::to_string)
                                .collect();
                            self.arm_command_in_action_row(schema.cmd, true, window, cx);
                            if let Some(ref mut act) = self.prompt.armed_action {
                                for (slot, tok) in act.params.iter_mut().zip(prefill_tokens.iter()) {
                                    if slot.value.is_none() {
                                        slot.value = Some(tok.clone());
                                    }
                                }
                                if act.focused_slot.is_none() && self.prompt.vim_enabled {
                                    self.prompt.vim.mode = VimMode::Insert;
                                }
                            }
                        } else {
                            let full = if arg.is_empty() {
                                cmd
                            } else {
                                format!("{cmd} {arg}")
                            };
                            self.send_prompt_from_text(full, false, window, cx);
                        }
                    }
                },
            }
        }
        if !self.prompt.vim.status_msg.is_empty() {
            self.status_text = SharedString::from(self.prompt.vim.status_msg.clone());
        }
        self.sync_vim_cursor(cx);
    }


    pub(crate) fn perform_vim_redo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (text, cursor) = {
            let ed = self.prompt.input.read(cx);
            (ed.value().to_string(), ed.selected_range().start)
        };
        if let Some((next_text, next_cur)) = self.prompt.vim_redo_stack.pop() {
            self.prompt.vim_undo_stack.push((text, cursor));
            self.replace_prompt_text_in_place(&next_text, next_cur, window, cx);
            self.on_prompt_changed(cx);
            self.sync_vim_cursor(cx);
        }
    }


    pub(crate) fn handle_prompt_vim_keydown(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.prompt.vim_enabled || self.prompt.vim.mode == VimMode::Command {
            return;
        }
        let key = ev.keystroke.key.as_str();
        let key_char = ev.keystroke.key_char.as_deref();
        // Never let Vim swallow Esc when Lexicon or another transient popover is open!
        if key == "escape"
            && (self.lexicon.open
                || self.prompt.history_popup_open
                || self.prompt.predictive_popup_open
                || !self.prompt.slash_matches.is_empty())
        {
            return;
        }
        if self.prompt.vim.mode == VimMode::Insert && key != "escape" {
            return;
        }

        // Translate Prompt Vim Normal/Visual keys through user [keybindings] overrides
        // (skipped while mid-sequence awaiting a literal char like `fa`, `t)`, `rx`, `ciw`, `gg`)
        let mut mapped_key_owned: Option<String> = None;
        if self.prompt.vim.mode != VimMode::Insert
            && key != "escape"
            && !self.prompt.vim.is_awaiting_literal_char()
        {
            match crate::keybindings::remap_vim_normal_key(&ev.keystroke, &self.config.keybindings) {
                crate::keybindings::VimNormalRemap::DirectEffect(direct) => {
                    let text = self.prompt.input.read(cx).value().to_string();
                    let cursor = if self.prompt.vim.mode == VimMode::Normal {
                        self.prompt.input.read(cx).selected_range().start
                    } else {
                        self.prompt.input.read(cx).cursor()
                    };
                    let eff = match direct {
                        crate::keybindings::VimDirectOverride::NextWritingIssue => {
                            VimEffect::NextWritingIssue
                        }
                        crate::keybindings::VimDirectOverride::PrevWritingIssue => {
                            VimEffect::PrevWritingIssue
                        }
                        crate::keybindings::VimDirectOverride::QuickFixSpelling => {
                            VimEffect::QuickFixSpelling
                        }
                        crate::keybindings::VimDirectOverride::LearnWordAtCursor => {
                            VimEffect::LearnWordAtCursor
                        }
                        crate::keybindings::VimDirectOverride::GotoTop => VimEffect::MoveCursor(0),
                    };
                    cx.stop_propagation();
                    self.prompt.vim.reset_pending();
                    self.apply_vim_effects(vec![eff], &text, cursor, window, cx);
                    cx.notify();
                    return;
                }
                crate::keybindings::VimNormalRemap::Remapped(canonical) => {
                    mapped_key_owned = Some(canonical);
                }
                crate::keybindings::VimNormalRemap::Suppressed => {
                    // Vacated original Vim key no longer triggers the moved command
                    cx.stop_propagation();
                    return;
                }
                crate::keybindings::VimNormalRemap::PassThrough => {}
            }
        }

        // Never intercept un-remapped Ctrl/Alt/Super chords (Ctrl+Enter, Ctrl+R, Ctrl+L, Alt+E, etc.)
        if mapped_key_owned.is_none()
            && (ev.keystroke.modifiers.control
                || ev.keystroke.modifiers.alt
                || ev.keystroke.modifiers.platform)
        {
            return;
        }

        let (eff_key, eff_char): (&str, Option<&str>) = if let Some(ref mk) = mapped_key_owned {
            (mk.as_str(), Some(mk.as_str()))
        } else {
            (key, key_char)
        };

        let was_mode = self.prompt.vim.mode;
        let text = self.prompt.input.read(cx).value().to_string();
        let cursor = if self.prompt.vim.mode == VimMode::Normal {
            self.prompt.input.read(cx).selected_range().start
        } else {
            self.prompt.input.read(cx).cursor()
        };
        let clip = cx.read_from_clipboard().and_then(|c| c.text());
        let (consumed, effects) =
            self.prompt.vim
                .handle_key(eff_key, eff_char, &text, cursor, clip.as_deref());
        if !consumed {
            return;
        }
        cx.stop_propagation();

        if was_mode != VimMode::Command && self.prompt.vim.mode == VimMode::Command {
            self.prompt.history_popup_open = false;
            self.prompt.predictive_popup_open = false;
            self.prompt.predictive_items.clear();
            self.prompt.slash_matches.clear();
            self.prompt.vim.cmdline.clear();
            self.prompt.vim_cmd_input.update(cx, |inp, cx| {
                inp.set_value("", window, cx);
                inp.focus(window, cx);
            });
            cx.notify();
            return;
        }

        self.apply_vim_effects(effects, &text, cursor, window, cx);
        if was_mode != self.prompt.vim.mode {
            self.sync_editor_underlines(cx);
        }
        cx.notify();
    }

    /// Handles `MoveUp`/`MoveDown`/`MoveLeft`/`MoveRight` actions in Vim Normal/Visual/VisualLine
    /// modes during capture phase so GPUI's `Editor` never double-moves or flickers the cursor and
    /// plain arrows never hijack into history recall while in Vim Normal mode.
    pub(crate) fn handle_prompt_vim_arrow(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.prompt.vim_enabled
            || !matches!(
                self.prompt.vim.mode,
                VimMode::Normal | VimMode::Visual | VimMode::VisualLine
            )
            || self.doc.active_table_editor.is_some()
            || self.has_blocking_modal_overlay()
            || !self.prompt.input.read(cx).focus_handle(cx).is_focused(window)
        {
            return false;
        }
        let text = self.prompt.input.read(cx).value().to_string();
        let cursor = if self.prompt.vim.mode == VimMode::Normal {
            self.prompt.input.read(cx).selected_range().start
        } else {
            self.prompt.input.read(cx).cursor()
        };
        let (consumed, effects) = self.prompt.vim.handle_key(key, None, &text, cursor, None);
        if !consumed {
            return false;
        }
        self.apply_vim_effects(effects, &text, cursor, window, cx);
        cx.notify();
        true
    }


    pub(crate) fn accept_completion_text(
        &mut self,
        full_text: String,
        cursor_after: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.prompt.slash_matches.clear();
        self.prompt.ghost_suggestion = None;
        self.replace_prompt_text_in_place(&full_text, cursor_after, window, cx);
        self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
        self.on_prompt_changed(cx);
    }


    pub(crate) fn accept_slash_item(
        &mut self,
        idx: usize,
        execute_if_no_arg: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(spec) = self.prompt.slash_matches.get(idx).copied() else {
            return;
        };
        self.prompt.slash_matches.clear();
        let text = if spec.needs_arg {
            format!("{} ", spec.cmd)
        } else {
            spec.cmd.to_string()
        };
        self.set_prompt_text_at_end(text, true, window, cx);
        if execute_if_no_arg && !spec.needs_arg {
            self.send_prompt(window, cx);
        } else {
            self.on_prompt_changed(cx);
            self.prompt.slash_matches.clear();
            cx.notify();
        }
    }


    pub(crate) fn accept_active_suggestion(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.prompt.predictive_popup_open && !self.prompt.predictive_items.is_empty() {
            self.accept_predictive_item(self.prompt.predictive_selected_idx, window, cx);
            return true;
        }
        if self.prompt.history_popup_open && !self.prompt.history_matches.is_empty() {
            self.accept_history_item(self.prompt.history_selected_idx, window, cx);
            return true;
        }
        if !self.prompt.slash_matches.is_empty() {
            self.accept_slash_item(self.prompt.slash_selected_idx, false, window, cx);
            return true;
        }
        if self.prompt_at_end_unselected(cx)
            && let Some(ghost) = self.prompt.ghost_suggestion.clone()
        {
            self.accept_completion_text(ghost.full_text, ghost.cursor_after, window, cx);
            return true;
        }
        false
    }


    pub(crate) fn is_model_online_only(&self, model_name: &str) -> bool {
        let name = model_name.trim();
        if name.is_empty() {
            return false;
        }
        if !self.active_llm_provider().is_local() {
            return true;
        }
        if self
            .llm
            .models
            .iter()
            .find(|m| m.name == name)
            .is_some_and(|m| m.is_cloud)
        {
            return true;
        }
        is_ollama_cloud_model(name, None)
    }

    pub(crate) fn is_picker_item_online_only(&self, kind: PickerKind, item: &str) -> bool {
        match kind {
            PickerKind::Model => self.is_model_online_only(item),
            PickerKind::Provider => {
                let name = item.split(" [").next().unwrap_or(item).trim();
                self.config
                    .providers
                    .llm
                    .iter()
                    .find(|p| p.name == name)
                    .is_some_and(|p| !p.is_local())
            }
            PickerKind::ComfyBar => {
                let name = item.split(" [").next().unwrap_or(item).trim();
                self.config
                    .providers
                    .comfy
                    .iter()
                    .find(|p| p.name == name)
                    .is_some_and(|p| !p.is_local())
            }
            _ => false,
        }
    }

    pub(crate) fn picker_display_label(&self, kind: PickerKind) -> SharedString {
        match kind {
            PickerKind::Session => SharedString::from(self.active_session_name()),
            PickerKind::Provider => {
                let p = self.active_llm_provider();
                if !p.is_local() && !self.config.providers.global_online {
                    SharedString::from(format!("{} (Locked)", p.name))
                } else {
                    SharedString::from(p.name)
                }
            }
            PickerKind::ComfyBar => {
                let p = self.config.providers.active_comfy(&self.comfy.edit_id);
                if !p.is_local() && !self.config.providers.global_online {
                    SharedString::from(format!("{} (Locked)", p.name))
                } else {
                    SharedString::from(p.name)
                }
            }
            PickerKind::ProviderEditProfile => {
                let p = self
                    .config
                    .providers
                    .find_by_id(&self.llm.provider_edit_id)
                    .cloned()
                    .unwrap_or_default();
                let is_def = p.id == self.config.providers.default_llm_id;
                let locked = !p.is_local() && !self.config.providers.global_online;
                let mut lbl = format!("{} [{}]", p.name, p.scope_badge());
                if is_def {
                    lbl.push_str(" ★");
                }
                if locked {
                    lbl.push_str(" 🔒");
                }
                SharedString::from(lbl)
            }
            PickerKind::ProviderAddPreset => SharedString::from("+ Add Preset…"),
            PickerKind::ProviderProtocol => {
                let p = self
                    .config
                    .providers
                    .find_by_id(&self.llm.provider_edit_id)
                    .cloned()
                    .unwrap_or_default();
                SharedString::from(p.protocol.label())
            }
            PickerKind::ProviderTimeout => {
                let p = self
                    .config
                    .providers
                    .find_by_id(&self.llm.provider_edit_id)
                    .cloned()
                    .unwrap_or_default();
                SharedString::from(format_timeout_picker_value(
                    p.timeout_secs,
                    p.default_timeout_secs(),
                ))
            }
            PickerKind::ComfyEditProfile => {
                let p = self.config.providers.active_comfy(&self.comfy.edit_id);
                let locked = !p.is_local() && !self.config.providers.global_online;
                let mut lbl = format!("{} [{}]", p.name, p.scope_badge());
                if locked {
                    lbl.push_str(" 🔒");
                }
                SharedString::from(lbl)
            }
            PickerKind::ComfyAddPreset => SharedString::from("+ Add Preset…"),
            PickerKind::ComfyAuthMode => {
                let p = self.config.providers.active_comfy(&self.comfy.edit_id);
                SharedString::from(p.auth_mode.label())
            }
            PickerKind::ComfyTimeout => {
                let p = self.config.providers.active_comfy(&self.comfy.edit_id);
                SharedString::from(format_timeout_picker_value(
                    p.timeout_secs,
                    ComfyProviderConfig::DEFAULT_RENDER_TIMEOUT_SECS,
                ))
            }
            PickerKind::Model => SharedString::from(self.llm.selected_model.clone()),
            PickerKind::WorkspaceDoc => {
                SharedString::from(self.workspace.active_doc.clone().unwrap_or_default())
            }
            PickerKind::ZenReferenceDoc => {
                if let Some(tab) = self
                    .workspace
                    .zen_ref_active
                    .and_then(|i| self.workspace.zen_ref_tabs.get(i))
                {
                    SharedString::from(tab.source.short_label())
                } else {
                    SharedString::from("Preview (Current)")
                }
            }
            PickerKind::ComfyWorkflow => {
                SharedString::from(self.comfy.active_workflow.clone().unwrap_or_default())
            }
            PickerKind::ComfyEditWorkflow => SharedString::from(
                self.comfy
                    .active_edit_workflow
                    .clone()
                    .unwrap_or_default(),
            ),
            PickerKind::ComfyPoseWorkflow => SharedString::from(
                self.comfy
                    .active_pose_workflow
                    .clone()
                    .unwrap_or_default(),
            ),
            PickerKind::ComfyInpaintWorkflow => SharedString::from(
                self.comfy
                    .active_inpaint_workflow
                    .clone()
                    .unwrap_or_default(),
            ),
            PickerKind::ComfyOutpaintWorkflow => SharedString::from(
                self.comfy
                    .active_outpaint_workflow
                    .clone()
                    .unwrap_or_default(),
            ),
            PickerKind::ComfyEraseWorkflow => SharedString::from(
                self.comfy
                    .active_erase_workflow
                    .clone()
                    .unwrap_or_default(),
            ),
            PickerKind::ComfyCutoutWorkflow => SharedString::from(
                self.comfy
                    .active_cutout_workflow
                    .clone()
                    .unwrap_or_default(),
            ),
            PickerKind::ComfyUpscaleWorkflow => SharedString::from(
                self.comfy
                    .active_upscale_workflow
                    .clone()
                    .unwrap_or_default(),
            ),
            PickerKind::ReasoningEffort => {
                SharedString::from(match self.llm.reasoning_effort {
                    ReasoningEffort::Auto => format!("Auto {AUTO_SYMBOL}"),
                    other => other.short_label().to_string(),
                })
            }
            PickerKind::ComfyEditRes => {
                let wf = self.active_comfy_edit_workflow_summary();
                let saved_res = wf
                    .as_ref()
                    .and_then(|w| self.config.comfyui.profile_for(&w.stem).edit_resolution);
                if let Some(res) = saved_res {
                    SharedString::from(format_edit_res_label(res))
                } else if let Some(def) = wf.as_ref().and_then(|w| w.info.defaults.edit_resolution) {
                    SharedString::from(format!("{} {AUTO_SYMBOL}", format_edit_res_label(def)))
                } else {
                    SharedString::from(AUTO_SYMBOL)
                }
            }
            PickerKind::ComfyUpscaleScale => {
                let wf = self.active_comfy_upscale_workflow_summary();
                let fmt_scale = |v: f64| -> String {
                    if (v - v.round()).abs() < 1e-4 {
                        format!("{}×", v.round() as u32)
                    } else {
                        format!("{v:.1}×")
                    }
                };
                let saved_sc = wf
                    .as_ref()
                    .and_then(|w| self.config.comfyui.profile_for(&w.stem).scale_factor);
                if let Some(sc) = saved_sc {
                    SharedString::from(fmt_scale(sc as f64))
                } else if let Some(def) = wf.as_ref().and_then(|w| w.info.defaults.scale_factor) {
                    SharedString::from(format!("{} {AUTO_SYMBOL}", fmt_scale(def)))
                } else {
                    SharedString::from(AUTO_SYMBOL)
                }
            }
            PickerKind::ComfyAspect => {
                let full = self
                    .config
                    .comfyui
                    .aspect_ratio
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| {
                        comfy_default_ar_label(self.active_bar_workflow_summary().as_ref())
                            .to_string()
                    });
                SharedString::from(compact_aspect_ratio_label(&full))
            }
            PickerKind::PromptEditWorkflow => {
                if let Some(ref ov) = self.comfy.edit_override_workflow {
                    SharedString::from(ov.clone())
                } else {
                    let base = self
                        .active_comfy_edit_workflow_stem()
                        .unwrap_or_else(|| "Default".to_string());
                    SharedString::from(format!("{AUTO_SYMBOL} {base}"))
                }
            }
            PickerKind::PromptEditRes => {
                if let Some(res) = self.comfy.edit_override_res {
                    SharedString::from(format_edit_res_label(res))
                } else {
                    let base = self.picker_display_label(PickerKind::ComfyEditRes);
                    let clean = base.replace(AUTO_SYMBOL, "").trim().to_string();
                    if clean.is_empty() {
                        SharedString::from(format!("{AUTO_SYMBOL} Default"))
                    } else {
                        SharedString::from(format!("{AUTO_SYMBOL} {clean}"))
                    }
                }
            }
            PickerKind::PromptPoseWorkflow => {
                if let Some(ref ov) = self.comfy.pose_override_workflow {
                    SharedString::from(ov.clone())
                } else {
                    let base = self
                        .active_comfy_pose_workflow_stem()
                        .unwrap_or_else(|| "Default".to_string());
                    SharedString::from(format!("{AUTO_SYMBOL} {base}"))
                }
            }
            PickerKind::PromptPoseAspect => {
                if let Some(ref ar) = self.comfy.pose_override_ar {
                    SharedString::from(compact_aspect_ratio_label(ar))
                } else {
                    let wf = self.active_comfy_pose_workflow_summary();
                    let saved_ar = wf
                        .as_ref()
                        .and_then(|w| self.config.comfyui.profile_for(&w.stem).aspect_ratio);
                    let full = saved_ar.unwrap_or_else(|| {
                        comfy_default_ar_label(wf.as_ref()).to_string()
                    });
                    let clean = compact_aspect_ratio_label(&full)
                        .replace(AUTO_SYMBOL, "")
                        .trim()
                        .to_string();
                    if clean.is_empty() {
                        SharedString::from(format!("{AUTO_SYMBOL} Default"))
                    } else {
                        SharedString::from(format!("{AUTO_SYMBOL} {clean}"))
                    }
                }
            }
            PickerKind::ComfySampler => self
                .config
                .comfyui
                .sampler_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| SharedString::from(s.to_string()))
                .unwrap_or_else(|| {
                    comfy_default_str_label(
                        self.active_bar_workflow_summary()
                            .as_ref()
                            .and_then(|w| w.info.defaults.sampler_name.as_deref()),
                    )
                }),
            PickerKind::ComfyScheduler => self
                .config
                .comfyui
                .scheduler
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| SharedString::from(s.to_string()))
                .unwrap_or_else(|| {
                    comfy_default_str_label(
                        self.active_bar_workflow_summary()
                            .as_ref()
                            .and_then(|w| w.info.defaults.scheduler.as_deref()),
                    )
                }),
            PickerKind::UiFont => {
                let s = self.config.ui.ui_font.trim();
                if s.is_empty() {
                    format_default_with_star("System Default")
                } else {
                    SharedString::from(s.to_string())
                }
            }
            PickerKind::MonoFont => {
                let s = self.config.ui.mono_font.trim();
                if s.is_empty() {
                    format_default_with_star("System Mono")
                } else {
                    SharedString::from(s.to_string())
                }
            }
            PickerKind::DocFont => {
                let s = self.config.ui.doc_font.trim();
                if s.is_empty() {
                    format_default_with_star("Match UI")
                } else {
                    SharedString::from(s.to_string())
                }
            }
            PickerKind::TableDelimiter => {
                let lbl = self
                    .doc.active_table
                    .as_ref()
                    .and_then(|wb| wb.delimited)
                    .map(|c| c.delimiter_label())
                    .unwrap_or_else(|| "Comma (,)".to_string());
                SharedString::from(lbl)
            }
            PickerKind::TableWriteQuotes => {
                let lbl = self
                    .doc.active_table
                    .as_ref()
                    .and_then(|wb| wb.delimited)
                    .map(|c| c.quote_on_write.label())
                    .unwrap_or("Minimal");
                SharedString::from(lbl)
            }
            PickerKind::TableSheet => {
                let lbl = self
                    .doc.active_table
                    .as_ref()
                    .and_then(|wb| wb.active_sheet(self.doc.active_table_sheet))
                    .map(|s| format!("{} ({})", s.name, s.rows.len()))
                    .unwrap_or_else(|| "Sheet1".to_string());
                SharedString::from(lbl)
            }
            PickerKind::TableAxis => {
                let lbl = if self.doc.active_table_axis_is_col {
                    self.doc
                        .active_table
                        .as_ref()
                        .and_then(|wb| wb.active_sheet(self.doc.active_table_sheet))
                        .and_then(|sh| {
                            self.doc.active_table_selected_col.map(|c| {
                                sh.columns
                                    .get(c)
                                    .map(|col| format!("column[{}]", col.key))
                                    .unwrap_or_else(|| format!("column[{}]", excel_col_letter(c)))
                            })
                        })
                        .unwrap_or_else(|| "Columns & Rows…".to_string())
                } else {
                    self.doc
                        .active_table_selected_row
                        .map(|r| format!("row[{}]", r + 1))
                        .unwrap_or_else(|| "Columns & Rows…".to_string())
                };
                SharedString::from(lbl)
            }
            PickerKind::TableCell => {
                let lbl = self
                    .doc
                    .active_table
                    .as_ref()
                    .and_then(|wb| wb.active_sheet(self.doc.active_table_sheet))
                    .and_then(|sh| {
                        self.doc.active_table_selected_cell.map(|(r, c)| {
                            let row_num = if sh.has_header { r + 2 } else { r + 1 };
                            format!("cell[{}{row_num}]", excel_col_letter(c))
                        })
                    })
                    .unwrap_or_else(|| "Cells…".to_string());
                SharedString::from(lbl)
            }
            PickerKind::StructuredPath => {
                let lbl = self
                    .doc.active_structured
                    .as_ref()
                    .map(|doc| {
                        let sel = self
                            .doc.active_structured_node
                            .and_then(|i| doc.nodes.get(i))
                            .or_else(|| doc.nodes.first());
                        if let Some(n) = sel {
                            format!("{} ({})", n.path, n.line_span_label())
                        } else {
                            format!("{} ({}L)", doc.format.label(), doc.line_index.line_count())
                        }
                    })
                    .unwrap_or_else(|| "Path…".to_string());
                SharedString::from(lbl)
            }
            PickerKind::StructuredLevel(lvl) => {
                let chain = self.structured_ancestor_chain();
                let lbl = self
                    .doc
                    .active_structured
                    .as_ref()
                    .and_then(|doc| {
                        let idx = *chain.get(lvl)?;
                        let parent = lvl.checked_sub(1).and_then(|p| chain.get(p).copied());
                        let seg = Self::structured_segment_label(doc, idx, parent);
                        let n = doc.nodes.get(idx)?;
                        Some(format!("{seg}  ({})", n.line_span_label()))
                    })
                    .unwrap_or_default();
                SharedString::from(lbl)
            }
            PickerKind::PdfPage => {
                let lbl = self
                    .doc.active_pdf
                    .as_ref()
                    .map(|doc| {
                        let cur = doc
                            .page(self.doc.active_pdf_page)
                            .map(|p| p.page_num)
                            .unwrap_or(1);
                        format!("Page {} / {}", cur, doc.page_count().max(1))
                    })
                    .unwrap_or_else(|| "Page 1".to_string());
                SharedString::from(lbl)
            }
            PickerKind::HtmlSection => {
                let lbl = self
                    .doc.active_html
                    .as_ref()
                    .map(|doc| {
                        if let Some(sec) = self
                            .doc.active_html_section
                            .and_then(|i| doc.sections.get(i))
                        {
                            sec.breadcrumb_label()
                        } else {
                            format!("All sections ({})", doc.sections.len())
                        }
                    })
                    .unwrap_or_else(|| "Sections…".to_string());
                SharedString::from(lbl)
            }
            PickerKind::HtmlLevel(lvl) => {
                let chain = self.html_ancestor_chain();
                let lbl = self
                    .doc
                    .active_html
                    .as_ref()
                    .and_then(|doc| chain.get(lvl).and_then(|&i| doc.sections.get(i)))
                    .map(|s| s.breadcrumb_label())
                    .unwrap_or_default();
                SharedString::from(lbl)
            }
            PickerKind::WordSection => {
                let lbl = self
                    .doc.active_word
                    .as_ref()
                    .map(|doc| {
                        if let Some(sec) = self
                            .doc.active_word_section
                            .and_then(|i| doc.sections.get(i))
                        {
                            sec.breadcrumb_label()
                        } else {
                            format!("All sections ({})", doc.sections.len())
                        }
                    })
                    .unwrap_or_else(|| "Sections…".to_string());
                SharedString::from(lbl)
            }
            PickerKind::WordLevel(lvl) => {
                let chain = self.word_ancestor_chain();
                let lbl = self
                    .doc
                    .active_word
                    .as_ref()
                    .and_then(|doc| chain.get(lvl).and_then(|&i| doc.sections.get(i)))
                    .map(|s| s.breadcrumb_label())
                    .unwrap_or_default();
                SharedString::from(lbl)
            }
            PickerKind::DeckSlide => {
                let lbl = self
                    .doc.active_deck
                    .as_ref()
                    .map(|doc| {
                        let cur = doc
                            .slide(self.doc.active_deck_slide)
                            .map(|s| s.slide_num)
                            .unwrap_or(1);
                        format!("Slide {} / {}", cur, doc.slide_count().max(1))
                    })
                    .unwrap_or_else(|| "Slide 1".to_string());
                SharedString::from(lbl)
            }
            PickerKind::MarkdownSection => {
                let lbl = if let Some(node) = self
                    .doc
                    .active_md_node
                    .and_then(|id| self.doc.active_md_tree.get(id))
                {
                    node.picker_label()
                } else {
                    format!("Outline ({})", self.doc.active_md_tree.roots.len())
                };
                SharedString::from(lbl)
            }
            PickerKind::MarkdownLevel(lvl) => {
                let chain = self.md_ancestor_chain();
                let lbl = chain
                    .get(lvl)
                    .and_then(|&id| self.doc.active_md_tree.get(id))
                    .map(|n| n.picker_label())
                    .unwrap_or_default();
                SharedString::from(lbl)
            }
            PickerKind::MarkdownPara => {
                let lbl = self
                    .doc
                    .active_md_para
                    .map(|p| format!("paragraph[{p}]"))
                    .unwrap_or_else(|| "Paragraphs".to_string());
                SharedString::from(lbl)
            }
            PickerKind::MarkdownSent => {
                let lbl = self
                    .doc
                    .active_md_sent
                    .map(|s| format!("sentence[{s}]"))
                    .unwrap_or_else(|| "Sentences".to_string());
                SharedString::from(lbl)
            }
            PickerKind::MarkdownWord => {
                let lbl = self
                    .doc
                    .active_md_word
                    .map(|w| format!("word[{w}]"))
                    .unwrap_or_else(|| "Words".to_string());
                SharedString::from(lbl)
            }
            PickerKind::ExportDoc => SharedString::from("Export"),
            PickerKind::DeckCompareA => {
                let name = self
                    .deck
                    .compare_a
                    .as_deref()
                    .and_then(|p| p.file_name())
                    .and_then(|s| s.to_str())
                    .map(|f| format!("A · {f}"))
                    .unwrap_or_else(|| "Pick A…".to_string());
                SharedString::from(name)
            }
            PickerKind::DeckCompareB => {
                let name = self
                    .deck
                    .compare_b
                    .as_deref()
                    .and_then(|p| p.file_name())
                    .and_then(|s| s.to_str())
                    .map(|f| format!("B · {f}"))
                    .unwrap_or_else(|| "Pick B…".to_string());
                SharedString::from(name)
            }
            PickerKind::TableChartType => SharedString::from(self.doc.table_chart_kind.label()),
            PickerKind::TableChartX => {
                let lbl = self
                    .doc
                    .active_table
                    .as_ref()
                    .and_then(|wb| wb.active_sheet(self.doc.active_table_sheet))
                    .and_then(|sh| sh.columns.get(self.doc.table_chart_x_col))
                    .map(|c| format!("X: {}", c.header))
                    .unwrap_or_else(|| "X col".to_string());
                SharedString::from(lbl)
            }
            PickerKind::TableChartY => {
                let lbl = self
                    .doc
                    .active_table
                    .as_ref()
                    .and_then(|wb| wb.active_sheet(self.doc.active_table_sheet))
                    .and_then(|sh| sh.columns.get(self.doc.table_chart_y_col))
                    .map(|c| format!("Y: {}", c.header))
                    .unwrap_or_else(|| "Y col".to_string());
                SharedString::from(lbl)
            }
            PickerKind::DocHistorySnapshot => {
                let lbl = self
                    .doc
                    .history_entries
                    .get(self.doc.history_selected)
                    .map(|e| format!("{} · {}", e.timestamp_display, e.source.label()))
                    .unwrap_or_else(|| "Snapshots…".to_string());
                SharedString::from(lbl)
            }
            PickerKind::KoboBrushSize => {
                SharedString::from(format!("{}px", self.kobo.brush_radius_px.round() as u32))
            }
            PickerKind::KoboOutpaintAspect => {
                SharedString::from(self.kobo.outpaint_aspect_preset.unwrap_or("Free"))
            }
            PickerKind::KoboCropAspect => {
                let lbl = match self.kobo.crop_aspect {
                    None => "Free".to_string(),
                    Some((a, b)) => format!("{}:{}", a.round() as u32, b.round() as u32),
                };
                SharedString::from(lbl)
            }
            PickerKind::KoboCropApply => SharedString::from("Apply…"),
            PickerKind::KoboGalleryScope => {
                let count = match self.deck.scope {
                    DeckScope::Trash => self.deck.trash_count,
                    _ => self.deck.items.iter().filter(|it| !it.in_trash).count(),
                };
                SharedString::from(match self.deck.scope {
                    DeckScope::Session => format!("Session ({count})"),
                    DeckScope::Starred => format!("Favorites ({count})"),
                    DeckScope::All => format!("All Galleries ({count})"),
                    DeckScope::Trash => format!("Trash ({count})"),
                })
            }
            PickerKind::EditGalleryRef
            | PickerKind::PoseGalleryRef
            | PickerKind::VisionGalleryRef => SharedString::default(),
        }
    }


    pub(crate) fn picker_items_and_current(&self, kind: PickerKind) -> (Vec<SharedString>, usize) {
        match kind {
            PickerKind::Session => {
                let items: Vec<SharedString> = self
                    .sessions
                    .iter()
                    .map(|s| SharedString::from(s.name.clone()))
                    .collect();
                let idx = self
                    .sessions
                    .iter()
                    .position(|s| s.id == self.active_session_id)
                    .unwrap_or(0);
                (items, idx)
            }
            PickerKind::Provider => {
                let global_on = self.config.providers.global_online;
                let items: Vec<SharedString> = self
                    .config
                    .providers
                    .llm
                    .iter()
                    .filter(|p| p.enabled)
                    .map(|p| {
                        if !p.is_local() && !global_on {
                            SharedString::from(format!("{} [External — Online OFF]", p.name))
                        } else {
                            SharedString::from(format!("{} [{}]", p.name, p.scope_badge()))
                        }
                    })
                    .collect();
                let idx = self
                    .config
                    .providers
                    .llm
                    .iter()
                    .filter(|p| p.enabled)
                    .position(|p| p.id == self.llm.active_provider_id)
                    .unwrap_or(0);
                (items, idx)
            }
            PickerKind::ProviderEditProfile => {
                let global_on = self.config.providers.global_online;
                let items: Vec<SharedString> = self
                    .config
                    .providers
                    .llm
                    .iter()
                    .map(|p| {
                        let is_def = p.id == self.config.providers.default_llm_id;
                        let locked = !p.is_local() && !global_on;
                        let mut lbl = format!("{} [{}]", p.name, p.scope_badge());
                        if is_def {
                            lbl.push_str(" ★");
                        }
                        if locked {
                            lbl.push_str(" 🔒");
                        }
                        SharedString::from(lbl)
                    })
                    .collect();
                let idx = self
                    .config
                    .providers
                    .llm
                    .iter()
                    .position(|p| p.id == self.llm.provider_edit_id)
                    .unwrap_or(0);
                (items, idx)
            }
            PickerKind::ProviderAddPreset => {
                let items: Vec<SharedString> =
                    LlmProviderConfig::preset_catalog(&self.config.ollama.default_url)
                        .into_iter()
                        .map(|(label, _)| SharedString::from(label))
                        .collect();
                (items, 0)
            }
            PickerKind::ProviderProtocol => {
                let cur = self
                    .config
                    .providers
                    .find_by_id(&self.llm.provider_edit_id)
                    .map(|p| p.protocol)
                    .unwrap_or(LlmProtocol::Ollama);
                let items: Vec<SharedString> = LlmProtocol::ALL
                    .iter()
                    .map(|pr| SharedString::from(pr.label()))
                    .collect();
                let idx = LlmProtocol::ALL
                    .iter()
                    .position(|pr| *pr == cur)
                    .unwrap_or(0);
                (items, idx)
            }
            PickerKind::ProviderTimeout => {
                let p = self
                    .config
                    .providers
                    .find_by_id(&self.llm.provider_edit_id)
                    .cloned()
                    .unwrap_or_default();
                build_timeout_picker_items(
                    p.timeout_secs,
                    p.default_timeout_secs(),
                    LLM_TIMEOUT_PRESETS,
                )
            }
            PickerKind::ComfyBar | PickerKind::ComfyEditProfile => {
                let global_on = self.config.providers.global_online;
                let items: Vec<SharedString> = self
                    .config
                    .providers
                    .comfy
                    .iter()
                    .map(|p| {
                        let locked = !p.is_local() && !global_on;
                        let mut lbl = format!("{} [{}]", p.name, p.scope_badge());
                        if locked {
                            lbl.push_str(" 🔒");
                        }
                        SharedString::from(lbl)
                    })
                    .collect();
                let idx = self
                    .config
                    .providers
                    .comfy
                    .iter()
                    .position(|p| p.id == self.comfy.edit_id)
                    .unwrap_or(0);
                (items, idx)
            }
            PickerKind::ComfyAddPreset => {
                let items: Vec<SharedString> =
                    ComfyProviderConfig::preset_catalog(&self.config.comfyui.url)
                        .into_iter()
                        .map(|(label, _)| SharedString::from(label))
                        .collect();
                (items, 0)
            }
            PickerKind::ComfyAuthMode => {
                let cur = self
                    .config
                    .providers
                    .active_comfy(&self.comfy.edit_id)
                    .auth_mode;
                let items: Vec<SharedString> = ComfyAuthMode::ALL
                    .iter()
                    .map(|m| SharedString::from(m.label()))
                    .collect();
                let idx = ComfyAuthMode::ALL
                    .iter()
                    .position(|m| *m == cur)
                    .unwrap_or(0);
                (items, idx)
            }
            PickerKind::ComfyTimeout => {
                let cur = self
                    .config
                    .providers
                    .active_comfy(&self.comfy.edit_id)
                    .timeout_secs;
                build_timeout_picker_items(
                    cur,
                    ComfyProviderConfig::DEFAULT_RENDER_TIMEOUT_SECS,
                    COMFY_TIMEOUT_PRESETS,
                )
            }
            PickerKind::Model => {
                let mut items: Vec<SharedString> = self
                    .llm.models
                    .iter()
                    .map(|m| SharedString::from(m.name.clone()))
                    .collect();
                if !self.llm.selected_model.is_empty()
                    && !items.iter().any(|n| n.as_ref() == self.llm.selected_model)
                {
                    items.insert(0, SharedString::from(self.llm.selected_model.clone()));
                }
                let idx = items
                    .iter()
                    .position(|n| n.as_ref() == self.llm.selected_model)
                    .unwrap_or(0);
                (items, idx)
            }
            PickerKind::WorkspaceDoc => {
                let items: Vec<SharedString> = self
                    .workspace.files
                    .iter()
                    .map(|f| {
                        if self.workspace.draft_stash.contains_key(&f.rel) {
                            SharedString::from(format!("{} ●", f.rel))
                        } else {
                            SharedString::from(f.rel.clone())
                        }
                    })
                    .collect();
                let cur = self.workspace.active_doc.as_deref().unwrap_or("");
                let idx = items
                    .iter()
                    .position(|n| n.as_ref().trim_end_matches(" ●") == cur)
                    .unwrap_or(0);
                (items, idx)
            }
            PickerKind::ZenReferenceDoc => {
                let mut items: Vec<SharedString> = vec![SharedString::from("Preview (Current)")];
                for f in &self.workspace.files {
                    let is_open = self
                        .workspace
                        .zen_ref_tabs
                        .iter()
                        .any(|t| t.source.workspace_rel() == Some(f.rel.as_str()));
                    if is_open {
                        items.push(SharedString::from(format!("{} •", f.rel)));
                    } else {
                        items.push(SharedString::from(f.rel.clone()));
                    }
                }
                for tab in &self.workspace.zen_ref_tabs {
                    if let ZenRefSource::External(ref p) = tab.source {
                        items.push(SharedString::from(format!("ext: {}", p.display())));
                    }
                }
                items.push(SharedString::from("+ Open external file…"));
                let active_idx = match self
                    .workspace
                    .zen_ref_active
                    .and_then(|i| self.workspace.zen_ref_tabs.get(i))
                {
                    None => 0,
                    Some(tab) => match &tab.source {
                        ZenRefSource::Workspace(rel) => items
                            .iter()
                            .position(|s| s.as_ref().trim_end_matches(" •") == rel.as_str())
                            .unwrap_or(0),
                        ZenRefSource::External(p) => {
                            let target = format!("ext: {}", p.display());
                            items.iter().position(|s| s.as_ref() == target).unwrap_or(0)
                        }
                    },
                };
                (items, active_idx)
            }
            PickerKind::ComfyWorkflow => {
                let create_wfs = workflows_for_role(&self.comfy.workflows, WorkflowRole::Create);
                let src = if create_wfs.is_empty() {
                    &self.comfy.workflows
                } else {
                    &create_wfs
                };
                let items: Vec<SharedString> = src
                    .iter()
                    .map(|w| SharedString::from(w.stem.clone()))
                    .collect();
                let cur = self.comfy.active_workflow.as_deref().unwrap_or("");
                let idx = items.iter().position(|n| n.as_ref() == cur).unwrap_or(0);
                (items, idx)
            }
            PickerKind::ComfyEditWorkflow => {
                let edit_wfs = workflows_for_role(&self.comfy.workflows, WorkflowRole::Edit);
                let items: Vec<SharedString> = edit_wfs
                    .iter()
                    .map(|w| SharedString::from(w.stem.clone()))
                    .collect();
                let cur = self.comfy.active_edit_workflow.as_deref().unwrap_or("");
                let idx = items.iter().position(|n| n.as_ref() == cur).unwrap_or(0);
                (items, idx)
            }
            PickerKind::ComfyPoseWorkflow => {
                let pose_wfs = workflows_for_role(&self.comfy.workflows, WorkflowRole::Pose);
                let items: Vec<SharedString> = pose_wfs
                    .iter()
                    .map(|w| SharedString::from(w.stem.clone()))
                    .collect();
                let cur = self.comfy.active_pose_workflow.as_deref().unwrap_or("");
                let idx = items.iter().position(|n| n.as_ref() == cur).unwrap_or(0);
                (items, idx)
            }
            PickerKind::ComfyInpaintWorkflow => {
                let inp_wfs = workflows_for_masked_inpaint(&self.comfy.workflows);
                let items: Vec<SharedString> = inp_wfs
                    .iter()
                    .map(|w| SharedString::from(w.stem.clone()))
                    .collect();
                let cur = self.comfy.active_inpaint_workflow.as_deref().unwrap_or("");
                let idx = items.iter().position(|n| n.as_ref() == cur).unwrap_or(0);
                (items, idx)
            }
            PickerKind::ComfyOutpaintWorkflow => {
                let op_wfs = workflows_for_outpaint(&self.comfy.workflows);
                let items: Vec<SharedString> = op_wfs
                    .iter()
                    .map(|w| SharedString::from(w.stem.clone()))
                    .collect();
                let cur = self.comfy.active_outpaint_workflow.as_deref().unwrap_or("");
                let idx = items.iter().position(|n| n.as_ref() == cur).unwrap_or(0);
                (items, idx)
            }
            PickerKind::ComfyEraseWorkflow => {
                let erase_wfs = workflows_for_erase(&self.comfy.workflows);
                let items: Vec<SharedString> = erase_wfs
                    .iter()
                    .map(|w| SharedString::from(w.stem.clone()))
                    .collect();
                let cur = self.comfy.active_erase_workflow.as_deref().unwrap_or("");
                let idx = items.iter().position(|n| n.as_ref() == cur).unwrap_or(0);
                (items, idx)
            }
            PickerKind::ComfyCutoutWorkflow => {
                let cut_wfs = workflows_for_role(&self.comfy.workflows, WorkflowRole::Cutout);
                let items: Vec<SharedString> = cut_wfs
                    .iter()
                    .map(|w| SharedString::from(w.stem.clone()))
                    .collect();
                let cur = self.comfy.active_cutout_workflow.as_deref().unwrap_or("");
                let idx = items.iter().position(|n| n.as_ref() == cur).unwrap_or(0);
                (items, idx)
            }
            PickerKind::ComfyUpscaleWorkflow => {
                let up_wfs = workflows_for_role(&self.comfy.workflows, WorkflowRole::Upscale);
                let items: Vec<SharedString> = up_wfs
                    .iter()
                    .map(|w| SharedString::from(w.stem.clone()))
                    .collect();
                let cur = self.comfy.active_upscale_workflow.as_deref().unwrap_or("");
                let idx = items.iter().position(|n| n.as_ref() == cur).unwrap_or(0);
                (items, idx)
            }
            PickerKind::ComfyEditRes => {
                let wf = self.active_comfy_edit_workflow_summary();
                let def_lbl = wf
                    .as_ref()
                    .and_then(|w| w.info.defaults.edit_resolution)
                    .map(|r| SharedString::from(format!("{} {AUTO_SYMBOL}", format_edit_res_label(r))))
                    .unwrap_or_else(|| SharedString::from(format!("Auto {AUTO_SYMBOL}")));
                let mut items = vec![def_lbl];
                items.extend(
                    COMFY_EDIT_RES_PRESETS
                        .iter()
                        .map(|&(_, lbl)| SharedString::from(lbl)),
                );
                let saved_res = wf
                    .as_ref()
                    .and_then(|w| self.config.comfyui.profile_for(&w.stem).edit_resolution);
                let idx = saved_res
                    .and_then(|r| {
                        let target = format_edit_res_label(r);
                        items.iter().enumerate().skip(1).find(|(_, it)| it.as_ref() == target).map(|(i, _)| i)
                    })
                    .unwrap_or(0);
                (items, idx)
            }
            PickerKind::ReasoningEffort => {
                let items: Vec<SharedString> = ReasoningEffort::ALL
                    .iter()
                    .map(|e| SharedString::from(e.display_label()))
                    .collect();
                let idx = ReasoningEffort::ALL
                    .iter()
                    .position(|&e| e == self.llm.reasoning_effort)
                    .unwrap_or(0);
                (items, idx)
            }
            PickerKind::ComfyUpscaleScale => {
                let wf = self.active_comfy_upscale_workflow_summary();
                let def_lbl = wf
                    .as_ref()
                    .and_then(|w| w.info.defaults.scale_factor)
                    .map(|v| {
                        if (v - v.round()).abs() < 1e-4 {
                            SharedString::from(format!("{}× {AUTO_SYMBOL}", v.round() as u32))
                        } else {
                            SharedString::from(format!("{v:.1}× {AUTO_SYMBOL}"))
                        }
                    })
                    .unwrap_or_else(|| SharedString::from(format!("Auto {AUTO_SYMBOL}")));
                let items = vec![
                    def_lbl,
                    SharedString::from("1.5×"),
                    SharedString::from("2×"),
                    SharedString::from("3×"),
                    SharedString::from("4×"),
                ];
                let saved_sc = wf
                    .as_ref()
                    .and_then(|w| self.config.comfyui.profile_for(&w.stem).scale_factor);
                let idx = saved_sc
                    .and_then(|sc| {
                        let target = if (sc - sc.round()).abs() < 1e-4 {
                            format!("{}×", sc.round() as u32)
                        } else {
                            format!("{sc:.1}×")
                        };
                        items.iter().position(|it| it.as_ref() == target)
                    })
                    .unwrap_or(0);
                (items, idx)
            }
            PickerKind::ComfyAspect => {
                let wf = self.active_bar_workflow_summary();
                let mut items: Vec<SharedString> = vec![comfy_default_ar_label(wf.as_ref())];
                if !self.comfy.server_info.aspect_ratios.is_empty() {
                    items.extend(
                        self.comfy.server_info
                            .aspect_ratios
                            .iter()
                            .cloned()
                            .map(SharedString::from),
                    );
                } else {
                    items.extend(
                        COMFY_DEFAULT_ASPECT_RATIOS
                            .iter()
                            .map(|s| SharedString::from(*s)),
                    );
                }
                let idx = self
                    .config
                    .comfyui
                    .aspect_ratio
                    .as_deref()
                    .and_then(|cur| {
                        items
                            .iter()
                            .enumerate()
                            .skip(1)
                            .find(|(_, s)| s.as_ref() == cur)
                            .map(|(i, _)| i)
                    })
                    .unwrap_or(0);
                (items, idx)
            }
            PickerKind::PromptEditWorkflow => {
                let base = self
                    .active_comfy_edit_workflow_stem()
                    .unwrap_or_else(|| "Top Bar".to_string());
                let mut items: Vec<SharedString> =
                    vec![SharedString::from(format!("Default ({base}) {AUTO_SYMBOL}"))];
                let edit_wfs = workflows_for_role(&self.comfy.workflows, WorkflowRole::Edit);
                items.extend(edit_wfs.iter().map(|w| SharedString::from(w.stem.clone())));
                let idx = self
                    .comfy
                    .edit_override_workflow
                    .as_deref()
                    .and_then(|ov| {
                        items
                            .iter()
                            .enumerate()
                            .skip(1)
                            .find(|(_, n)| n.as_ref() == ov)
                            .map(|(i, _)| i)
                    })
                    .unwrap_or(0);
                (items, idx)
            }
            PickerKind::PromptEditRes => {
                let base = self
                    .picker_display_label(PickerKind::ComfyEditRes)
                    .replace(AUTO_SYMBOL, "")
                    .trim()
                    .to_string();
                let def_lbl = if base.is_empty() {
                    SharedString::from(format!("Default (Top Bar) {AUTO_SYMBOL}"))
                } else {
                    SharedString::from(format!("Default ({base}) {AUTO_SYMBOL}"))
                };
                let mut items = vec![def_lbl];
                items.extend(
                    COMFY_EDIT_RES_PRESETS
                        .iter()
                        .map(|&(_, lbl)| SharedString::from(lbl)),
                );
                let idx = self
                    .comfy
                    .edit_override_res
                    .and_then(|r| {
                        let target = format_edit_res_label(r);
                        items
                            .iter()
                            .enumerate()
                            .skip(1)
                            .find(|(_, it)| it.as_ref() == target)
                            .map(|(i, _)| i)
                    })
                    .unwrap_or(0);
                (items, idx)
            }
            PickerKind::PromptPoseWorkflow => {
                let base = self
                    .active_comfy_pose_workflow_stem()
                    .unwrap_or_else(|| "Top Bar".to_string());
                let mut items: Vec<SharedString> =
                    vec![SharedString::from(format!("Default ({base}) {AUTO_SYMBOL}"))];
                let pose_wfs = workflows_for_role(&self.comfy.workflows, WorkflowRole::Pose);
                items.extend(pose_wfs.iter().map(|w| SharedString::from(w.stem.clone())));
                let idx = self
                    .comfy
                    .pose_override_workflow
                    .as_deref()
                    .and_then(|ov| {
                        items
                            .iter()
                            .enumerate()
                            .skip(1)
                            .find(|(_, n)| n.as_ref() == ov)
                            .map(|(i, _)| i)
                    })
                    .unwrap_or(0);
                (items, idx)
            }
            PickerKind::PromptPoseAspect => {
                let wf = self.active_comfy_pose_workflow_summary();
                let saved_ar = wf
                    .as_ref()
                    .and_then(|w| self.config.comfyui.profile_for(&w.stem).aspect_ratio);
                let base_full = saved_ar
                    .unwrap_or_else(|| comfy_default_ar_label(wf.as_ref()).to_string());
                let base_clean = compact_aspect_ratio_label(&base_full)
                    .replace(AUTO_SYMBOL, "")
                    .trim()
                    .to_string();
                let def_lbl = if base_clean.is_empty() {
                    SharedString::from(format!("Default (Top Bar) {AUTO_SYMBOL}"))
                } else {
                    SharedString::from(format!("Default ({base_clean}) {AUTO_SYMBOL}"))
                };
                let mut items: Vec<SharedString> = vec![def_lbl];
                if !self.comfy.server_info.aspect_ratios.is_empty() {
                    items.extend(
                        self.comfy
                            .server_info
                            .aspect_ratios
                            .iter()
                            .cloned()
                            .map(SharedString::from),
                    );
                } else {
                    items.extend(
                        COMFY_DEFAULT_ASPECT_RATIOS
                            .iter()
                            .map(|s| SharedString::from(*s)),
                    );
                }
                let idx = self
                    .comfy
                    .pose_override_ar
                    .as_deref()
                    .and_then(|cur| {
                        items
                            .iter()
                            .enumerate()
                            .skip(1)
                            .find(|(_, s)| s.as_ref() == cur)
                            .map(|(i, _)| i)
                    })
                    .unwrap_or(0);
                (items, idx)
            }
            PickerKind::ComfySampler => {
                let wf = self.active_comfy_workflow_summary();
                let mut items: Vec<SharedString> = vec![comfy_default_str_label(
                    wf.as_ref()
                        .and_then(|w| w.info.defaults.sampler_name.as_deref()),
                )];
                if !self.comfy.server_info.samplers.is_empty() {
                    items.extend(
                        self.comfy.server_info
                            .samplers
                            .iter()
                            .cloned()
                            .map(SharedString::from),
                    );
                } else {
                    items.extend(
                        COMFY_DEFAULT_SAMPLERS
                            .iter()
                            .map(|s| SharedString::from(*s)),
                    );
                }
                let idx = self
                    .config
                    .comfyui
                    .sampler_name
                    .as_deref()
                    .and_then(|cur| {
                        items
                            .iter()
                            .enumerate()
                            .skip(1)
                            .find(|(_, s)| s.as_ref() == cur)
                            .map(|(i, _)| i)
                    })
                    .unwrap_or(0);
                (items, idx)
            }
            PickerKind::ComfyScheduler => {
                let wf = self.active_comfy_workflow_summary();
                let mut items: Vec<SharedString> = vec![comfy_default_str_label(
                    wf.as_ref()
                        .and_then(|w| w.info.defaults.scheduler.as_deref()),
                )];
                if !self.comfy.server_info.schedulers.is_empty() {
                    items.extend(
                        self.comfy.server_info
                            .schedulers
                            .iter()
                            .cloned()
                            .map(SharedString::from),
                    );
                } else {
                    items.extend(
                        COMFY_DEFAULT_SCHEDULERS
                            .iter()
                            .map(|s| SharedString::from(*s)),
                    );
                }
                let idx = self
                    .config
                    .comfyui
                    .scheduler
                    .as_deref()
                    .and_then(|cur| {
                        items
                            .iter()
                            .enumerate()
                            .skip(1)
                            .find(|(_, s)| s.as_ref() == cur)
                            .map(|(i, _)| i)
                    })
                    .unwrap_or(0);
                (items, idx)
            }
            PickerKind::UiFont => {
                let items = build_curated_font_choices(
                    &self.overlays.installed_fonts,
                    "System Default",
                    &[
                        "Adwaita Sans",
                        "Inter",
                        "SF Pro",
                        "Helvetica Neue",
                        "Avenir Next",
                        "Noto Sans",
                        "IBM Plex Sans",
                        "Liberation Sans",
                        "Cantarell",
                        "iA Writer Quattro S",
                    ],
                    &self.config.ui.ui_font,
                );
                let cur = self.config.ui.ui_font.trim();
                let idx = if cur.is_empty() {
                    0
                } else {
                    items
                        .iter()
                        .enumerate()
                        .skip(1)
                        .find(|(_, s)| s.eq_ignore_ascii_case(cur))
                        .map(|(i, _)| i)
                        .unwrap_or(0)
                };
                (items, idx)
            }
            PickerKind::MonoFont => {
                let items = build_curated_font_choices(
                    &self.overlays.installed_fonts,
                    "System Mono",
                    &[
                        "JetBrainsMono Nerd Font",
                        "JetBrains Mono",
                        "SF Mono",
                        "Menlo",
                        "Monaco",
                        "iA Writer Mono S",
                        "iA Writer Duo S",
                        "iA Writer Duospace",
                        "Adwaita Mono",
                        "Cascadia Mono",
                        "Fira Code",
                        "IBM Plex Mono",
                        "Liberation Mono",
                        "DejaVu Sans Mono",
                    ],
                    &self.config.ui.mono_font,
                );
                let cur = self.config.ui.mono_font.trim();
                let idx = if cur.is_empty() {
                    0
                } else {
                    items
                        .iter()
                        .enumerate()
                        .skip(1)
                        .find(|(_, s)| s.eq_ignore_ascii_case(cur))
                        .map(|(i, _)| i)
                        .unwrap_or(0)
                };
                (items, idx)
            }
            PickerKind::DocFont => {
                let items = build_curated_font_choices(
                    &self.overlays.installed_fonts,
                    "Match UI",
                    &[
                        "iA Writer Quattro S",
                        "iA Writer Duo S",
                        "Iowan Old Style",
                        "New York",
                        "Noto Serif",
                        "Liberation Serif",
                        "Literata",
                        "Georgia",
                        "Adwaita Sans",
                        "Noto Sans",
                    ],
                    &self.config.ui.doc_font,
                );
                let cur = self.config.ui.doc_font.trim();
                let idx = if cur.is_empty() {
                    0
                } else {
                    items
                        .iter()
                        .enumerate()
                        .skip(1)
                        .find(|(_, s)| s.eq_ignore_ascii_case(cur))
                        .map(|(i, _)| i)
                        .unwrap_or(0)
                };
                (items, idx)
            }
            PickerKind::TableDelimiter => {
                let cur_byte = self
                    .doc.active_table
                    .as_ref()
                    .and_then(|wb| wb.delimited)
                    .map(|c| c.delimiter)
                    .unwrap_or(b',');
                let presets: &[(u8, &'static str)] = &[
                    (b',', "Comma (,)"),
                    (b'\t', "Tab (\\t)"),
                    (b'|', "Pipe (|)"),
                    (b';', "Semicolon (;)"),
                    (b' ', "Space ( )"),
                    (b':', "Colon (:)"),
                    (b'^', "Caret (^)"),
                    (b'~', "Tilde (~)"),
                ];
                let mut items: Vec<SharedString> = presets
                    .iter()
                    .map(|(_, l)| SharedString::from(*l))
                    .collect();
                let idx = if let Some(pos) = presets.iter().position(|(b, _)| *b == cur_byte) {
                    pos
                } else {
                    items.push(SharedString::from(format!("Custom ({})", cur_byte as char)));
                    items.len() - 1
                };
                (items, idx)
            }
            PickerKind::TableWriteQuotes => {
                let cur = self
                    .doc.active_table
                    .as_ref()
                    .and_then(|wb| wb.delimited)
                    .map(|c| c.quote_on_write)
                    .unwrap_or(QuoteWritePolicy::Minimal);
                let items = vec![
                    SharedString::from("All"),
                    SharedString::from("Minimal"),
                    SharedString::from("Never"),
                ];
                let idx = match cur {
                    QuoteWritePolicy::Always => 0,
                    QuoteWritePolicy::Minimal => 1,
                    QuoteWritePolicy::Never => 2,
                };
                (items, idx)
            }
            PickerKind::TableSheet => {
                if let Some(wb) = self.doc.active_table.as_ref() {
                    let items: Vec<SharedString> = wb
                        .sheets
                        .iter()
                        .map(|s| SharedString::from(format!("{} ({})", s.name, s.rows.len())))
                        .collect();
                    let idx = self
                        .doc.active_table_sheet
                        .min(items.len().saturating_sub(1));
                    (items, idx)
                } else {
                    (Vec::new(), 0)
                }
            }
            PickerKind::TableAxis => {
                if let Some(wb) = self.doc.active_table.as_ref()
                    && let Some(sh) = wb.active_sheet(self.doc.active_table_sheet)
                {
                    let mut items: Vec<SharedString> = Vec::with_capacity(sh.columns.len() + sh.rows.len());
                    for (c, col) in sh.columns.iter().enumerate() {
                        items.push(SharedString::from(format!(
                            "column[{}] ({} · {})",
                            col.key,
                            excel_col_letter(c),
                            col.header
                        )));
                    }
                    let col_count = sh.columns.len();
                    for (r, row) in sh.rows.iter().enumerate() {
                        let preview: String = row
                            .iter()
                            .take(2)
                            .map(|c| c.display())
                            .map(|s| s.trim().to_string())
                            .filter(|c| !c.is_empty())
                            .collect::<Vec<_>>()
                            .join(" · ");
                        if preview.is_empty() {
                            items.push(SharedString::from(format!("row[{}]", r + 1)));
                        } else {
                            let short: String = preview.chars().take(40).collect();
                            items.push(SharedString::from(format!("row[{}] · {short}", r + 1)));
                        }
                    }
                    let idx = if self.doc.active_table_axis_is_col {
                        self.doc
                            .active_table_selected_col
                            .unwrap_or(0)
                            .min(col_count.saturating_sub(1))
                    } else {
                        col_count
                            .saturating_add(self.doc.active_table_selected_row.unwrap_or(0))
                            .min(items.len().saturating_sub(1))
                    };
                    (items, idx)
                } else {
                    (Vec::new(), 0)
                }
            }
            PickerKind::TableCell => {
                if let Some(wb) = self.doc.active_table.as_ref()
                    && let Some(sh) = wb.active_sheet(self.doc.active_table_sheet)
                    && !sh.rows.is_empty()
                    && !sh.columns.is_empty()
                {
                    if self.doc.active_table_axis_is_col {
                        // Column-anchored Depth 3: list cells DOWN the active column!
                        let c = self
                            .doc
                            .active_table_selected_cell
                            .map(|(_, cc)| cc)
                            .or(self.doc.active_table_selected_col)
                            .unwrap_or(0)
                            .min(sh.columns.len().saturating_sub(1));
                        let col_letter = excel_col_letter(c);
                        let items: Vec<SharedString> = sh
                            .rows
                            .iter()
                            .enumerate()
                            .map(|(r, row)| {
                                let row_num = if sh.has_header { r + 2 } else { r + 1 };
                                let coord = format!("{col_letter}{row_num}");
                                let val = row.get(c).map(|v| v.display()).unwrap_or_default();
                                let short: String = val.trim().chars().take(32).collect();
                                if short.is_empty() {
                                    SharedString::from(format!("cell[{coord}] (row[{}])", r + 1))
                                } else {
                                    SharedString::from(format!(
                                        "cell[{coord}] (row[{}]: {short})",
                                        r + 1
                                    ))
                                }
                            })
                            .collect();
                        let idx = self
                            .doc
                            .active_table_selected_cell
                            .map(|(rr, _)| rr)
                            .or(self.doc.active_table_selected_row)
                            .unwrap_or(0)
                            .min(items.len().saturating_sub(1));
                        (items, idx)
                    } else {
                        // Row-anchored Depth 3: list cells ACROSS the active row!
                        let r = self
                            .doc
                            .active_table_selected_cell
                            .map(|(rr, _)| rr)
                            .or(self.doc.active_table_selected_row)
                            .unwrap_or(0)
                            .min(sh.rows.len().saturating_sub(1));
                        let row_num = if sh.has_header { r + 2 } else { r + 1 };
                        let items: Vec<SharedString> = sh
                            .columns
                            .iter()
                            .enumerate()
                            .map(|(c, col)| {
                                let val = sh
                                    .rows
                                    .get(r)
                                    .and_then(|row| row.get(c))
                                    .map(|s| s.display())
                                    .unwrap_or_default();
                                let short: String = val.trim().chars().take(32).collect();
                                let coord = format!("{}{row_num}", excel_col_letter(c));
                                if short.is_empty() {
                                    SharedString::from(format!("cell[{coord}] ({})", col.header))
                                } else {
                                    SharedString::from(format!(
                                        "cell[{coord}] ({}: {short})",
                                        col.header
                                    ))
                                }
                            })
                            .collect();
                        let idx = self
                            .doc
                            .active_table_selected_cell
                            .map(|(_, c)| c)
                            .or(self.doc.active_table_selected_col)
                            .unwrap_or(0)
                            .min(items.len().saturating_sub(1));
                        (items, idx)
                    }
                } else {
                    (Vec::new(), 0)
                }
            }
            PickerKind::StructuredPath => {
                if let Some(doc) = self.doc.active_structured.as_ref() {
                    let items: Vec<SharedString> = doc
                        .nodes
                        .iter()
                        .map(|n| SharedString::from(n.picker_label()))
                        .collect();
                    let idx = self
                        .doc.active_structured_node
                        .unwrap_or(0)
                        .min(items.len().saturating_sub(1));
                    (items, idx)
                } else {
                    (Vec::new(), 0)
                }
            }
            PickerKind::StructuredLevel(lvl) => {
                if let Some(doc) = self.doc.active_structured.as_ref() {
                    let chain = self.structured_ancestor_chain();
                    let parent = lvl.checked_sub(1).and_then(|p| chain.get(p).copied());
                    let sibs = self.structured_siblings_at_level(lvl);
                    let cur_at_lvl = chain.get(lvl).copied();
                    let items: Vec<SharedString> = sibs
                        .iter()
                        .filter_map(|&idx| {
                            let n = doc.nodes.get(idx)?;
                            let seg = Self::structured_segment_label(doc, idx, parent);
                            let val = if n.preview.is_empty() {
                                String::new()
                            } else {
                                format!(" = {}", n.preview)
                            };
                            Some(SharedString::from(format!(
                                "{seg}{val}  ({})",
                                n.line_span_label()
                            )))
                        })
                        .collect();
                    let sel_pos = cur_at_lvl
                        .and_then(|c| sibs.iter().position(|&i| i == c))
                        .unwrap_or(0)
                        .min(items.len().saturating_sub(1));
                    (items, sel_pos)
                } else {
                    (Vec::new(), 0)
                }
            }
            PickerKind::PdfPage => {
                if let Some(doc) = self.doc.active_pdf.as_ref() {
                    let total = doc.page_count();
                    let items: Vec<SharedString> = doc
                        .pages
                        .iter()
                        .map(|p| SharedString::from(p.breadcrumb_label(total)))
                        .collect();
                    let idx = self.doc.active_pdf_page.min(items.len().saturating_sub(1));
                    (items, idx)
                } else {
                    (Vec::new(), 0)
                }
            }
            PickerKind::HtmlSection => {
                if let Some(doc) = self.doc.active_html.as_ref() {
                    let mut items = vec![SharedString::from(format!(
                        "All sections ({})",
                        doc.sections.len()
                    ))];
                    items.extend(
                        doc.sections
                            .iter()
                            .map(|s| SharedString::from(s.breadcrumb_label())),
                    );
                    let idx = self
                        .doc.active_html_section
                        .map(|i| i + 1)
                        .unwrap_or(0)
                        .min(items.len().saturating_sub(1));
                    (items, idx)
                } else {
                    (Vec::new(), 0)
                }
            }
            PickerKind::HtmlLevel(lvl) => {
                if let Some(doc) = self.doc.active_html.as_ref() {
                    let chain = self.html_ancestor_chain();
                    let sibs = self.html_siblings_at_level(lvl);
                    let cur_at_lvl = chain.get(lvl).copied();
                    let mut items = Vec::new();
                    let offset = if lvl == 0 {
                        items.push(SharedString::from(format!(
                            "All sections ({})",
                            doc.sections.len()
                        )));
                        1
                    } else {
                        0
                    };
                    for &idx in &sibs {
                        if let Some(s) = doc.sections.get(idx) {
                            items.push(SharedString::from(s.breadcrumb_label()));
                        }
                    }
                    let sel_pos = cur_at_lvl
                        .and_then(|c| sibs.iter().position(|&i| i == c))
                        .map(|p| p + offset)
                        .unwrap_or(0)
                        .min(items.len().saturating_sub(1));
                    (items, sel_pos)
                } else {
                    (Vec::new(), 0)
                }
            }
            PickerKind::WordSection => {
                if let Some(doc) = self.doc.active_word.as_ref() {
                    let mut items = vec![SharedString::from(format!(
                        "All sections ({})",
                        doc.sections.len()
                    ))];
                    items.extend(
                        doc.sections
                            .iter()
                            .map(|s| SharedString::from(s.breadcrumb_label())),
                    );
                    let idx = self
                        .doc.active_word_section
                        .map(|i| i + 1)
                        .unwrap_or(0)
                        .min(items.len().saturating_sub(1));
                    (items, idx)
                } else {
                    (Vec::new(), 0)
                }
            }
            PickerKind::WordLevel(lvl) => {
                if let Some(doc) = self.doc.active_word.as_ref() {
                    let chain = self.word_ancestor_chain();
                    let sibs = self.word_siblings_at_level(lvl);
                    let cur_at_lvl = chain.get(lvl).copied();
                    let mut items = Vec::new();
                    let offset = if lvl == 0 {
                        items.push(SharedString::from(format!(
                            "All sections ({})",
                            doc.sections.len()
                        )));
                        1
                    } else {
                        0
                    };
                    for &idx in &sibs {
                        if let Some(s) = doc.sections.get(idx) {
                            items.push(SharedString::from(s.breadcrumb_label()));
                        }
                    }
                    let sel_pos = cur_at_lvl
                        .and_then(|c| sibs.iter().position(|&i| i == c))
                        .map(|p| p + offset)
                        .unwrap_or(0)
                        .min(items.len().saturating_sub(1));
                    (items, sel_pos)
                } else {
                    (Vec::new(), 0)
                }
            }
            PickerKind::DeckSlide => {
                if let Some(doc) = self.doc.active_deck.as_ref() {
                    let total = doc.slide_count();
                    let items: Vec<SharedString> = doc
                        .slides
                        .iter()
                        .map(|s| SharedString::from(s.breadcrumb_label(total)))
                        .collect();
                    let idx = self.doc.active_deck_slide.min(items.len().saturating_sub(1));
                    (items, idx)
                } else {
                    (Vec::new(), 0)
                }
            }
            PickerKind::MarkdownSection => {
                if !self.doc.active_md_tree.is_empty() {
                    let mut items = vec![SharedString::from(format!(
                        "Full document ({} nodes)",
                        self.doc.active_md_tree.nodes.len()
                    ))];
                    items.extend(
                        self.doc
                            .active_md_tree
                            .nodes
                            .iter()
                            .map(|n| SharedString::from(n.picker_label())),
                    );
                    let idx = self
                        .doc
                        .active_md_node
                        .map(|id| id + 1)
                        .unwrap_or(0)
                        .min(items.len().saturating_sub(1));
                    (items, idx)
                } else {
                    (Vec::new(), 0)
                }
            }
            PickerKind::MarkdownLevel(lvl) => {
                if !self.doc.active_md_tree.is_empty() {
                    let chain = self.md_ancestor_chain();
                    let sibs = self.md_siblings_at_level(lvl);
                    let cur_at_lvl = chain.get(lvl).copied();
                    let mut items = Vec::new();
                    let offset = if lvl == 0 {
                        items.push(SharedString::from(format!(
                            "Full document ({} top-level)",
                            self.doc.active_md_tree.roots.len()
                        )));
                        1
                    } else {
                        0
                    };
                    for &id in &sibs {
                        if let Some(n) = self.doc.active_md_tree.get(id) {
                            items.push(SharedString::from(n.picker_label()));
                        }
                    }
                    let sel_pos = cur_at_lvl
                        .and_then(|c| sibs.iter().position(|&id| id == c))
                        .map(|p| p + offset)
                        .unwrap_or(0)
                        .min(items.len().saturating_sub(1));
                    (items, sel_pos)
                } else {
                    (Vec::new(), 0)
                }
            }
            PickerKind::MarkdownPara => {
                let paras = self.active_md_paragraphs();
                let mut items: Vec<SharedString> = Vec::with_capacity(paras.len() + 1);
                items.push(SharedString::from(format!(
                    "All paragraphs ({})",
                    paras.len()
                )));
                for p in &paras {
                    items.push(SharedString::from(format!(
                        "paragraph[{}] · {}",
                        p.index, p.preview
                    )));
                }
                let sel_pos = self
                    .doc
                    .active_md_para
                    .unwrap_or(0)
                    .min(items.len().saturating_sub(1));
                (items, sel_pos)
            }
            PickerKind::MarkdownSent => {
                let sents = self.active_md_sentences();
                let mut items: Vec<SharedString> = Vec::with_capacity(sents.len() + 1);
                items.push(SharedString::from(format!(
                    "Whole paragraph ({} sentences)",
                    sents.len()
                )));
                for s in &sents {
                    items.push(SharedString::from(format!(
                        "sentence[{}] · {}",
                        s.index, s.preview
                    )));
                }
                let sel_pos = self
                    .doc
                    .active_md_sent
                    .unwrap_or(0)
                    .min(items.len().saturating_sub(1));
                (items, sel_pos)
            }
            PickerKind::MarkdownWord => {
                let words = self.active_md_words();
                let mut items: Vec<SharedString> = Vec::with_capacity(words.len() + 1);
                items.push(SharedString::from(format!(
                    "Whole sentence ({} words)",
                    words.len()
                )));
                for w in &words {
                    items.push(SharedString::from(format!(
                        "word[{}] · {}",
                        w.index, w.text
                    )));
                }
                let sel_pos = self
                    .doc
                    .active_md_word
                    .unwrap_or(0)
                    .min(items.len().saturating_sub(1));
                (items, sel_pos)
            }
            PickerKind::ExportDoc => {
                let mut items = Vec::new();
                if let Some(wb) = self.doc.active_table.as_ref() {
                    let stem = std::path::Path::new(&wb.rel_path)
                        .with_extension("")
                        .to_string_lossy()
                        .to_string();
                    if wb.kind.is_delimited() {
                        items.push(SharedString::from(format!("Excel (.xlsx) — {stem}.xlsx")));
                    } else {
                        items.push(SharedString::from(format!("CSV (.csv) — {stem}.csv")));
                    }
                }
                items.extend([
                    SharedString::from("Word (.docx) — Active doc (Auto preset)"),
                    SharedString::from("Word (.docx) — Business Plan"),
                    SharedString::from("Word (.docx) — Manuscript (Submission Serif)"),
                    SharedString::from("Word (.docx) — Clean Report"),
                    SharedString::from("PDF — Active doc (Auto preset)"),
                    SharedString::from("PDF — Business Plan (Cover + TOC)"),
                    SharedString::from("PDF — Manuscript (Submission Serif)"),
                    SharedString::from("PDF — Clean Report"),
                    SharedString::from("HTML — Active doc (Standalone)"),
                    SharedString::from("HTML — Business Plan (Cover + TOC)"),
                    SharedString::from("HTML — Manuscript (Serif)"),
                    SharedString::from("Word (.docx) — Compile entire project (all)"),
                    SharedString::from("PDF — Compile entire project (all)"),
                    SharedString::from("HTML — Compile entire project (all)"),
                ]);
                (items, 0)
            }
            PickerKind::DeckCompareA | PickerKind::DeckCompareB => {
                let target_path = if kind == PickerKind::DeckCompareA {
                    self.deck.compare_a.as_deref()
                } else {
                    self.deck.compare_b.as_deref()
                };
                let mut cur_idx = 0usize;
                let items: Vec<SharedString> = self
                    .deck
                    .items
                    .iter()
                    .enumerate()
                    .map(|(i, it)| {
                        if target_path == Some(it.path.as_path()) {
                            cur_idx = i;
                        }
                        let star = if it.starred { "★ " } else { "" };
                        let wf = if !it.meta.workflow.is_empty() {
                            format!(" ({})", it.meta.workflow)
                        } else {
                            String::new()
                        };
                        SharedString::from(format!("{}. {star}{}{wf}", i + 1, it.filename))
                    })
                    .collect();
                (items, cur_idx)
            }
            PickerKind::TableChartType => {
                let items: Vec<SharedString> = ChartKind::ALL
                    .iter()
                    .map(|k| SharedString::from(k.label()))
                    .collect();
                let cur = ChartKind::ALL
                    .iter()
                    .position(|&k| k == self.doc.table_chart_kind)
                    .unwrap_or(0);
                (items, cur)
            }
            PickerKind::TableChartX | PickerKind::TableChartY => {
                let items: Vec<SharedString> = self
                    .doc
                    .active_table
                    .as_ref()
                    .and_then(|wb| wb.active_sheet(self.doc.active_table_sheet))
                    .map(|sh| {
                        sh.columns
                            .iter()
                            .map(|c| {
                                SharedString::from(format!(
                                    "{} · {} ({})",
                                    excel_col_letter(c.index),
                                    c.header,
                                    c.col_type.label()
                                ))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let cur = if kind == PickerKind::TableChartX {
                    self.doc.table_chart_x_col
                } else {
                    self.doc.table_chart_y_col
                };
                let max_idx = items.len().saturating_sub(1);
                (items, cur.min(max_idx))
            }
            PickerKind::DocHistorySnapshot => {
                let items: Vec<SharedString> = self
                    .doc
                    .history_entries
                    .iter()
                    .enumerate()
                    .map(|(i, e)| {
                        SharedString::from(format!(
                            "{}. {} · {} ({} B)",
                            i + 1,
                            e.timestamp_display,
                            e.source.label(),
                            e.size_bytes
                        ))
                    })
                    .collect();
                let max_idx = items.len().saturating_sub(1);
                let cur = self.doc.history_selected.min(max_idx);
                (items, cur)
            }
            PickerKind::KoboBrushSize => {
                let items: Vec<SharedString> = crate::kobo::KOBO_BRUSH_PRESETS
                    .iter()
                    .map(|px| SharedString::from(format!("{px}px")))
                    .collect();
                let cur_px = self.kobo.brush_radius_px.round() as u32;
                let cur = crate::kobo::KOBO_BRUSH_PRESETS
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, p)| p.abs_diff(cur_px))
                    .map(|(i, _)| i)
                    .unwrap_or(3);
                (items, cur)
            }
            PickerKind::KoboOutpaintAspect => {
                let items: Vec<SharedString> = crate::kobo::KOBO_ASPECT_PRESETS
                    .iter()
                    .map(|&s| SharedString::from(s))
                    .collect();
                let cur = self
                    .kobo
                    .outpaint_aspect_preset
                    .and_then(|p| crate::kobo::KOBO_ASPECT_PRESETS.iter().position(|&s| s == p))
                    .unwrap_or(0);
                (items, cur)
            }
            PickerKind::KoboCropAspect => {
                let items: Vec<SharedString> = crate::kobo::KOBO_ASPECT_PRESETS
                    .iter()
                    .map(|&s| SharedString::from(s))
                    .collect();
                let cur = self
                    .kobo
                    .crop_aspect
                    .and_then(|(a, b)| {
                        let lbl = format!("{}:{}", a.round() as u32, b.round() as u32);
                        crate::kobo::KOBO_ASPECT_PRESETS.iter().position(|&s| s == lbl)
                    })
                    .unwrap_or(0);
                (items, cur)
            }
            PickerKind::KoboCropApply => {
                let items: Vec<SharedString> = crate::kobo::KOBO_CROP_APPLY_OPTIONS
                    .iter()
                    .map(|&s| SharedString::from(s))
                    .collect();
                (items, 0)
            }
            PickerKind::KoboGalleryScope => {
                let trash_lbl = if self.deck.trash_count > 0 {
                    format!("Trash ({})", self.deck.trash_count)
                } else {
                    "Trash".to_string()
                };
                let items = vec![
                    SharedString::from("Session Gallery"),
                    SharedString::from("Favorites"),
                    SharedString::from("All Galleries"),
                    SharedString::from(trash_lbl),
                ];
                let cur = match self.deck.scope {
                    DeckScope::Session => 0,
                    DeckScope::Starred => 1,
                    DeckScope::All => 2,
                    DeckScope::Trash => 3,
                };
                (items, cur)
            }
            PickerKind::EditGalleryRef
            | PickerKind::PoseGalleryRef
            | PickerKind::VisionGalleryRef => {
                let items: Vec<SharedString> = self
                    .deck
                    .items
                    .iter()
                    .filter(|it| !it.in_trash && it.path.is_file())
                    .map(|it| {
                        let slug = self
                            .prompt
                            .session_images
                            .iter()
                            .find(|d| d.filename == it.filename)
                            .map(|d| d.slug.clone())
                            .unwrap_or_else(|| it.filename.clone());
                        if slug == it.filename {
                            SharedString::from(it.filename.clone())
                        } else {
                            SharedString::from(format!("{slug} · {}", it.filename))
                        }
                    })
                    .collect();
                (items, 0)
            }
        }
    }


    pub(crate) fn open_picker(&mut self, kind: PickerKind, window: &mut Window, cx: &mut Context<Self>) {
        self.overlays.active_picker_anchor_bounds = None;
        self.overlays.active_picker_trigger_id = None;
        self.open_picker_anchored(kind, None, None, window, cx);
    }

    pub(crate) fn open_picker_anchored(
        &mut self,
        kind: PickerKind,
        trigger_id: Option<&'static str>,
        anchor_bounds: Option<Bounds<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Close competing transient popups so focus & arrows belong exclusively to this picker.
        self.prompt.history_popup_open = false;
        self.prompt.predictive_popup_open = false;
        self.prompt.predictive_items.clear();
        self.prompt.slash_matches.clear();
        if !kind.is_modal_picker() {
            self.results.global_search_open = false;
        }
        if kind.is_font_modal() && self.overlays.installed_fonts.is_empty() {
            self.overlays.installed_fonts = cx.text_system().all_font_names();
        }
        if matches!(
            kind,
            PickerKind::EditGalleryRef | PickerKind::PoseGalleryRef | PickerKind::VisionGalleryRef
        ) {
            if self.deck.items.is_empty() {
                self.refresh_deck_items();
            }
            let sess_name = self.active_session_name();
            self.refresh_session_image_descriptors(&sess_name);
        }
        let (items, cur_idx) = self.picker_items_and_current(kind);
        self.overlays.active_picker = Some(kind);
        self.overlays.active_picker_trigger_id = trigger_id;
        self.overlays.active_picker_anchor_bounds = anchor_bounds;
        self.overlays.picker_all_items = items.clone();
        self.overlays.picker_filtered = items;
        self.overlays.picker_selected_idx = cur_idx.min(self.overlays.picker_filtered.len().saturating_sub(1));
        self.overlays.picker_scroll.scroll_to_item(self.overlays.picker_selected_idx);
        self.overlays.picker_search_input.update(cx, |inp, cx| {
            inp.set_value("", window, cx);
            inp.focus(window, cx);
        });
        cx.notify();
    }


    pub(crate) fn toggle_picker(&mut self, kind: PickerKind, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlays.active_picker == Some(kind) {
            self.close_picker(window, cx);
        } else {
            self.open_picker(kind, window, cx);
        }
    }

    pub(crate) fn toggle_picker_anchored(
        &mut self,
        kind: PickerKind,
        trigger_id: &'static str,
        anchor_bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlays.active_picker == Some(kind)
            && self.overlays.active_picker_trigger_id == Some(trigger_id)
        {
            self.close_picker(window, cx);
        } else {
            self.open_picker_anchored(kind, Some(trigger_id), Some(anchor_bounds), window, cx);
        }
    }


    pub(crate) fn close_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prev = self.overlays.active_picker.take();
        self.overlays.active_picker_anchor_bounds = None;
        self.overlays.active_picker_trigger_id = None;
        self.overlays.picker_all_items.clear();
        self.overlays.picker_filtered.clear();
        self.overlays.picker_selected_idx = 0;
        if let Some(kind) = prev {
            if let Some(ret) = self.overlays.kbd_focus_return.take() {
                self.overlays.kbd_focus = Some(ret);
                self.kbd_focus_apply_gpui_focus(window, cx);
            } else if kind.is_modal_picker() || self.comfy.modal_open || self.overlays.font_modal_open {
                self.root_focus_handle.focus(window, cx);
            } else {
                self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
            }
        }
        cx.notify();
    }


    pub(crate) fn recompute_picker_matches(&mut self, cx: &mut Context<Self>) {
        let Some(kind) = self.overlays.active_picker else {
            return;
        };
        let q = self
            .overlays.picker_search_input
            .read(cx)
            .value()
            .trim()
            .to_lowercase();
        if q.is_empty() {
            let (items, cur_idx) = self.picker_items_and_current(kind);
            self.overlays.picker_all_items = items.clone();
            self.overlays.picker_filtered = items;
            self.overlays.picker_selected_idx = cur_idx.min(self.overlays.picker_filtered.len().saturating_sub(1));
        self.overlays.picker_scroll.scroll_to_item(self.overlays.picker_selected_idx);
        } else {
            let mut prefix_hits = Vec::new();
            let mut sub_hits = Vec::new();
            for item in &self.overlays.picker_all_items {
                let low = item.to_lowercase();
                if low.starts_with(&q) {
                    prefix_hits.push(item.clone());
                } else if low.contains(&q) {
                    sub_hits.push(item.clone());
                }
            }
            prefix_hits.extend(sub_hits);
            if kind == PickerKind::TableDelimiter {
                let raw_q = self.overlays.picker_search_input.read(cx).value().to_string();
                if let Some(ch_byte) = DelimitedConfig::parse_delimiter(&raw_q) {
                    let custom_lbl = SharedString::from(format!("Custom ({})", ch_byte as char));
                    if !prefix_hits
                        .iter()
                        .any(|s| parse_delim_picker_label(s.as_ref()) == Some(ch_byte))
                    {
                        prefix_hits.insert(0, custom_lbl);
                    }
                }
            }
            if matches!(kind, PickerKind::ProviderTimeout | PickerKind::ComfyTimeout) {
                let raw_q = self.overlays.picker_search_input.read(cx).value().to_string();
                let parsed = if kind == PickerKind::ProviderTimeout {
                    LlmProviderConfig::parse_timeout_input(&raw_q)
                } else {
                    ComfyProviderConfig::parse_timeout_input(&raw_q)
                };
                if let Ok(Some(secs)) = parsed {
                    let custom_lbl = SharedString::from(format_timeout_picker_value(Some(secs), 0));
                    if !prefix_hits
                        .iter()
                        .any(|s| parse_timeout_picker_label(s.as_ref()) == Some(Some(secs)))
                    {
                        prefix_hits.insert(0, custom_lbl);
                    }
                }
            }
            self.overlays.picker_filtered = prefix_hits;
            self.overlays.picker_selected_idx = 0;
            self.overlays.picker_scroll.scroll_to_item(0);
        }
        cx.notify();
    }


    pub(crate) fn confirm_selected_picker_item(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(kind) = self.overlays.active_picker else {
            return;
        };
        let Some(chosen) = self.overlays.picker_filtered.get(self.overlays.picker_selected_idx).cloned() else {
            self.close_picker(window, cx);
            return;
        };
        self.confirm_picker_item(kind, chosen, window, cx);
    }


    pub(crate) fn confirm_picker_item(
        &mut self,
        kind: PickerKind,
        chosen: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.overlays.active_picker = None;
        self.overlays.picker_all_items.clear();
        self.overlays.picker_filtered.clear();
        self.overlays.picker_selected_idx = 0;

        match kind {
            PickerKind::Session => {
                if let Some(sid) = self
                    .sessions
                    .iter()
                    .find(|s| s.name == chosen.as_ref())
                    .map(|s| s.id.clone())
                {
                    self.select_session(sid, window, cx);
                }
            }
            PickerKind::Provider => {
                let chosen_name = chosen
                    .as_ref()
                    .split(" [")
                    .next()
                    .unwrap_or(chosen.as_ref())
                    .trim();
                if let Some(pid) = self
                    .config
                    .providers
                    .llm
                    .iter()
                    .find(|p| p.name == chosen_name)
                    .map(|p| p.id.clone())
                {
                    self.switch_active_session_provider(&pid, cx);
                }
            }
            PickerKind::ProviderEditProfile => {
                let chosen_name = chosen
                    .as_ref()
                    .split(" [")
                    .next()
                    .unwrap_or(chosen.as_ref())
                    .trim();
                if let Some(pid) = self
                    .config
                    .providers
                    .llm
                    .iter()
                    .find(|p| p.name == chosen_name)
                    .map(|p| p.id.clone())
                {
                    self.save_current_provider_edit(cx);
                    self.load_provider_into_editor(&pid, window, cx);
                }
            }
            PickerKind::ProviderAddPreset => {
                if let Some((_, preset)) =
                    LlmProviderConfig::preset_catalog(&self.config.ollama.default_url)
                        .into_iter()
                        .find(|(label, _)| *label == chosen.as_ref())
                {
                    self.add_provider_preset(preset, window, cx);
                }
            }
            PickerKind::ProviderProtocol => {
                if let Some(&proto) = LlmProtocol::ALL
                    .iter()
                    .find(|pr| pr.label() == chosen.as_ref())
                {
                    let eid = self.llm.provider_edit_id.clone();
                    if let Some(p) = self.config.providers.find_by_id_mut(&eid) {
                        p.protocol = proto;
                        let cur_u = self.llm.provider_url_input.read(cx).value().trim().to_string();
                        if cur_u.is_empty()
                            || LlmProtocol::ALL
                                .iter()
                                .any(|pr| pr.default_base_url().eq_ignore_ascii_case(&cur_u))
                        {
                            let def_u = proto.default_base_url().to_string();
                            p.base_url = def_u.clone();
                            self.llm.provider_url_input.update(cx, |inp, cx| {
                                inp.set_value(def_u, window, cx);
                            });
                        }
                    }
                    self.persist_config();
                }
            }
            PickerKind::ProviderTimeout => {
                if let Some(val) = parse_timeout_picker_label(chosen.as_ref()) {
                    let eid = self.llm.provider_edit_id.clone();
                    if let Some(p) = self.config.providers.find_by_id_mut(&eid) {
                        p.timeout_secs = val.map(|n| if n == 0 { 0 } else { n.clamp(5, 86_400) });
                    }
                    self.persist_config();
                }
            }
            PickerKind::ComfyBar => {
                let chosen_name = chosen
                    .as_ref()
                    .split(" [")
                    .next()
                    .unwrap_or(chosen.as_ref())
                    .trim();
                if let Some(prof) = self
                    .config
                    .providers
                    .comfy
                    .iter()
                    .find(|p| p.name == chosen_name)
                    .cloned()
                {
                    if !prof.is_local() && !self.config.providers.global_online {
                        self.status_text = SharedString::from(format!(
                            "Global Online is OFF — toggle Online ON (top-left) to use external ComfyUI server '{}'",
                            prof.name
                        ));
                    } else {
                        self.load_comfy_profile_into_editor(&prof.id, window, cx);
                        self.status_text = SharedString::from(format!(
                            "ComfyUI server: {} ({})",
                            prof.name,
                            prof.scope_badge()
                        ));
                    }
                }
            }
            PickerKind::ComfyEditProfile => {
                let chosen_name = chosen
                    .as_ref()
                    .split(" [")
                    .next()
                    .unwrap_or(chosen.as_ref())
                    .trim();
                if let Some(cid) = self
                    .config
                    .providers
                    .comfy
                    .iter()
                    .find(|p| p.name == chosen_name)
                    .map(|p| p.id.clone())
                {
                    self.save_current_comfy_profile_edit(cx);
                    self.load_comfy_profile_into_editor(&cid, window, cx);
                }
            }
            PickerKind::ComfyAddPreset => {
                if let Some((_, preset)) =
                    ComfyProviderConfig::preset_catalog(&self.config.comfyui.url)
                        .into_iter()
                        .find(|(label, _)| *label == chosen.as_ref())
                {
                    self.add_comfy_preset(preset, window, cx);
                }
            }
            PickerKind::ComfyAuthMode => {
                if let Some(&mode) = ComfyAuthMode::ALL
                    .iter()
                    .find(|m| m.label() == chosen.as_ref())
                {
                    let eid = self.comfy.edit_id.clone();
                    if let Some(prof) = self.config.providers.find_comfy_by_id_mut(&eid) {
                        prof.auth_mode = mode;
                    }
                    self.sync_active_comfy_into_legacy();
                    let prof = self.config.providers.active_comfy(&eid);
                    let field_val = match mode {
                        ComfyAuthMode::Header => prof.auth_header_name,
                        _ => prof.auth_username,
                    };
                    self.comfy.auth_user_input.update(cx, |inp, cx| {
                        inp.set_value(field_val, window, cx);
                    });
                    self.persist_config();
                }
            }
            PickerKind::ComfyTimeout => {
                if let Some(val) = parse_timeout_picker_label(chosen.as_ref()) {
                    let eid = self.comfy.edit_id.clone();
                    if let Some(prof) = self.config.providers.find_comfy_by_id_mut(&eid) {
                        prof.timeout_secs = val.map(|n| if n == 0 { 0 } else { n.clamp(10, 86_400) });
                    }
                    self.persist_config();
                }
            }
            PickerKind::Model => {
                if self.is_model_online_only(chosen.as_ref()) && !self.config.providers.global_online {
                    self.status_text = SharedString::from(format!(
                        "Global Online is OFF — toggle Online ON (top-left) to use online-only model '{}'",
                        chosen
                    ));
                    return;
                }
                let prev_thinking = self.llm.thinking_enabled;
                self.llm.selected_model = chosen.to_string();
                self.persist_active_session_model();
                self.apply_model_profile_for_active_model();
                self.probe_active_model_thinking_async(cx);
                self.refresh_gpu_telemetry(cx);
                let mut msg = format!("Model: {}", self.llm.selected_model);
                if prev_thinking && !self.llm.thinking_enabled {
                    msg = format!("{msg} • Thinking OFF (unsupported)");
                } else if !prev_thinking && self.llm.thinking_enabled {
                    msg = format!("{msg} • Thinking ON");
                }
                if let Some(warn) =
                    repeat_penalty_warning(&self.llm.selected_model, self.llm.repeat_penalty)
                {
                    msg = format!("{msg} — ⚠ {warn}");
                }
                self.status_text = SharedString::from(msg);
            }
            PickerKind::WorkspaceDoc => {
                let clean = chosen.as_ref().trim_end_matches(" ●").to_string();
                if self.workspace.draft_stash.contains_key(&clean) {
                    self.restore_stashed_draft(&clean, window, cx);
                } else {
                    self.open_workspace_doc(&clean, Some(window), cx);
                }
            }
            PickerKind::ZenReferenceDoc => {
                let sel = chosen.as_ref();
                if sel == "Preview (Current)" {
                    self.select_zen_reference_tab(None, cx);
                } else if sel == "+ Open external file…" {
                    self.browse_external_zen_reference(window, cx);
                } else if let Some(ext_path) = sel.strip_prefix("ext: ") {
                    self.open_zen_reference_doc(
                        ZenRefSource::External(PathBuf::from(ext_path)),
                        cx,
                    );
                } else {
                    let clean = sel.trim_end_matches(" •").to_string();
                    self.open_zen_reference_doc(ZenRefSource::Workspace(clean), cx);
                }
            }
            PickerKind::ComfyWorkflow => {
                self.set_session_comfy_workflow(chosen.as_ref(), cx);
            }
            PickerKind::ComfyEditWorkflow => {
                self.set_edit_comfy_workflow(chosen.as_ref(), cx);
            }
            PickerKind::ComfyPoseWorkflow => {
                self.set_pose_comfy_workflow(chosen.as_ref(), cx);
            }
            PickerKind::ComfyInpaintWorkflow => {
                self.set_inpaint_comfy_workflow(chosen.as_ref(), cx);
            }
            PickerKind::ComfyOutpaintWorkflow => {
                self.set_outpaint_comfy_workflow(chosen.as_ref(), cx);
            }
            PickerKind::ComfyEraseWorkflow => {
                self.set_erase_comfy_workflow(chosen.as_ref(), cx);
            }
            PickerKind::ComfyCutoutWorkflow => {
                self.set_cutout_comfy_workflow(chosen.as_ref(), cx);
            }
            PickerKind::ComfyUpscaleWorkflow => {
                self.set_upscale_comfy_workflow(chosen.as_ref(), cx);
            }
            PickerKind::ComfyEditRes => {
                let s = chosen.as_ref().trim();
                let res_val = if is_auto_dropdown_label(s) {
                    None
                } else {
                    parse_edit_res_token(s)
                };
                self.config.comfyui.edit_resolution = res_val;
                if let Some(stem) = self.active_comfy_edit_workflow_stem() {
                    let mut prof = self.config.comfyui.profile_for(&stem);
                    prof.edit_resolution = res_val;
                    self.config.comfyui.set_profile_for(&stem, prof);
                }
                self.persist_config();
            }
            PickerKind::ReasoningEffort => {
                let effort = ReasoningEffort::from_str_lossy(chosen.as_ref());
                self.set_reasoning_effort(effort, cx);
            }
            PickerKind::ComfyUpscaleScale => {
                let s = chosen.as_ref().trim();
                let sc_val = if is_auto_dropdown_label(s) {
                    None
                } else {
                    s.trim_end_matches('×')
                        .trim_end_matches('x')
                        .trim()
                        .parse::<f32>()
                        .ok()
                };
                self.config.comfyui.scale_factor = sc_val;
                if let Some(stem) = self.active_comfy_upscale_workflow_stem() {
                    let mut prof = self.config.comfyui.profile_for(&stem);
                    prof.scale_factor = sc_val;
                    self.config.comfyui.set_profile_for(&stem, prof);
                }
                self.persist_config();
            }
            PickerKind::ComfyAspect => {
                let s = chosen.as_ref().trim();
                self.config.comfyui.aspect_ratio = if is_auto_dropdown_label(s) {
                    None
                } else {
                    Some(s.to_string())
                };
                self.persist_active_comfy_workflow_profile();
            }
            PickerKind::PromptEditWorkflow => {
                let s = chosen.as_ref().trim();
                self.comfy.edit_override_workflow = if is_auto_dropdown_label(s) {
                    None
                } else {
                    Some(s.to_string())
                };
                self.status_text = SharedString::from(match &self.comfy.edit_override_workflow {
                    Some(wf) => format!("Edit override workflow: {wf} (top bar default unchanged)"),
                    None => "Edit workflow override cleared (using top bar default)".to_string(),
                });
            }
            PickerKind::PromptEditRes => {
                let s = chosen.as_ref().trim();
                self.comfy.edit_override_res = if is_auto_dropdown_label(s) {
                    None
                } else {
                    parse_edit_res_token(s)
                };
                self.status_text = SharedString::from(match self.comfy.edit_override_res {
                    Some(res) => format!(
                        "Edit override resolution: {} (top bar default unchanged)",
                        format_edit_res_label(res)
                    ),
                    None => "Edit resolution override cleared (using top bar default)".to_string(),
                });
            }
            PickerKind::PromptPoseWorkflow => {
                let s = chosen.as_ref().trim();
                self.comfy.pose_override_workflow = if is_auto_dropdown_label(s) {
                    None
                } else {
                    Some(s.to_string())
                };
                self.status_text = SharedString::from(match &self.comfy.pose_override_workflow {
                    Some(wf) => format!("Pose override workflow: {wf} (top bar default unchanged)"),
                    None => "Pose workflow override cleared (using top bar default)".to_string(),
                });
            }
            PickerKind::PromptPoseAspect => {
                let s = chosen.as_ref().trim();
                self.comfy.pose_override_ar = if is_auto_dropdown_label(s) {
                    None
                } else {
                    Some(s.to_string())
                };
                self.status_text = SharedString::from(match &self.comfy.pose_override_ar {
                    Some(ar) => format!(
                        "Pose override aspect ratio: {} (top bar default unchanged)",
                        compact_aspect_ratio_label(ar)
                    ),
                    None => "Pose aspect ratio override cleared (using top bar default)".to_string(),
                });
            }
            PickerKind::ComfySampler => {
                let s = chosen.as_ref().trim();
                self.config.comfyui.sampler_name = if is_auto_dropdown_label(s) {
                    None
                } else {
                    Some(s.to_string())
                };
                self.persist_active_comfy_workflow_profile();
            }
            PickerKind::ComfyScheduler => {
                let s = chosen.as_ref().trim();
                self.config.comfyui.scheduler = if is_auto_dropdown_label(s) {
                    None
                } else {
                    Some(s.to_string())
                };
                self.persist_active_comfy_workflow_profile();
            }
            PickerKind::UiFont => {
                let s = chosen.as_ref().trim();
                self.config.ui.ui_font = if is_auto_dropdown_label(s) {
                    String::new()
                } else {
                    s.to_string()
                };
                self.apply_current_theme(Some(window), cx);
                self.persist_config();
                self.status_text = SharedString::from(format!(
                    "UI font: {}",
                    if self.config.ui.ui_font.is_empty() {
                        "System Default"
                    } else {
                        &self.config.ui.ui_font
                    }
                ));
            }
            PickerKind::MonoFont => {
                let s = chosen.as_ref().trim();
                self.config.ui.mono_font = if is_auto_dropdown_label(s) {
                    String::new()
                } else {
                    s.to_string()
                };
                self.apply_current_theme(Some(window), cx);
                self.persist_config();
                self.status_text = SharedString::from(format!(
                    "Prompt / Mono font: {}",
                    if self.config.ui.mono_font.is_empty() {
                        "System Mono"
                    } else {
                        &self.config.ui.mono_font
                    }
                ));
            }
            PickerKind::DocFont => {
                let s = chosen.as_ref().trim();
                self.config.ui.doc_font = if is_auto_dropdown_label(s) {
                    String::new()
                } else {
                    s.to_string()
                };
                self.persist_config();
                self.status_text = SharedString::from(format!(
                    "Document font: {}",
                    if self.config.ui.doc_font.is_empty() {
                        "Match UI"
                    } else {
                        &self.config.ui.doc_font
                    }
                ));
            }
            PickerKind::TableDelimiter => {
                if let Some(delim) = parse_delim_picker_label(chosen.as_ref()) {
                    self.update_active_table_delim_config(
                        |c| c.delimiter = delim,
                        Some(window),
                        cx,
                    );
                }
            }
            PickerKind::TableWriteQuotes => {
                if let Some(pol) = QuoteWritePolicy::parse(chosen.as_ref()) {
                    self.update_active_table_delim_config(
                        |c| c.quote_on_write = pol,
                        Some(window),
                        cx,
                    );
                }
            }
            PickerKind::TableSheet => {
                if let Some(wb) = self.doc.active_table.as_ref()
                    && let Some(idx) = wb.sheets.iter().position(|s| {
                        format!("{} ({})", s.name, s.rows.len()) == chosen.as_ref()
                            || s.name.eq_ignore_ascii_case(chosen.as_ref())
                    })
                {
                    let name = wb.sheets[idx].name.clone();
                    self.doc.active_table_sheet = idx;
                    self.doc.active_table_page = 0;
                    self.doc.active_table_selected_col = None;
                    self.doc.active_table_selected_row = None;
                    self.doc.active_table_selected_cell = None;
                    self.workspace.dataspace_depth = 1;
                    self.doc.table_scroll.scroll_to_item(0);
                    self.doc.table_h_scroll.set_offset(point(px(0.), px(0.)));
                    self.doc.pending_table_scroll = None;
                    self.doc.pending_table_h_col = None;
                    self.refresh_predictive_sources();
                    self.status_text = SharedString::from(format!("Worksheet: {name}"));
                }
            }
            PickerKind::TableAxis => {
                if let Some(wb) = self.doc.active_table.as_ref()
                    && let Some(sh) = wb.active_sheet(self.doc.active_table_sheet)
                {
                    let sh_ident = format_dataspace_ident(&sh.name);
                    let rel = wb.rel_path.clone();
                    if let Some(rest) = chosen.as_ref().strip_prefix("column[")
                        && let Some(key) = rest.split(']').next()
                        && let Some(c) = sh.columns.iter().position(|col| col.key == key)
                    {
                        let col_key = sh.columns[c].key.clone();
                        self.doc.active_table_axis_is_col = true;
                        let keep_row = if self.workspace.dataspace_depth >= 3 {
                            self.doc
                                .active_table_selected_cell
                                .map(|(r, _)| r)
                                .or(self.doc.active_table_selected_row)
                        } else {
                            None
                        };
                        self.doc.active_table_selected_col = Some(c);
                        if let Some(r) = keep_row {
                            self.doc.active_table_selected_row = Some(r);
                            self.doc.active_table_selected_cell = Some((r, c));
                            self.workspace.dataspace_depth = 3;
                            self.scroll_table_row_col_into_view(Some(r), Some(c), false);
                        } else {
                            self.doc.active_table_selected_row = None;
                            self.doc.active_table_selected_cell = None;
                            self.workspace.dataspace_depth = 2;
                            self.scroll_table_row_col_into_view(None, Some(c), false);
                        }
                        self.status_text =
                            SharedString::from(format!("{rel}::{sh_ident}.column[{col_key}]"));
                    } else if let Some(rest) = chosen.as_ref().strip_prefix("row[")
                        && let Some(num_str) = rest.split(']').next()
                        && let Ok(row_1based) = num_str.parse::<usize>()
                        && row_1based >= 1
                        && !sh.rows.is_empty()
                    {
                        let r = (row_1based - 1).min(sh.rows.len().saturating_sub(1));
                        self.doc.active_table_axis_is_col = false;
                        let keep_col = if self.workspace.dataspace_depth >= 3 {
                            self.doc
                                .active_table_selected_cell
                                .map(|(_, c)| c)
                                .or(self.doc.active_table_selected_col)
                        } else {
                            None
                        };
                        self.doc.active_table_selected_row = Some(r);
                        if let Some(c) = keep_col {
                            self.doc.active_table_selected_col = Some(c);
                            self.doc.active_table_selected_cell = Some((r, c));
                            self.workspace.dataspace_depth = 3;
                            self.scroll_table_row_col_into_view(Some(r), Some(c), false);
                        } else {
                            self.doc.active_table_selected_col = None;
                            self.doc.active_table_selected_cell = None;
                            self.workspace.dataspace_depth = 2;
                            self.scroll_table_row_col_into_view(Some(r), None, false);
                        }
                        self.status_text =
                            SharedString::from(format!("{rel}::{sh_ident}.row[{}]", r + 1));
                    }
                }
            }
            PickerKind::TableCell => {
                if let Some(rest) = chosen.as_ref().strip_prefix("cell[")
                    && let Some(coord) = rest.split(']').next()
                    && let Some((excel_r, c)) = jinrai_core::parse_a1_cell(coord)
                    && let Some(wb) = self.doc.active_table.as_ref()
                    && let Some(sh) = wb.active_sheet(self.doc.active_table_sheet)
                    && !sh.rows.is_empty()
                    && c < sh.columns.len()
                {
                    let r = if sh.has_header {
                        excel_r.saturating_sub(2)
                    } else {
                        excel_r.saturating_sub(1)
                    }
                    .min(sh.rows.len().saturating_sub(1));
                    let sh_ident = format_dataspace_ident(&sh.name);
                    let rel = wb.rel_path.clone();
                    self.doc.active_table_selected_row = Some(r);
                    self.doc.active_table_selected_col = Some(c);
                    self.doc.active_table_selected_cell = Some((r, c));
                    self.workspace.dataspace_depth = 3;
                    self.scroll_table_row_col_into_view(Some(r), Some(c), false);
                    self.status_text =
                        SharedString::from(format!("{rel}::{sh_ident}.cell[{coord}]"));
                }
            }
            PickerKind::StructuredPath => {
                if let Some(doc) = self.doc.active_structured.as_ref() {
                    let found_idx = doc
                        .nodes
                        .iter()
                        .position(|n| n.picker_label() == chosen.as_ref() || n.path == chosen.as_ref())
                        .or_else(|| {
                            doc.find_node_by_target(chosen.as_ref()).and_then(|node| {
                                doc.nodes.iter().position(|n| {
                                    n.path == node.path
                                        && n.line_start == node.line_start
                                        && n.entry_start == node.entry_start
                                })
                            })
                        });
                    if let Some(idx) = found_idx
                        && let Some(node) = doc.nodes.get(idx)
                    {
                        let path = node.path.clone();
                        let span = node.line_span_label();
                        let line_start = node.line_start;
                        let span_lines = node.line_end.saturating_sub(node.line_start) + 1;
                        let depth = node.depth;
                        self.doc.active_structured_node = Some(idx);
                        self.workspace.dataspace_depth = (depth as u8).max(1);
                        self.scroll_structured_line_into_view(line_start, span_lines, true);
                        self.refresh_predictive_sources();
                        self.status_text =
                            SharedString::from(format!("Jumped to {path} ({span})"));
                    }
                }
            }
            PickerKind::StructuredLevel(lvl) => {
                if let Some(doc) = self.doc.active_structured.as_ref() {
                    let chain = self.structured_ancestor_chain();
                    let parent = lvl.checked_sub(1).and_then(|p| chain.get(p).copied());
                    let sibs = self.structured_siblings_at_level(lvl);
                    let found_idx = sibs.iter().copied().find(|&idx| {
                        let Some(n) = doc.nodes.get(idx) else {
                            return false;
                        };
                        let seg = Self::structured_segment_label(doc, idx, parent);
                        let val = if n.preview.is_empty() {
                            String::new()
                        } else {
                            format!(" = {}", n.preview)
                        };
                        let label = format!("{seg}{val}  ({})", n.line_span_label());
                        label == chosen.as_ref() || seg == chosen.as_ref() || n.path == chosen.as_ref()
                    });
                    if let Some(idx) = found_idx
                        && let Some(node) = doc.nodes.get(idx)
                    {
                        let path = node.path.clone();
                        let span = node.line_span_label();
                        let line_start = node.line_start;
                        let span_lines = node.line_end.saturating_sub(node.line_start) + 1;
                        let depth = node.depth;
                        self.doc.active_structured_node = Some(idx);
                        self.workspace.dataspace_depth = (depth as u8).max(1);
                        self.scroll_structured_line_into_view(line_start, span_lines, true);
                        self.refresh_predictive_sources();
                        self.status_text =
                            SharedString::from(format!("Jumped to {path} ({span})"));
                    }
                }
            }
            PickerKind::PdfPage => {
                if let Some(doc) = self.doc.active_pdf.as_ref() {
                    let total = doc.page_count();
                    let found_idx = doc
                        .pages
                        .iter()
                        .position(|p| p.breadcrumb_label(total) == chosen.as_ref())
                        .or_else(|| {
                            chosen
                                .as_ref()
                                .split_whitespace()
                                .nth(1)
                                .and_then(|n| n.parse::<usize>().ok())
                                .filter(|&n| n >= 1 && n <= total)
                                .map(|n| n - 1)
                        });
                    if let Some(idx) = found_idx {
                        self.workspace.dataspace_depth = self.workspace.dataspace_depth.max(1);
                        self.select_pdf_page(idx, Some(window), cx);
                    }
                }
            }
            PickerKind::HtmlSection => {
                if let Some(doc) = self.doc.active_html.as_ref() {
                    if chosen.as_ref().starts_with("All sections") {
                        self.select_html_section(None, Some(window), cx);
                    } else if let Some(idx) = doc
                        .sections
                        .iter()
                        .position(|s| s.breadcrumb_label() == chosen.as_ref())
                        .or_else(|| doc.find_section_by_query(chosen.as_ref()))
                    {
                        self.select_html_section(Some(idx), Some(window), cx);
                    }
                }
            }
            PickerKind::HtmlLevel(lvl) => {
                if let Some(doc) = self.doc.active_html.as_ref() {
                    if chosen.as_ref().starts_with("All sections") {
                        self.select_html_section(None, Some(window), cx);
                    } else {
                        let sibs = self.html_siblings_at_level(lvl);
                        let found_idx = sibs
                            .iter()
                            .copied()
                            .find(|&i| {
                                doc.sections
                                    .get(i)
                                    .is_some_and(|s| s.breadcrumb_label() == chosen.as_ref())
                            })
                            .or_else(|| doc.find_section_by_query(chosen.as_ref()));
                        if let Some(idx) = found_idx {
                            self.select_html_section(Some(idx), Some(window), cx);
                        }
                    }
                }
            }
            PickerKind::WordSection => {
                if let Some(doc) = self.doc.active_word.as_ref() {
                    if chosen.as_ref().starts_with("All sections") {
                        self.select_word_section(None, Some(window), cx);
                    } else if let Some(idx) = doc
                        .sections
                        .iter()
                        .position(|s| s.breadcrumb_label() == chosen.as_ref())
                        .or_else(|| doc.find_section_by_query(chosen.as_ref()))
                    {
                        self.select_word_section(Some(idx), Some(window), cx);
                    }
                }
            }
            PickerKind::WordLevel(lvl) => {
                if let Some(doc) = self.doc.active_word.as_ref() {
                    if chosen.as_ref().starts_with("All sections") {
                        self.select_word_section(None, Some(window), cx);
                    } else {
                        let sibs = self.word_siblings_at_level(lvl);
                        let found_idx = sibs
                            .iter()
                            .copied()
                            .find(|&i| {
                                doc.sections
                                    .get(i)
                                    .is_some_and(|s| s.breadcrumb_label() == chosen.as_ref())
                            })
                            .or_else(|| doc.find_section_by_query(chosen.as_ref()));
                        if let Some(idx) = found_idx {
                            self.select_word_section(Some(idx), Some(window), cx);
                        }
                    }
                }
            }
            PickerKind::DeckSlide => {
                if let Some(doc) = self.doc.active_deck.as_ref() {
                    let total = doc.slide_count();
                    let found_idx = doc
                        .slides
                        .iter()
                        .position(|s| s.breadcrumb_label(total) == chosen.as_ref())
                        .or_else(|| {
                            chosen
                                .as_ref()
                                .split_whitespace()
                                .nth(1)
                                .and_then(|n| n.parse::<usize>().ok())
                                .filter(|&n| n >= 1 && n <= total)
                                .map(|n| n - 1)
                        });
                    if let Some(idx) = found_idx {
                        self.workspace.dataspace_depth = self.workspace.dataspace_depth.max(1);
                        self.select_deck_slide(idx, Some(window), cx);
                    }
                }
            }
            PickerKind::MarkdownSection => {
                if chosen.as_ref().starts_with("Full document")
                    || chosen.as_ref().starts_with("All sections")
                {
                    self.select_md_node(None, Some(window), cx);
                } else if let Some(id) = self
                    .doc
                    .active_md_tree
                    .nodes
                    .iter()
                    .position(|n| n.picker_label() == chosen.as_ref())
                    .or_else(|| {
                        self.doc
                            .active_md_tree
                            .resolve(chosen.as_ref())
                            .map(|n| n.id)
                    })
                {
                    self.select_md_node(Some(id), Some(window), cx);
                }
            }
            PickerKind::MarkdownLevel(lvl) => {
                if chosen.as_ref().starts_with("Full document")
                    || chosen.as_ref().starts_with("All sections")
                {
                    self.select_md_node(None, Some(window), cx);
                } else {
                    let sibs = self.md_siblings_at_level(lvl);
                    let found_id = sibs
                        .iter()
                        .copied()
                        .find(|&id| {
                            self.doc
                                .active_md_tree
                                .get(id)
                                .is_some_and(|n| n.picker_label() == chosen.as_ref())
                        })
                        .or_else(|| {
                            self.doc
                                .active_md_tree
                                .resolve(chosen.as_ref())
                                .map(|n| n.id)
                        });
                    if let Some(id) = found_id {
                        self.select_md_node(Some(id), Some(window), cx);
                    }
                }
            }
            PickerKind::MarkdownPara => {
                if chosen.as_ref().starts_with("All paragraphs") {
                    self.select_md_para(None, Some(window), cx);
                } else if let Some(rest) = chosen.as_ref().strip_prefix("paragraph[")
                    && let Some((num_str, _)) = rest.split_once(']')
                    && let Ok(p) = num_str.trim().parse::<usize>()
                {
                    self.select_md_para(Some(p), Some(window), cx);
                }
            }
            PickerKind::MarkdownSent => {
                if chosen.as_ref().starts_with("Whole paragraph") {
                    self.select_md_sent(None, Some(window), cx);
                } else if let Some(rest) = chosen.as_ref().strip_prefix("sentence[")
                    && let Some((num_str, _)) = rest.split_once(']')
                    && let Ok(s) = num_str.trim().parse::<usize>()
                {
                    self.select_md_sent(Some(s), Some(window), cx);
                }
            }
            PickerKind::MarkdownWord => {
                if chosen.as_ref().starts_with("Whole sentence") {
                    self.select_md_word(None, Some(window), cx);
                } else if let Some(rest) = chosen.as_ref().strip_prefix("word[")
                    && let Some((num_str, _)) = rest.split_once(']')
                    && let Ok(w) = num_str.trim().parse::<usize>()
                {
                    self.select_md_word(Some(w), Some(window), cx);
                }
            }
            PickerKind::ExportDoc => {
                if chosen.as_ref().starts_with("Excel (.xlsx)") {
                    self.export_active_table_quick(true, cx);
                } else if chosen.as_ref().starts_with("CSV (.csv)") {
                    self.export_active_table_quick(false, cx);
                } else {
                    let (fmt, arg) = match chosen.as_ref() {
                        "Word (.docx) — Active doc (Auto preset)" => (ExportFormat::Docx, ""),
                        "Word (.docx) — Business Plan" => (ExportFormat::Docx, "business"),
                        "Word (.docx) — Manuscript (Submission Serif)" => (ExportFormat::Docx, "manuscript"),
                        "Word (.docx) — Clean Report" => (ExportFormat::Docx, "clean"),
                        "PDF — Active doc (Auto preset)" => (ExportFormat::Pdf, ""),
                        "PDF — Business Plan (Cover + TOC)" => (ExportFormat::Pdf, "business"),
                        "PDF — Manuscript (Submission Serif)" => (ExportFormat::Pdf, "manuscript"),
                        "PDF — Clean Report" => (ExportFormat::Pdf, "clean"),
                        "HTML — Active doc (Standalone)" => (ExportFormat::Html, ""),
                        "HTML — Business Plan (Cover + TOC)" => (ExportFormat::Html, "business"),
                        "HTML — Manuscript (Serif)" => (ExportFormat::Html, "manuscript"),
                        "Word (.docx) — Compile entire project (all)" => (ExportFormat::Docx, "all"),
                        "PDF — Compile entire project (all)" => (ExportFormat::Pdf, "all"),
                        "HTML — Compile entire project (all)" => (ExportFormat::Html, "all"),
                        _ => (ExportFormat::Pdf, ""),
                    };
                    let _ = self.run_workspace_export(fmt, arg, Some(window), cx);
                }
            }
            PickerKind::DeckCompareA | PickerKind::DeckCompareB => {
                let is_b = kind == PickerKind::DeckCompareB;
                let idx_opt = chosen
                    .as_ref()
                    .split_once('.')
                    .and_then(|(num, _)| num.trim().parse::<usize>().ok())
                    .and_then(|n| n.checked_sub(1))
                    .filter(|&i| i < self.deck.items.len());
                if let Some(idx) = idx_opt {
                    let path = self.deck.items[idx].path.clone();
                    self.set_deck_compare_slot(is_b, path, true, cx);
                    self.hydrate_deck_compare_slots(cx);
                }
            }
            PickerKind::TableChartType => {
                if let Some(ck) = ChartKind::parse(chosen.as_ref()) {
                    self.doc.table_chart_kind = ck;
                    self.doc.table_chart_open = true;
                }
            }
            PickerKind::TableChartX | PickerKind::TableChartY => {
                if let Some(col_letter) = chosen.as_ref().split('·').next()
                    && let Some(wb) = self.doc.active_table.as_ref()
                    && let Some(sheet) = wb.active_sheet(self.doc.active_table_sheet)
                    && let Some(idx) = sheet.resolve_column_index(col_letter.trim())
                {
                    if kind == PickerKind::TableChartX {
                        self.doc.table_chart_x_col = idx;
                    } else {
                        self.doc.table_chart_y_col = idx;
                    }
                    self.doc.table_chart_open = true;
                }
            }
            PickerKind::DocHistorySnapshot => {
                let idx_opt = chosen
                    .as_ref()
                    .split_once('.')
                    .and_then(|(num, _)| num.trim().parse::<usize>().ok())
                    .and_then(|n| n.checked_sub(1))
                    .filter(|&i| i < self.doc.history_entries.len());
                if let Some(idx) = idx_opt {
                    self.select_doc_history_snapshot(idx, Some(window), cx);
                }
            }
            PickerKind::KoboBrushSize => {
                if let Ok(px_val) = chosen.as_ref().trim_end_matches("px").trim().parse::<f32>() {
                    self.kobo_mask_set_radius(px_val, cx);
                }
            }
            PickerKind::KoboOutpaintAspect => {
                self.kobo_outpaint_set_aspect_label(chosen.as_ref(), cx);
            }
            PickerKind::KoboCropAspect => {
                self.kobo_crop_set_aspect_label(chosen.as_ref(), cx);
            }
            PickerKind::KoboCropApply => {
                let follow = match chosen.as_ref() {
                    s if s.contains("Cutout") => Some("cutout"),
                    s if s.contains("Edit") => Some("edit"),
                    s if s.contains("Upscale") => Some("upscale"),
                    s if s.contains("Copy") => Some("copy"),
                    _ => None,
                };
                self.kobo_commit_crop(follow, window, cx);
            }
            PickerKind::KoboGalleryScope => {
                let s = chosen.as_ref();
                let next_scope = if s.starts_with("Trash") {
                    DeckScope::Trash
                } else if s.starts_with("Favorites") {
                    DeckScope::Starred
                } else if s.starts_with("All") {
                    DeckScope::All
                } else {
                    DeckScope::Session
                };
                self.deck.scope = next_scope;
                self.deck.confirm_empty_trash = false;
                self.deck.confirm_delete_trash_path = None;
                self.deck.selects_dirty = true;
                self.refresh_deck_items();
                self.hydrate_visible_deck_items(cx);
            }
            PickerKind::EditGalleryRef
            | PickerKind::PoseGalleryRef
            | PickerKind::VisionGalleryRef => {
                let raw = chosen.as_ref().trim_start_matches("✓ ").trim();
                let fname = raw.rsplit(" · ").next().unwrap_or(raw).trim();
                let picked_path = self
                    .deck
                    .items
                    .iter()
                    .find(|it| !it.in_trash && it.filename == fname && it.path.is_file())
                    .map(|it| it.path.clone())
                    .or_else(|| {
                        find_session_image_by_hint(raw, &self.prompt.session_images)
                            .map(|d| PathBuf::from(&d.path))
                            .filter(|p| p.is_file())
                    });
                if let Some(p) = picked_path {
                    match kind {
                        PickerKind::EditGalleryRef => {
                            if self.all_staged_edit_images().len() < 4 {
                                self.add_edit_source_image(p, window, cx);
                            }
                        }
                        PickerKind::PoseGalleryRef => {
                            let mut combined = self.comfy.posing_source_images.clone();
                            if combined.len() < 4 && !combined.contains(&p) {
                                combined.push(p);
                                self.start_pose_images_from_paths(&combined, window, cx);
                            }
                        }
                        PickerKind::VisionGalleryRef => {
                            self.attach_vision_images(&[p], Some(window), cx);
                        }
                        _ => {}
                    }
                }
            }
        }

        if let Some(ret) = self.overlays.kbd_focus_return.take() {
            self.overlays.kbd_focus = Some(ret);
            self.kbd_focus_apply_gpui_focus(window, cx);
        } else if kind.is_modal_picker() || self.comfy.modal_open || self.overlays.font_modal_open {
            self.root_focus_handle.focus(window, cx);
        } else if self.layout.kobo_mode {
            self.kobo.focus_handle.focus(window, cx);
        } else {
            self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
        }
        cx.notify();
    }


    pub(crate) fn ensure_lexicon_loaded(&mut self) -> bool {
        if self.lexicon.store.is_none()
            && let Ok(store) = LexiconStore::open_readonly(&self.lexicon.db_path)
            && store.is_installed()
        {
            self.lexicon.store = Some(store);
            if let Ok(mut sc) = self.prompt.spell_checker.lock() {
                sc.set_lexicon_db_path(Some(self.lexicon.db_path.clone()));
            }
        }
        self.lexicon.store.is_some()
    }


    pub(crate) fn active_lexicon_word(&self) -> Option<String> {
        self.lexicon.scratch_word
            .clone()
            .or_else(|| self.lexicon.span.as_ref().map(|(_, _, w)| w.clone()))
    }


    pub(crate) fn lexicon_search_focused(&self, window: &Window, cx: &App) -> bool {
        self.lexicon.search_input.focus_handle(cx).is_focused(window)
    }


    /// Search-first focus discipline (L1): keeps keyboard focus right inside the Lexicon
    /// search box so typing always searches cleanly and zero unmodified letters leak or hijack keys.
    pub(crate) fn refocus_lexicon_popover(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.lexicon
            .search_input
            .update(cx, |inp, cx| inp.focus(window, cx));
    }


    pub(crate) fn open_lexicon_at_cursor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Close competing transient prompt popups so keys belong cleanly to Lexicon
        self.prompt.history_popup_open = false;
        self.prompt.predictive_popup_open = false;
        self.prompt.predictive_items.clear();
        self.prompt.slash_matches.clear();

        let (text, cursor) = {
            let ed = self.prompt.input.read(cx);
            let pos = if self.prompt.vim_enabled && self.prompt.vim.mode == VimMode::Normal {
                ed.selected_range().start
            } else {
                ed.cursor()
            };
            (ed.value().to_string(), pos)
        };
        let span = word_span_at_cursor(&text, cursor);
        let sentence = extract_sentence_at_cursor(&text, cursor);

        self.lexicon.span = span.clone();
        self.lexicon.replace_span = span.is_some();
        self.lexicon.scratch_word = None;
        self.lexicon.history.clear();
        self.lexicon.suggestions.clear();
        self.lexicon.sentence = sentence;
        self.lexicon.tab_full_def = false;
        self.lexicon.mode = LexiconMode::Synonyms;
        self.lexicon.web_mode = false;
        self.lexicon.web_nodes.clear();
        self.lexicon.web_constellation = WordWebConstellation::default();
        self.lexicon.web_hover_word = None;
        self.lexicon.syn_visible_limit = 16;
        self.lexicon.help_open = false;
        self.lexicon.spark_card = None;
        self.lexicon.spark_board.clear();
        self.lexicon.spark_pinned = [false; 4];
        self.lexicon.selects_dirty = true;
        self.lexicon.ai_picks.clear();
        self.lexicon.ai_note = None;
        self.lexicon.ai_busy = false;
        self.lexicon.selected_idx = 0;
        self.lexicon.scroll.scroll_to_item(0);
        self.lexicon.open = true;

        if let Some((_, _, ref w)) = span {
            let w_val = w.clone();
            self.lexicon.search_input.update(cx, |inp, cx| {
                inp.set_value(w_val, window, cx);
                inp.focus(window, cx);
            });
            self.refresh_lexicon_lookup(cx);
        } else {
            self.lexicon.search_input.update(cx, |inp, cx| {
                inp.set_value("", window, cx);
                inp.focus(window, cx);
            });
            self.refresh_lexicon_lookup(cx);
        }
        cx.notify();
    }


    pub(crate) fn lookup_lexicon_word_scratch(
        &mut self,
        word: String,
        push_history: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let trimmed = word.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        if push_history
            && let Some(prev) = self.active_lexicon_word()
            && !prev.eq_ignore_ascii_case(&trimmed)
        {
            self.lexicon.history.push(prev);
            if self.lexicon.history.len() > 32 {
                self.lexicon.history.remove(0);
            }
        }
        self.lexicon.scratch_word = Some(trimmed.clone());
        self.lexicon.ai_picks.clear();
        self.lexicon.ai_note = None;
        self.lexicon.suggestions.clear();
        self.lexicon.selected_idx = 0;
        self.lexicon.scroll.scroll_to_item(0);
        self.lexicon.search_input.update(cx, |inp, cx| {
            inp.set_value(trimmed, window, cx);
        });
        self.refresh_lexicon_lookup(cx);
        cx.notify();
    }


    pub(crate) fn accept_lexicon_suggestion(
        &mut self,
        idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(picked) = self.lexicon.suggestions.get(idx).cloned() else {
            return;
        };
        // Pick the corrected spelling and immediately load its full definition + synonyms
        self.lookup_lexicon_word_scratch(picked, true, window, cx);
    }


    pub(crate) fn lexicon_go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(prev) = self.lexicon.history.pop() else {
            return;
        };
        let matches_span = self
            .lexicon.span
            .as_ref()
            .is_some_and(|(_, _, w)| w.eq_ignore_ascii_case(&prev) && self.lexicon.history.is_empty());
        self.lexicon.scratch_word = if matches_span {
            None
        } else {
            Some(prev.clone())
        };
        self.lexicon.ai_picks.clear();
        self.lexicon.ai_note = None;
        self.lexicon.suggestions.clear();
        self.lexicon.selected_idx = 0;
        self.lexicon.scroll.scroll_to_item(0);
        self.lexicon.search_input.update(cx, |inp, cx| {
            inp.set_value(prev, window, cx);
        });
        self.refresh_lexicon_lookup(cx);
        cx.notify();
    }


    /// Live-debounced search while typing in the `Alt+L` Lexicon input so definitions,
    /// synonyms, and offline CPU Reverse Lookup meaning hits appear automatically without
    /// needing an extra Enter or mouse click.
    pub(crate) fn on_lexicon_search_input_changed(&mut self, cx: &mut Context<Self>) {
        if !self.lexicon.open {
            return;
        }
        let typed = self.lexicon.search_input.read(cx).value().trim().to_string();
        if typed.is_empty() {
            return;
        }
        let active = self.active_lexicon_word().unwrap_or_default();
        if typed.eq_ignore_ascii_case(&active)
            && (self.lexicon.entry.is_some() || self.lexicon.reverse_query.is_some())
        {
            return;
        }
        self.lexicon.live_search_seq = self.lexicon.live_search_seq.wrapping_add(1);
        let seq = self.lexicon.live_search_seq;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(180))
                .await;
            let _ = this.update(cx, |app, cx| {
                if !app.lexicon.open || app.lexicon.live_search_seq != seq {
                    return;
                }
                let live = app.lexicon.search_input.read(cx).value().trim().to_string();
                if live.is_empty() {
                    return;
                }
                let current = app.active_lexicon_word().unwrap_or_default();
                if live.eq_ignore_ascii_case(&current)
                    && (app.lexicon.entry.is_some() || app.lexicon.reverse_query.is_some())
                {
                    return;
                }
                app.lexicon.replace_span = false;
                app.lexicon.scratch_word = Some(live);
                app.lexicon.ai_picks.clear();
                app.lexicon.ai_note = None;
                app.lexicon.suggestions.clear();
                app.lexicon.selected_idx = 0;
                app.lexicon.scroll.scroll_to_item(0);
                app.refresh_lexicon_lookup(cx);
            });
        })
        .detach();
    }

    pub(crate) fn submit_lexicon_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.lexicon.live_search_seq = self.lexicon.live_search_seq.wrapping_add(1);
        let typed = self.lexicon.search_input.read(cx).value().trim().to_string();
        if typed.is_empty() {
            return;
        }
        let active = self.active_lexicon_word().unwrap_or_default();
        if !typed.eq_ignore_ascii_case(&active)
            || (self.lexicon.entry.is_none() && self.lexicon.reverse_query.is_none())
        {
            // Explicit fresh search: scratch mode (does not overwrite an unrelated cursor word)
            // and keep focus cleanly inside the Lexicon search box (L1: zero hidden focus jumps).
            self.lexicon.replace_span = false;
            self.lookup_lexicon_word_scratch(typed, true, window, cx);
            self.refocus_lexicon_popover(window, cx);
        } else if !self.lexicon.reverse_hits.is_empty() {
            self.accept_lexicon_reverse_hit(self.lexicon.selected_idx, window, cx);
        } else if !self.lexicon.suggestions.is_empty() {
            self.accept_lexicon_suggestion(self.lexicon.selected_idx, window, cx);
        } else if self.lexicon.web_mode && !self.lexicon.web_nodes.is_empty() {
            self.accept_lexicon_web_node(self.lexicon.selected_idx, window, cx);
        } else if self.lexicon.entry.as_ref().is_some_and(|e| !e.is_empty()) {
            self.accept_lexicon_entry_selection(self.lexicon.selected_idx, window, cx);
        }
    }

    /// Accepts index `0` (originating headword `entry.word`) or `1..=N` (synonym `candidates[idx - 1]`).
    pub(crate) fn accept_lexicon_entry_selection(
        &mut self,
        selected_idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if selected_idx == 0 {
            if let Some(word) = self
                .lexicon
                .entry
                .as_ref()
                .map(|e| e.word.clone())
                .filter(|w| !w.is_empty())
            {
                self.apply_lexicon_word(&word, window, cx);
            }
        } else {
            self.accept_lexicon_synonym(selected_idx - 1, window, cx);
        }
    }

    /// Maps a logical `selected_idx` (originating headword `0`, synonym `1..=N`, reverse-lookup
    /// row, or suggestion) to its exact direct-child index inside `jinrai-lexicon-list` so
    /// `ScrollHandle::scroll_to_item` always scrolls smoothly to the selected row.
    pub(crate) fn lexicon_scroll_child_index(&self, selected_idx: usize) -> usize {
        if self.lexicon.help_open
            || self.lexicon.store.is_none()
            || self.active_lexicon_word().is_none_or(|w| w.is_empty())
        {
            return 0;
        }
        if self.lexicon.reverse_query.is_some() || !self.lexicon.suggestions.is_empty() {
            let recorded = self.lexicon.list_row_offset.get();
            return recorded.max(1) + selected_idx;
        }
        // Normal word entry view: `selected_idx == 0` is Child 0 (`lexicon-hero-header`),
        // and `selected_idx >= 1` maps to `lexicon-syn-{selected_idx - 1}` at `list_row_offset + (selected_idx - 1)`.
        if selected_idx == 0 {
            return 0;
        }
        let syn_idx = selected_idx - 1;
        let recorded = self.lexicon.list_row_offset.get();
        if recorded > 0 {
            return recorded + syn_idx;
        }
        let Some(entry) = self.lexicon.entry.as_ref() else {
            return 0;
        };
        let mut prefix = 2usize; // hero + synonyms header
        if entry.glossary_note.is_some() {
            prefix += 1;
        }
        if self.lexicon.ai_note.is_some() {
            prefix += 1;
        }
        if !entry.senses.is_empty() {
            prefix += 1;
        }
        prefix + syn_idx
    }

    pub(crate) fn accept_lexicon_reverse_hit(
        &mut self,
        idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(hit) = self.lexicon.reverse_hits.get(idx).cloned() else {
            return;
        };
        self.apply_lexicon_word(&hit.word, window, cx);
    }

    pub(crate) fn inspect_lexicon_reverse_hit(
        &mut self,
        idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(hit) = self.lexicon.reverse_hits.get(idx).cloned() else {
            return;
        };
        self.lookup_lexicon_word_scratch(hit.word, true, window, cx);
        self.refocus_lexicon_popover(window, cx);
    }

    pub(crate) fn refresh_lexicon_lookup(&mut self, cx: &mut Context<Self>) {
        self.lexicon.candidates.clear();
        self.lexicon.suggestions.clear();
        self.lexicon.reverse_query = None;
        self.lexicon.reverse_hits.clear();
        self.lexicon.entry = None;
        if !self.ensure_lexicon_loaded() {
            cx.notify();
            return;
        }
        let Some(word) = self.active_lexicon_word() else {
            cx.notify();
            return;
        };
        let explicit_reverse = {
            let low = word.trim().to_ascii_lowercase();
            low.starts_with("?:") || low.starts_with("reverse:") || low.starts_with("rev:")
        };
        let ws = self.workspace.dir.clone();
        let entry = if explicit_reverse {
            None
        } else {
            self.lexicon
                .store
                .as_ref()
                .map(|st| st.lookup(&word, self.lexicon.register, ws.as_deref()))
        };

        // Tier 1 Reverse Dictionary: triggered automatically on multi-word descriptions that aren't
        // exact headword entries (e.g. "the sound a frog makes"), or via explicit `?:` / `reverse:`.
        let use_reverse = explicit_reverse
            || (is_reverse_lookup_query(&word)
                && entry.as_ref().is_none_or(|e| e.is_empty()));
        if use_reverse {
            let clean_desc = strip_reverse_query_prefix(&word).to_string();
            self.lexicon.reverse_query = Some(clean_desc.clone());
            if let Some(st) = self.lexicon.store.as_ref() {
                self.lexicon.reverse_hits = st.reverse_lookup(&word, self.lexicon.register, 16);
            }
            self.lexicon.selected_idx = 0;
            self.lexicon.scroll.scroll_to_item(0);
            self.status_text = SharedString::from(format!(
                "Reverse Lookup: {} offline match{} for “{clean_desc}”",
                self.lexicon.reverse_hits.len(),
                if self.lexicon.reverse_hits.len() == 1 { "" } else { "es" }
            ));
            let base_fts = self.lexicon.reverse_hits.clone();
            self.trigger_lexicon_semantic_reverse(clean_desc, base_fts, cx);
            cx.notify();
            return;
        }

        if let Some(entry) = entry {
            if entry.is_empty() {
                let mut spell_hints: Vec<String> = Vec::new();
                if let Ok(sc) = self.prompt.spell_checker.lock() {
                    spell_hints.extend(sc.suggest(&word, 16));
                    spell_hints.extend(sc.complete_prefix(&word, 8));
                }
                if let Some(st) = self.lexicon.store.as_ref() {
                    self.lexicon.suggestions = st.suggest_words(&word, &spell_hints, 10);
                }
                self.lexicon.entry = Some(entry);
                self.lexicon.selected_idx = 0;
                self.lexicon.scroll.scroll_to_item(0);
            } else {
                let mut candidates = Vec::new();
                let mut seen = std::collections::HashSet::new();
                for (ai_word, ai_note) in &self.lexicon.ai_picks {
                    if seen.insert(ai_word.to_lowercase()) {
                        candidates.push(LexiconSynonym {
                            word: ai_word.clone(),
                            source: "ai".to_string(),
                            register_tags: Vec::new(),
                            gloss_hint: None,
                            ai_note: Some(ai_note.clone()),
                        });
                    }
                }
                for syn in entry.selectable_synonyms(160) {
                    if seen.insert(syn.word.to_lowercase()) {
                        candidates.push(syn);
                    }
                }
                self.lexicon.candidates = candidates;
                self.lexicon.syn_visible_limit = 16.min(self.lexicon.candidates.len()).max(16);
                self.lexicon.entry = Some(entry);
                self.lexicon.selected_idx = 0;
                self.lexicon.scroll.scroll_to_item(0);
                self.hydrate_visible_lexicon_synonyms();
            }
        }
        if self.lexicon.web_mode {
            self.refresh_lexicon_word_web();
        }
        cx.notify();
    }

    pub(crate) fn lookup_lexicon_gloss_cached(&mut self, word: &str) -> Option<String> {
        let key = word.trim().to_ascii_lowercase();
        if key.is_empty() {
            return None;
        }
        if let Some(cached) = self.lexicon.gloss_cache.get(&key) {
            return cached.clone();
        }
        let found = self
            .lexicon
            .store
            .as_ref()
            .and_then(|st| st.lookup_primary_gloss(&key));
        self.lexicon.gloss_cache.insert(key, found.clone());
        found
    }

    /// Hydrates primary definition glosses for every currently visible synonym row (lazy batch).
    pub(crate) fn hydrate_visible_lexicon_synonyms(&mut self) {
        if self.lexicon.store.is_none() || self.lexicon.candidates.is_empty() {
            return;
        }
        let end = self.lexicon.syn_visible_limit.min(self.lexicon.candidates.len());
        let missing: Vec<(usize, String)> = self.lexicon.candidates[..end]
            .iter()
            .enumerate()
            .filter(|(_, c)| c.ai_note.is_none() && c.gloss_hint.is_none())
            .map(|(i, c)| (i, c.word.clone()))
            .collect();
        for (i, w) in missing {
            if let Some(g) = self.lookup_lexicon_gloss_cached(&w)
                && let Some(cand) = self.lexicon.candidates.get_mut(i)
            {
                cand.gloss_hint = Some(g);
            }
        }
    }

    /// Infinite-scroll trigger for Synonyms (matches Deck Gallery's lazy scroll hydration):
    /// as the user approaches the bottom of loaded synonyms, loads the next 16 and hydrates glosses.
    pub(crate) fn sync_lexicon_scroll_state(&mut self) {
        if !self.lexicon.open
            || self.lexicon.help_open
            || self.lexicon.mode != LexiconMode::Synonyms
        {
            return;
        }
        let total = self.lexicon.candidates.len();
        if self.lexicon.syn_visible_limit >= total {
            return;
        }
        let viewport_h = self.lexicon.list_viewport_h.get();
        if viewport_h <= 10.0 {
            return;
        }
        let max_y: f32 = self.lexicon.scroll.max_offset().y.into();
        let off_y: f32 = self.lexicon.scroll.offset().y.into();
        let scrolled_down = (-off_y).max(0.0);
        let dist_from_bottom = (max_y - scrolled_down).max(0.0);
        if max_y <= 1.0 || dist_from_bottom <= 180.0 {
            self.lexicon.syn_visible_limit = self
                .lexicon
                .syn_visible_limit
                .saturating_add(16)
                .min(total);
            self.hydrate_visible_lexicon_synonyms();
        }
    }

    pub(crate) fn refresh_lexicon_word_web(&mut self) {
        self.lexicon.web_nodes.clear();
        self.lexicon.web_constellation = WordWebConstellation::default();
        self.lexicon.web_hover_word = None;
        let Some(word) = self.active_lexicon_word() else {
            return;
        };
        if let Some(st) = self.lexicon.store.as_ref() {
            let constellation = st.word_web_constellation(
                &word,
                self.lexicon.web_texture,
                self.lexicon.web_shuffle_seed,
            );
            // Flatten constellation spokes + leaves into web_nodes for keyboard ↑/↓/Enter/→ parity
            let mut flat = Vec::new();
            for spoke in &constellation.spokes {
                flat.push(WordWebNode {
                    word: spoke.word.clone(),
                    hop: 1,
                    via: None,
                    gloss_hint: spoke.gloss_hint.clone(),
                    texture_match: spoke.texture_match,
                });
                for leaf in &spoke.leaves {
                    flat.push(WordWebNode {
                        word: leaf.word.clone(),
                        hop: 2,
                        via: Some(spoke.word.clone()),
                        gloss_hint: leaf.gloss_hint.clone(),
                        texture_match: leaf.texture_match,
                    });
                }
            }
            self.lexicon.web_nodes = flat;
            self.lexicon.web_constellation = constellation;
        }
        self.lexicon.selected_idx = 0;
        self.lexicon.scroll.scroll_to_item(0);
    }

    pub(crate) fn reshuffle_lexicon_word_web(&mut self, cx: &mut Context<Self>) {
        self.lexicon.web_shuffle_seed = self.lexicon.web_shuffle_seed.wrapping_add(1);
        self.refresh_lexicon_word_web();
        self.status_text = SharedString::from("Word-Web: rolled fresh associative leaps");
        cx.notify();
    }

    pub(crate) fn jump_lexicon_history(
        &mut self,
        hist_idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if hist_idx >= self.lexicon.history.len() {
            return;
        }
        let target = self.lexicon.history[hist_idx].clone();
        self.lexicon.history.truncate(hist_idx);
        let matches_span = self.lexicon.span.as_ref().is_some_and(|(_, _, w)| {
            w.eq_ignore_ascii_case(&target) && self.lexicon.history.is_empty()
        });
        self.lexicon.scratch_word = if matches_span {
            None
        } else {
            Some(target.clone())
        };
        self.lexicon.ai_picks.clear();
        self.lexicon.ai_note = None;
        self.lexicon.suggestions.clear();
        self.lexicon.selected_idx = 0;
        self.lexicon.scroll.scroll_to_item(0);
        self.lexicon.search_input.update(cx, |inp, cx| {
            inp.set_value(target, window, cx);
        });
        self.refresh_lexicon_lookup(cx);
        cx.notify();
    }

    /// Fallback keyboard guard if Prompt ever receives a keydown while Lexicon is open (L1):
    /// no bare single-letter hotkeys — only `Esc`, `F1`, and non-conflicting `Ctrl+1/2/3` / `Ctrl+Tab`.
    pub(crate) fn handle_lexicon_prompt_keydown(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.lexicon.open {
            return false;
        }
        let ks = &ev.keystroke;
        if ks.key == "escape" {
            self.close_overlays(window, cx);
            cx.stop_propagation();
            return true;
        }
        if ks.key == "f1" && !ks.modifiers.control && !ks.modifiers.alt && !ks.modifiers.platform {
            self.cycle_help_modal(window, cx);
            cx.stop_propagation();
            return true;
        }
        let tab_mod = (ks.modifiers.control && !ks.modifiers.platform)
            || (cfg!(target_os = "macos") && ks.modifiers.platform && !ks.modifiers.control);
        if tab_mod && !ks.modifiers.alt && !ks.modifiers.shift {
            match ks.key.as_str() {
                "1" => {
                    self.lexicon.help_open = false;
                    self.set_lexicon_mode(LexiconMode::Synonyms, cx);
                    self.refocus_lexicon_popover(window, cx);
                    cx.stop_propagation();
                    return true;
                }
                "2" => {
                    self.lexicon.help_open = false;
                    self.set_lexicon_mode(LexiconMode::WordWeb, cx);
                    self.refocus_lexicon_popover(window, cx);
                    cx.stop_propagation();
                    return true;
                }
                "3" => {
                    self.lexicon.help_open = false;
                    self.set_lexicon_mode(LexiconMode::Spark, cx);
                    self.refocus_lexicon_popover(window, cx);
                    cx.stop_propagation();
                    return true;
                }
                "tab" => {
                    self.cycle_lexicon_active_lens(cx);
                    self.refocus_lexicon_popover(window, cx);
                    cx.stop_propagation();
                    return true;
                }
                _ => {}
            }
        }
        false
    }

    pub(crate) fn cycle_lexicon_active_lens(&mut self, cx: &mut Context<Self>) {
        match self.lexicon.mode {
            LexiconMode::Synonyms => self.cycle_lexicon_register(cx),
            LexiconMode::WordWeb => self.cycle_lexicon_web_texture(cx),
            LexiconMode::Spark => {
                self.roll_lexicon_spark_board(self.lexicon.spark_category, true, cx);
            }
        }
    }

    pub(crate) fn sync_lexicon_selects(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.lexicon.selects_dirty {
            return;
        }
        self.lexicon.selects_dirty = false;

        let mode_idx = match self.lexicon.mode {
            LexiconMode::Synonyms => 0,
            LexiconMode::WordWeb => 1,
            LexiconMode::Spark => 2,
        };
        self.lexicon.mode_select.update(cx, |st, cx| {
            st.set_selected_index(Some(IndexPath::new(mode_idx)), window, cx);
        });

        let reg_idx = match self.lexicon.register {
            LexiconRegister::Prose => 0,
            LexiconRegister::Ideation => 1,
            LexiconRegister::Literary => 2,
            LexiconRegister::Technical => 3,
        };
        self.lexicon.register_select.update(cx, |st, cx| {
            st.set_selected_index(Some(IndexPath::new(reg_idx)), window, cx);
        });

        let tex_idx = match self.lexicon.web_texture {
            SensoryTexture::All => 0,
            SensoryTexture::Visual => 1,
            SensoryTexture::Tactile => 2,
            SensoryTexture::Atmospheric => 3,
            SensoryTexture::Archaic => 4,
        };
        self.lexicon.texture_select.update(cx, |st, cx| {
            st.set_selected_index(Some(IndexPath::new(tex_idx)), window, cx);
        });

        let cat_idx = match self.lexicon.spark_category {
            SparkCategory::All => 0,
            SparkCategory::Constraint => 1,
            SparkCategory::Visual => 2,
            SparkCategory::Story => 3,
            SparkCategory::Palette => 4,
        };
        self.lexicon.spark_cat_select.update(cx, |st, cx| {
            st.set_selected_index(Some(IndexPath::new(cat_idx)), window, cx);
        });
    }

    pub(crate) fn set_lexicon_mode(&mut self, mode: LexiconMode, cx: &mut Context<Self>) {
        self.lexicon.mode = mode;
        self.lexicon.web_mode = mode == LexiconMode::WordWeb;
        self.lexicon.selects_dirty = true;
        match mode {
            LexiconMode::Synonyms => {
                self.lexicon.selected_idx = 0;
                self.status_text = SharedString::from("Lexicon: Synonyms");
            }
            LexiconMode::WordWeb => {
                self.lexicon.tab_full_def = false;
                self.refresh_lexicon_word_web();
                self.status_text = SharedString::from(format!(
                    "Lexicon: Word-Web ({} texture • Alt+←/→ history/step)",
                    self.lexicon.web_texture.label()
                ));
            }
            LexiconMode::Spark => {
                if self.lexicon.spark_board.len() < 4 {
                    self.roll_lexicon_spark_board(self.lexicon.spark_category, false, cx);
                    return;
                }
                self.status_text = SharedString::from(
                    "Lexicon: Spark Board (Ctrl+Tab rolls unpinned cards)",
                );
            }
        }
        cx.notify();
    }

    pub(crate) fn set_lexicon_register(&mut self, register: LexiconRegister, cx: &mut Context<Self>) {
        self.lexicon.register = register;
        self.lexicon.selects_dirty = true;
        self.lexicon.ai_picks.clear();
        self.lexicon.ai_note = None;
        self.refresh_lexicon_lookup(cx);
        self.status_text = SharedString::from(format!(
            "Word register: {} — {}",
            self.lexicon.register.label(),
            self.lexicon.register.description()
        ));
        cx.notify();
    }

    pub(crate) fn set_lexicon_web_texture(
        &mut self,
        texture: SensoryTexture,
        cx: &mut Context<Self>,
    ) {
        self.lexicon.web_texture = texture;
        self.lexicon.selects_dirty = true;
        if self.lexicon.web_mode || self.deck.view == DeckViewMode::WordWeb {
            self.refresh_lexicon_word_web();
        }
        self.status_text = SharedString::from(format!(
            "Word-Web texture: {}",
            self.lexicon.web_texture.label()
        ));
        cx.notify();
    }

    pub(crate) fn set_lexicon_spark_category(
        &mut self,
        cat: SparkCategory,
        cx: &mut Context<Self>,
    ) {
        self.lexicon.spark_category = cat;
        self.lexicon.spark_pinned = [false; 4];
        self.lexicon.selects_dirty = true;
        self.roll_lexicon_spark_board(cat, false, cx);
    }

    pub(crate) fn cycle_lexicon_web_texture(&mut self, cx: &mut Context<Self>) {
        let next = self.lexicon.web_texture.next();
        self.set_lexicon_web_texture(next, cx);
    }

    pub(crate) fn next_spark_seed(&mut self) -> u64 {
        self.lexicon.spark_counter = self.lexicon.spark_counter.wrapping_add(1);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        nanos ^ self.lexicon.spark_counter.wrapping_mul(0x9E37_79B9_7F4A_7C15)
    }

    fn spark_board_slot_categories(cat: SparkCategory) -> [SparkCategory; 4] {
        match cat {
            SparkCategory::All => [
                SparkCategory::Constraint,
                SparkCategory::Visual,
                SparkCategory::Story,
                SparkCategory::Palette,
            ],
            other => [other, other, other, other],
        }
    }

    fn roll_distinct_spark(&mut self, cat: SparkCategory, avoid: &HashSet<String>) -> CreativeSpark {
        for _ in 0..16 {
            let seed = self.next_spark_seed();
            let cand = roll_spark(cat, seed);
            if !avoid.contains(&cand.title) {
                return cand;
            }
        }
        let seed = self.next_spark_seed();
        roll_spark(cat, seed)
    }

    /// Rolls the 2×2 multi-category Spark board (SP1), preserving pinned slots when `respect_pins` is true.
    pub(crate) fn roll_lexicon_spark_board(
        &mut self,
        cat: SparkCategory,
        respect_pins: bool,
        cx: &mut Context<Self>,
    ) {
        let slot_cats = Self::spark_board_slot_categories(cat);
        let mut used_titles: HashSet<String> = HashSet::new();
        let mut next_board: Vec<Option<CreativeSpark>> = vec![None; 4];

        if respect_pins {
            for i in 0..4 {
                if self.lexicon.spark_pinned[i]
                    && let Some(existing) = self.lexicon.spark_board.get(i).cloned()
                    && existing.category == slot_cats[i]
                {
                    used_titles.insert(existing.title.clone());
                    next_board[i] = Some(existing);
                }
            }
        }

        let mut final_board = Vec::with_capacity(4);
        for (i, slot_cat) in slot_cats.into_iter().enumerate() {
            if let Some(kept) = next_board[i].take() {
                final_board.push(kept);
            } else {
                let rolled = self.roll_distinct_spark(slot_cat, &used_titles);
                used_titles.insert(rolled.title.clone());
                final_board.push(rolled);
            }
        }

        self.lexicon.spark_category = cat;
        self.lexicon.mode = LexiconMode::Spark;
        self.lexicon.web_mode = false;
        self.lexicon.selects_dirty = true;
        self.lexicon.spark_card = final_board.first().cloned();
        self.lexicon.spark_board = final_board;
        let pinned_n = self.lexicon.spark_pinned.iter().filter(|&&p| p).count();
        self.status_text = SharedString::from(if pinned_n > 0 {
            format!("✦ Rolled Spark board ({pinned_n} pinned kept)")
        } else if cat == SparkCategory::All {
            "✦ Rolled 4-category Spark board".to_string()
        } else {
            format!("✦ Rolled 4 {} cards", cat.label())
        });
        cx.notify();
    }

    pub(crate) fn reroll_lexicon_spark_slot(&mut self, slot: usize, cx: &mut Context<Self>) {
        if slot >= 4 || self.lexicon.spark_board.len() < 4 {
            self.roll_lexicon_spark_board(self.lexicon.spark_category, true, cx);
            return;
        }
        let slot_cat = Self::spark_board_slot_categories(self.lexicon.spark_category)[slot];
        let avoid: HashSet<String> = self
            .lexicon
            .spark_board
            .iter()
            .map(|c| c.title.clone())
            .collect();
        let rolled = self.roll_distinct_spark(slot_cat, &avoid);
        let msg = format!("✦ {}: {}", rolled.category.label(), rolled.title);
        self.lexicon.spark_board[slot] = rolled;
        if slot == 0 {
            self.lexicon.spark_card = self.lexicon.spark_board.first().cloned();
        }
        self.status_text = SharedString::from(msg);
        cx.notify();
    }

    pub(crate) fn toggle_lexicon_spark_pin(&mut self, slot: usize, cx: &mut Context<Self>) {
        if slot < 4 {
            self.lexicon.spark_pinned[slot] = !self.lexicon.spark_pinned[slot];
            cx.notify();
        }
    }

    pub(crate) fn pull_lexicon_spark_selection(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.lexicon.spark_board.is_empty() {
            return;
        }
        let any_pinned = self.lexicon.spark_pinned.iter().any(|&p| p);
        let chosen: Vec<&CreativeSpark> = self
            .lexicon
            .spark_board
            .iter()
            .enumerate()
            .filter(|(i, _)| !any_pinned || *self.lexicon.spark_pinned.get(*i).unwrap_or(&false))
            .map(|(_, c)| c)
            .collect();
        if chosen.is_empty() {
            return;
        }
        let combined = chosen
            .iter()
            .map(|c| c.prompt_text())
            .collect::<Vec<_>>()
            .join("\n\n");
        let label = if any_pinned {
            format!("Inserted {} pinned Spark(s) into Prompt", chosen.len())
        } else {
            format!("Inserted {} Spark cards into Prompt", chosen.len())
        };
        self.lexicon.open = false;
        self.pull_text_into_prompt(combined, &label, window, cx);
    }

    pub(crate) fn open_word_in_deck_web(
        &mut self,
        word: String,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let clean = word.trim().to_string();
        self.lexicon.open = false;
        self.lexicon.help_open = false;
        if !self.layout.collage_mode {
            self.set_collage_mode(true, cx);
        }
        self.set_deck_view(DeckViewMode::WordWeb, cx);
        if !clean.is_empty() {
            if let Some(prev) = self.active_lexicon_word()
                && !prev.eq_ignore_ascii_case(&clean)
            {
                self.lexicon.history.push(prev);
                if self.lexicon.history.len() > 32 {
                    self.lexicon.history.remove(0);
                }
            }
            self.lexicon.scratch_word = Some(clean.clone());
            if let Some(win) = window {
                self.deck.web_search_input.update(cx, |inp, cx| {
                    inp.set_value(clean.clone(), win, cx);
                });
            }
            self.ensure_lexicon_loaded();
            self.refresh_lexicon_word_web();
            self.status_text = SharedString::from(format!("Deck Word-Web: '{clean}'"));
        } else {
            self.ensure_lexicon_loaded();
            if self.lexicon.web_constellation.spokes.is_empty()
                && self.active_lexicon_word().is_some()
            {
                self.refresh_lexicon_word_web();
            }
        }
        cx.notify();
    }

    pub(crate) fn submit_deck_web_search(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let typed = self.deck.web_search_input.read(cx).value().trim().to_string();
        if typed.is_empty() {
            return;
        }
        self.open_word_in_deck_web(typed, Some(window), cx);
    }

    pub(crate) fn accept_lexicon_web_node(
        &mut self,
        idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(node) = self.lexicon.web_nodes.get(idx).cloned() else {
            return;
        };
        self.apply_lexicon_word(&node.word, window, cx);
    }

    pub(crate) fn step_into_lexicon_web_node(
        &mut self,
        idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(node) = self.lexicon.web_nodes.get(idx).cloned() else {
            return;
        };
        self.lookup_lexicon_word_scratch(node.word, true, window, cx);
    }


    pub(crate) fn cycle_lexicon_register(&mut self, cx: &mut Context<Self>) {
        let next = self.lexicon.register.next();
        self.set_lexicon_register(next, cx);
    }


    pub(crate) fn accept_lexicon_synonym(&mut self, idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(syn) = self.lexicon.candidates.get(idx).cloned() else {
            return;
        };
        self.apply_lexicon_word(&syn.word, window, cx);
    }


    pub(crate) fn apply_lexicon_word(&mut self, chosen: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (text, cur) = {
            let ed = self.prompt.input.read(cx);
            (ed.value().to_string(), ed.cursor())
        };
        if self.lexicon.replace_span
            && let Some((start, end, orig_word)) = self.lexicon.span.clone()
            && start <= end
            && end <= text.len()
            && text.is_char_boundary(start)
            && text.is_char_boundary(end)
        {
            let replacement = match_word_case(&orig_word, chosen);
            if self.prompt.vim_enabled {
                self.prompt.vim_undo_stack.push((text.clone(), cur));
                if self.prompt.vim_undo_stack.len() > 100 {
                    self.prompt.vim_undo_stack.remove(0);
                }
                self.prompt.vim_redo_stack.clear();
            }
            let mut next = String::with_capacity(text.len() + replacement.len());
            next.push_str(&text[..start]);
            next.push_str(&replacement);
            let new_cur = if self.prompt.vim_enabled && self.prompt.vim.mode == VimMode::Normal {
                start
            } else {
                start + replacement.len()
            };
            next.push_str(&text[end..]);
            self.lexicon.open = false;
            self.set_prompt_text_at(next, new_cur, true, window, cx);
            self.status_text =
                SharedString::from(format!("Replaced '{orig_word}' → '{replacement}'"));
            cx.notify();
            return;
        }

        // Scratch / blank-space mode: insert chosen word at the prompt cursor
        let ins_pos = cur.min(text.len());
        if text.is_char_boundary(ins_pos) {
            if self.prompt.vim_enabled {
                self.prompt.vim_undo_stack.push((text.clone(), cur));
                if self.prompt.vim_undo_stack.len() > 100 {
                    self.prompt.vim_undo_stack.remove(0);
                }
                self.prompt.vim_redo_stack.clear();
            }
            let mut next = String::with_capacity(text.len() + chosen.len());
            next.push_str(&text[..ins_pos]);
            next.push_str(chosen);
            let new_cur = ins_pos + chosen.len();
            next.push_str(&text[ins_pos..]);
            self.lexicon.open = false;
            self.set_prompt_text_at(next, new_cur, true, window, cx);
            self.status_text = SharedString::from(format!("Inserted '{chosen}'"));
            cx.notify();
        } else {
            self.lexicon.open = false;
            cx.notify();
        }
    }


    /// Tier 2 Hybrid AI Reverse Lookup: asks the active LLM for 6-8 exact words matching a
    /// Keyboard shortcut (`Alt+Enter` / macOS `⌥Enter`) inside `Alt+L` Lexicon: commits any
    /// freshly typed description into Reverse Lookup view if needed and immediately invokes
    /// **AI Reverse** without requiring a mouse click or leaking `SendDirectComfy`.
    pub(crate) fn trigger_lexicon_ai_reverse_shortcut(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.lexicon.live_search_seq = self.lexicon.live_search_seq.wrapping_add(1);
        if !self.ensure_lexicon_loaded() {
            cx.notify();
            return;
        }
        let raw = {
            let typed = self.lexicon.search_input.read(cx).value().trim().to_string();
            if !typed.is_empty() {
                typed
            } else if let Some(rq) = self.lexicon.reverse_query.clone() {
                rq
            } else {
                self.active_lexicon_word().unwrap_or_default()
            }
        };
        let clean_desc = strip_reverse_query_prefix(&raw).trim().to_string();
        if clean_desc.is_empty() {
            self.status_text = SharedString::from("Type a description first for Smart Lookup (Alt+Enter)");
            cx.notify();
            return;
        }
        if self.lexicon.reverse_query.as_deref() != Some(clean_desc.as_str()) {
            self.lexicon.replace_span = false;
            self.lexicon.scratch_word = Some(raw.clone());
            self.lexicon.entry = None;
            self.lexicon.candidates.clear();
            self.lexicon.suggestions.clear();
            self.lexicon.reverse_query = Some(clean_desc.clone());
            if let Some(st) = self.lexicon.store.as_ref() {
                self.lexicon.reverse_hits = st.reverse_lookup(&raw, self.lexicon.register, 16);
            }
            self.lexicon.selected_idx = 0;
            self.lexicon.scroll.scroll_to_item(0);
            let base_fts = self.lexicon.reverse_hits.clone();
            self.trigger_lexicon_semantic_reverse(clean_desc, base_fts, cx);
        }
        self.run_lexicon_ai_reverse(cx);
        self.refocus_lexicon_popover(window, cx);
    }

    /// tip-of-the-tongue description, cross-verifies every candidate against `lexicon.db`, and
    /// merges them cleanly atop offline FTS5 results.
    pub(crate) fn run_lexicon_ai_reverse(&mut self, cx: &mut Context<Self>) {
        if self.lexicon.ai_busy {
            return;
        }
        let Some(desc) = self.lexicon.reverse_query.clone() else {
            return;
        };
        if desc.trim().is_empty() {
            return;
        }
        let model = self.llm.selected_model.trim().to_string();
        if model.is_empty() {
            self.status_text = SharedString::from("Select a model first for Smart Lookup");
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
        let existing_words: Vec<String> = self
            .lexicon
            .reverse_hits
            .iter()
            .filter(|h| h.source == "local")
            .map(|h| h.word.clone())
            .collect();
        let msgs = build_ai_reverse_prompt(&desc, self.lexicon.register, &existing_words);
        let ctx_override = self.llm.ctx_override;
        let rt = self.rt.clone();
        let caps = self.active_provider_capabilities();
        let think_opt = if caps.supports_thinking {
            Some(false)
        } else {
            None
        };
        self.lexicon.ai_busy = true;
        self.status_text = SharedString::from(format!("Smart Lookup ({model}): finding words for “{desc}”…"));
        cx.notify();

        let (tx, mut rx) = mpsc::unbounded_channel::<StreamDelta>();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_bg = cancel.clone();
        let fam_rep = model_family_hint(&model)
            .map(|h| h.recommended_rep)
            .unwrap_or(1.05);
        rt.spawn(async move {
            let opts = ChatOptions {
                num_ctx: ctx_override,
                temperature: Some(0.3),
                repeat_penalty: Some(fam_rep),
                ..Default::default()
            };
            stream_provider_chat(
                &prov,
                api_key.as_deref(),
                global_online,
                model,
                msgs,
                think_opt,
                opts,
                cancel_bg,
                tx,
            )
            .await;
        });

        cx.spawn(async move |this, cx| {
            let mut acc = String::new();
            let mut err_msg: Option<String> = None;
            while let Some(delta) = rx.recv().await {
                match delta {
                    StreamDelta::Content(s) => acc.push_str(&s),
                    StreamDelta::Error(e) => {
                        err_msg = Some(e);
                        break;
                    }
                    StreamDelta::Done { .. } | StreamDelta::Cancelled => break,
                    StreamDelta::Thinking(_) => {}
                }
            }
            let _ = this.update(cx, |app, cx| {
                app.lexicon.ai_busy = false;
                if let Some(err) = err_msg {
                    app.status_text = SharedString::from(format!("Smart Lookup error: {err}"));
                } else {
                    let pairs = parse_ai_reverse_response(&acc);
                    if pairs.is_empty() {
                        app.status_text =
                            SharedString::from("Smart Lookup returned no word candidates");
                    } else {
                        let verified = if let Some(st) = app.lexicon.store.as_ref() {
                            st.verify_ai_reverse_candidates(&pairs, app.lexicon.register)
                        } else {
                            pairs
                                .into_iter()
                                .map(|(w, note)| ReverseLookupHit {
                                    word: w,
                                    pos: String::new(),
                                    gloss: note,
                                    ipa: None,
                                    source: "ai".to_string(),
                                    ai_note: None,
                                })
                                .collect()
                        };
                        let ai_count = verified.len();
                        let mut merged = verified;
                        let mut seen: std::collections::HashSet<String> = merged
                            .iter()
                            .map(|h| h.word.to_ascii_lowercase())
                            .collect();
                        for local in app.lexicon.reverse_hits.iter().filter(|h| h.source == "local") {
                            if seen.insert(local.word.to_ascii_lowercase()) {
                                merged.push(local.clone());
                            }
                        }
                        app.lexicon.reverse_hits = merged;
                        app.lexicon.selected_idx = 0;
                        app.lexicon.scroll.scroll_to_item(0);
                        app.status_text = SharedString::from(format!(
                            "Smart Lookup found {ai_count} candidate{} for “{desc}”",
                            if ai_count == 1 { "" } else { "s" }
                        ));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn run_lexicon_ai_fit(&mut self, cx: &mut Context<Self>) {
        if self.lexicon.ai_busy {
            return;
        }
        let Some(word) = self.active_lexicon_word() else {
            return;
        };
        let Some(entry) = self.lexicon.entry.as_ref() else {
            return;
        };
        let allowed: Vec<String> = entry
            .selectable_synonyms(35)
            .into_iter()
            .map(|s| s.word)
            .collect();
        if allowed.is_empty() {
            self.status_text = SharedString::from("No synonyms available for Smart Rank");
            cx.notify();
            return;
        }
        let model = self.llm.selected_model.trim().to_string();
        if model.is_empty() {
            self.status_text = SharedString::from("Select a model first for Smart Rank");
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
        let msgs = build_ai_fit_prompt(&word, &self.lexicon.sentence, &allowed, self.lexicon.register);
        let ctx_override = self.llm.ctx_override;
        let rt = self.rt.clone();
        self.lexicon.ai_busy = true;
        self.status_text = SharedString::from(format!("Smart Rank ({model}): ranking synonyms for '{word}'…"));
        cx.notify();

        let (tx, mut rx) = mpsc::unbounded_channel::<StreamDelta>();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_bg = cancel.clone();
        let fam_rep = model_family_hint(&model)
            .map(|h| h.recommended_rep)
            .unwrap_or(1.05);
        rt.spawn(async move {
            let opts = ChatOptions {
                num_ctx: ctx_override,
                temperature: Some(0.25),
                repeat_penalty: Some(fam_rep),
                ..Default::default()
            };
            stream_provider_chat(
                &prov,
                api_key.as_deref(),
                global_online,
                model,
                msgs,
                Some(false),
                opts,
                cancel_bg,
                tx,
            )
            .await;
        });

        cx.spawn(async move |this, cx| {
            let mut acc = String::new();
            let mut err_msg: Option<String> = None;
            while let Some(delta) = rx.recv().await {
                match delta {
                    StreamDelta::Content(s) => acc.push_str(&s),
                    StreamDelta::Error(e) => {
                        err_msg = Some(e);
                        break;
                    }
                    StreamDelta::Done { .. } | StreamDelta::Cancelled => break,
                    StreamDelta::Thinking(_) => {}
                }
            }
            let _ = this.update(cx, |app, cx| {
                app.lexicon.ai_busy = false;
                if let Some(err) = err_msg {
                    app.status_text = SharedString::from(format!("Smart Rank error: {err}"));
                } else {
                    let cleaned = normalize_assistant_output(&acc, "").content;
                    let picks = parse_ai_fit_response(&cleaned, &allowed);
                    if picks.is_empty() {
                        app.status_text =
                            SharedString::from("Smart Rank returned no matching candidates");
                    } else {
                        let count = picks.len();
                        app.lexicon.ai_picks = picks;
                        app.lexicon.tab_full_def = false;
                        app.refresh_lexicon_lookup(cx);
                        app.status_text = SharedString::from(format!(
                            "Smart Rank ordered top {count} synonyms for '{word}'"
                        ));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }


    pub(crate) fn set_lexicon_ai_note(&mut self, note: Option<String>, cx: &mut Context<Self>) {
        let md_text = note.clone().unwrap_or_default();
        self.lexicon.ai_note = note;
        self.lexicon.ai_note_md.update(cx, |st, cx| {
            st.set_text(&md_text, cx);
        });
    }

    pub(crate) fn run_lexicon_ask_ai(&mut self, cx: &mut Context<Self>) {
        if self.lexicon.ai_busy {
            return;
        }
        let Some(entry) = self.lexicon.entry.as_ref().cloned() else {
            self.status_text = SharedString::from("Look up a word first for Smart Nuance");
            cx.notify();
            return;
        };
        let model = self.llm.selected_model.trim().to_string();
        if model.is_empty() {
            self.status_text = SharedString::from("Select a model first for Smart Nuance");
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
        let word = entry.word.clone();
        let msgs = build_lexicon_nuance_prompt(&entry, self.lexicon.register);
        let ctx_override = self.llm.ctx_override;
        let fam_rep = model_family_hint(&model)
            .map(|h| h.recommended_rep)
            .unwrap_or(1.05);
        let fam_temp = model_family_hint(&model)
            .map(|h| h.recommended_temp.min(0.6))
            .unwrap_or(0.35);
        let rt = self.rt.clone();
        self.lexicon.ai_busy = true;
        self.set_lexicon_ai_note(Some(format!("*Asking {model} about '{word}'…*")), cx);
        self.status_text = SharedString::from(format!("Smart Nuance ({model}): '{word}'…"));
        cx.notify();

        let (tx, mut rx) = mpsc::unbounded_channel::<StreamDelta>();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_bg = cancel.clone();
        rt.spawn(async move {
            let opts = ChatOptions {
                num_ctx: ctx_override,
                temperature: Some(fam_temp),
                repeat_penalty: Some(fam_rep),
                ..Default::default()
            };
            stream_provider_chat(
                &prov,
                api_key.as_deref(),
                global_online,
                model,
                msgs,
                Some(false),
                opts,
                cancel_bg,
                tx,
            )
            .await;
        });

        cx.spawn(async move |this, cx| {
            let mut acc = String::new();
            let mut err_msg: Option<String> = None;
            while let Some(delta) = rx.recv().await {
                match delta {
                    StreamDelta::Content(s) => {
                        acc.push_str(&s);
                        let snap = normalize_lexicon_ai_markdown(&acc);
                        if !snap.is_empty() {
                            let _ = this.update(cx, |app, cx| {
                                app.set_lexicon_ai_note(Some(snap), cx);
                                cx.notify();
                            });
                        }
                    }
                    StreamDelta::Error(e) => {
                        err_msg = Some(e);
                        break;
                    }
                    StreamDelta::Done { .. } | StreamDelta::Cancelled => break,
                    StreamDelta::Thinking(_) => {}
                }
            }
            let _ = this.update(cx, |app, cx| {
                app.lexicon.ai_busy = false;
                if let Some(err) = err_msg {
                    app.set_lexicon_ai_note(Some(format!("**Smart Nuance error:** {err}")), cx);
                    app.status_text = SharedString::from(format!("Smart Nuance error: {err}"));
                } else {
                    let final_note = normalize_lexicon_ai_markdown(&acc);
                    if final_note.is_empty() {
                        app.set_lexicon_ai_note(
                            Some("*Model returned no nuance note.*".to_string()),
                            cx,
                        );
                    } else {
                        app.set_lexicon_ai_note(Some(final_note), cx);
                    }
                    app.status_text =
                        SharedString::from(format!("Smart Nuance ready for '{word}'"));
                }
                cx.notify();
            });
        })
        .detach();
    }


    pub(crate) fn start_lexicon_install(&mut self, pack: LexiconPack, cx: &mut Context<Self>) {
        self.start_lexicon_install_with_tls(pack, false, cx);
    }

    pub(crate) fn start_lexicon_install_with_tls(
        &mut self,
        pack: LexiconPack,
        insecure_tls: bool,
        cx: &mut Context<Self>,
    ) {
        if self.lexicon.install_progress.is_some() {
            return;
        }
        let db_path = self.lexicon.db_path.clone();
        // Release any open SQLite handles before replacing `lexicon.db` (critical on Windows
        // where open handles block rename, and ensures fresh inode reload on macOS/Linux).
        self.lexicon.store = None;
        if let Ok(mut sc) = self.prompt.spell_checker.lock() {
            sc.set_lexicon_db_path(None);
        }
        let opts = LexiconInstallOptions::from_env(insecure_tls);
        let cancel = Arc::new(AtomicBool::new(false));
        self.llm.cancel_flag = Some(cancel.clone());
        self.lexicon.install_error = None;
        self.lexicon.last_install_pack = pack;
        let init = LexiconProgress {
            stage: "Starting".to_string(),
            detail: if opts.insecure_tls {
                format!("Preparing {} lexicon pack (TLS cert override)…", pack.as_str())
            } else {
                format!("Preparing {} lexicon pack…", pack.as_str())
            },
            fraction: Some(0.0),
        };
        self.status_text = SharedString::from(init.format_status());
        self.lexicon.install_progress = Some(init);
        cx.notify();

        let (tx, mut rx) = mpsc::unbounded_channel::<LexiconProgress>();
        let rt = self.rt.clone();
        let handle = rt.spawn(async move {
            install_lexicon_with_options(&db_path, pack, &opts, &cancel, |p| {
                let _ = tx.send(p);
            })
            .await
        });

        cx.spawn(async move |this, cx| {
            while let Some(prog) = rx.recv().await {
                if this
                    .update(cx, |app, cx| {
                        app.status_text = SharedString::from(prog.format_status());
                        app.lexicon.install_progress = Some(prog);
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
            let res = handle.await;
            let _ = this.update(cx, |app, cx| {
                app.lexicon.install_progress = None;
                app.llm.cancel_flag = None;
                match res {
                    Ok(Ok(status)) => {
                        app.lexicon.install_error = None;
                        app.lexicon.store = None;
                        app.ensure_lexicon_loaded();
                        app.sync_editor_underlines(cx);
                        app.status_text = SharedString::from(format!(
                            "Lexicon ready ({} senses, {} thesaurus roots)",
                            status.sense_count, status.moby_count
                        ));
                        if app.lexicon.open {
                            app.refresh_lexicon_lookup(cx);
                        }
                    }
                    Ok(Err(err)) => {
                        let raw = format!("{err:#}");
                        let msg = sanitize_lexicon_error_for_ui(&raw);
                        app.lexicon.install_error = Some(msg.clone());
                        app.ensure_lexicon_loaded();
                        app.status_text = SharedString::from(msg);
                    }
                    Err(e) => {
                        let msg = format!("{e}");
                        app.lexicon.install_error = Some(msg.clone());
                        app.ensure_lexicon_loaded();
                        app.status_text = SharedString::from(format!("Lexicon task error: {msg}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }


    pub(crate) fn toggle_ai_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.layout.zen_mode {
            if !self.ai_drawer.open {
                self.prompt.history_popup_open = false;
                self.prompt.predictive_popup_open = false;
                self.prompt.predictive_items.clear();
                self.prompt.slash_matches.clear();
                self.lexicon.open = false;
                self.overlays.active_picker = None;
                self.ai_drawer.mode = AiDrawerMode::Scratchpad;
                self.ai_drawer.target_override = None;
                self.ai_drawer.zen_tab = ZenCompanionTab::Assistant;
                self.ai_drawer.open = true;
                self.ai_drawer
                    .input
                    .update(cx, |inp, cx| inp.focus(window, cx));
                cx.notify();
                return;
            }
            // In Zen Mode, Ctrl+I is a smooth single-key toggle:
            // - If Assistant input already has focus -> close the docked Companion pane.
            // - If writing editor (or Creative tab) has focus -> jump to Assistant tab & focus input!
            let ai_focused = self
                .ai_drawer
                .input
                .read(cx)
                .focus_handle(cx)
                .is_focused(window);
            if ai_focused && self.ai_drawer.zen_tab == ZenCompanionTab::Assistant {
                self.ai_drawer.open = false;
                self.ai_drawer.slash_matches.clear();
                self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
            } else {
                self.ai_drawer.zen_tab = ZenCompanionTab::Assistant;
                self.ai_drawer
                    .input
                    .update(cx, |inp, cx| inp.focus(window, cx));
            }
            cx.notify();
            return;
        }

        if self.ai_drawer.open {
            self.ai_drawer.open = false;
            self.ai_drawer.slash_matches.clear();
            self.focus_after_overlay(window, cx);
            cx.notify();
            return;
        }
        self.prompt.history_popup_open = false;
        self.prompt.predictive_popup_open = false;
        self.prompt.predictive_items.clear();
        self.prompt.slash_matches.clear();
        self.lexicon.open = false;
        self.overlays.active_picker = None;
        self.ai_drawer.mode = AiDrawerMode::Session;
        self.ai_drawer.target_override = None;
        self.ai_drawer.open = true;
        self.ai_drawer.input.update(cx, |inp, cx| inp.focus(window, cx));
        cx.notify();
    }

    pub(crate) fn switch_zen_companion_tab(
        &mut self,
        tab: ZenCompanionTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ai_drawer.open = true;
        self.ai_drawer.zen_tab = tab;
        match tab {
            ZenCompanionTab::Assistant => {
                self.ai_drawer
                    .input
                    .update(cx, |inp, cx| inp.focus(window, cx));
            }
            ZenCompanionTab::WordWeb => {
                self.ensure_lexicon_loaded();
                // Seed Word-Web from the word under the Zen cursor if available!
                let (text, cursor) = {
                    let ed = self.prompt.input.read(cx);
                    (ed.value().to_string(), ed.cursor())
                };
                let (_, _, tok) = token_at_cursor(&text, cursor);
                let clean = tok
                    .trim_matches(|c: char| !(c.is_alphabetic() || c == '\'' || c == '-'))
                    .to_lowercase();
                if clean.chars().count() >= 2 && self.lexicon.store.is_some() {
                    self.lexicon.scratch_word = Some(clean.clone());
                    self.deck
                        .web_search_input
                        .update(cx, |inp, cx| inp.set_value(clean, window, cx));
                    self.refresh_lexicon_word_web();
                } else if self.lexicon.web_constellation.spokes.is_empty()
                    && self.active_lexicon_word().is_some()
                {
                    self.refresh_lexicon_word_web();
                }
            }
            ZenCompanionTab::Spark => {
                if self.lexicon.spark_board.len() < 4 {
                    self.roll_lexicon_spark_board(self.lexicon.spark_category, false, cx);
                }
            }
        }
        cx.notify();
    }

    /// Captures a still, on-demand Markdown preview snapshot from the current Zen editor buffer
    /// (called only when opening Preview via `Alt+D`, clicking Refresh, or saving via `Ctrl+S` —
    /// never per-keystroke while writing).
    pub(crate) fn snapshot_zen_preview_from_editor(&mut self, cx: &mut Context<Self>) {
        let live_text = self.prompt.input.read(cx).value().to_string();
        let md = if live_text.trim().is_empty() {
            "*Start writing to preview…*".to_string()
        } else {
            live_text
        };
        self.doc.md_state.update(cx, |st, cx| {
            st.set_text(&md, cx);
        });
        cx.notify();
    }

    pub(crate) fn load_zen_reference_content(
        &self,
        source: &ZenRefSource,
    ) -> anyhow::Result<(String, String)> {
        let (abs_path, rel_label) = match source {
            ZenRefSource::Workspace(rel) => {
                let root = self
                    .workspace
                    .dir
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("No workspace attached"))?;
                resolve_workspace_path(root, rel, true)?
            }
            ZenRefSource::External(path) => {
                if !path.is_file() {
                    anyhow::bail!("Reference file not found: {}", path.display());
                }
                (path.clone(), path.display().to_string())
            }
        };

        if is_table_path(&abs_path) {
            let wb = load_workbook_file(&abs_path, &rel_label, None)?;
            let mut md = format!("### {}\n\n", source.short_label());
            let mut plain = String::new();
            if let Some(sheet) = wb.sheets.first() {
                let cols = sheet.columns.len().min(12);
                if cols > 0 {
                    md.push('|');
                    for col in sheet.columns.iter().take(cols) {
                        let name = col.header.replace('|', "\\|");
                        md.push_str(&format!(" {name} |"));
                    }
                    md.push('\n');
                    md.push('|');
                    for _ in 0..cols {
                        md.push_str(" --- |");
                    }
                    md.push('\n');
                    for row in sheet.rows.iter().take(60) {
                        md.push('|');
                        for ci in 0..cols {
                            let val = row
                                .get(ci)
                                .map(|c| c.display().replace('|', "\\|").replace('\n', " "))
                                .unwrap_or_default();
                            md.push_str(&format!(" {val} |"));
                        }
                        md.push('\n');
                    }
                    if sheet.rows.len() > 60 {
                        md.push_str(&format!(
                            "\n*Showing 60 of {} rows from sheet `{}`.*\n",
                            sheet.rows.len(),
                            sheet.name
                        ));
                    }
                    plain = md.clone();
                } else {
                    md.push_str("*Empty table.*\n");
                }
            } else {
                md.push_str("*No sheets found.*\n");
            }
            return Ok((md, plain));
        }

        if is_pdf_path(&abs_path) {
            let pdf = load_pdf_file(&abs_path, &rel_label)?;
            let mut md = String::new();
            for page in pdf.pages.iter().take(40) {
                md.push_str(&format!("### Page {}\n\n{}\n\n", page.page_num, page.text.trim()));
            }
            if pdf.pages.len() > 40 {
                md.push_str(&format!(
                    "*Showing first 40 of {} pages.*\n",
                    pdf.pages.len()
                ));
            }
            if md.trim().is_empty() {
                md = "*No extractable text in PDF.*".to_string();
            }
            let plain = md.clone();
            return Ok((md, plain));
        }

        if is_html_path(&abs_path) {
            let html = load_html_file(&abs_path, &rel_label)?;
            let md = if html.full_markdown.trim().is_empty() {
                "*Empty HTML document.*".to_string()
            } else {
                html.full_markdown
            };
            let plain = md.clone();
            return Ok((md, plain));
        }

        if is_word_doc_path(&abs_path) {
            let word = load_word_doc_file(&abs_path, &rel_label)?;
            let rendered = word.view_markdown(None, true);
            let md = if rendered.trim().is_empty() {
                "*Empty Word / OpenDocument file.*".to_string()
            } else {
                rendered
            };
            let plain = md.clone();
            return Ok((md, plain));
        }

        if is_deck_path(&abs_path) {
            let deck = load_deck_file(&abs_path, &rel_label)?;
            let mut md = String::new();
            for slide in &deck.slides {
                let heading = if slide.title.trim().is_empty() {
                    format!("Slide {}", slide.slide_num)
                } else {
                    format!("Slide {}: {}", slide.slide_num, slide.title.trim())
                };
                md.push_str(&format!("### {heading}\n\n{}\n\n", slide.plain_text.trim()));
                if !slide.notes.trim().is_empty() {
                    md.push_str(&format!("> **Notes:** {}\n\n", slide.notes.trim()));
                }
            }
            if md.trim().is_empty() {
                md = "*Empty slide deck.*".to_string();
            }
            let plain = md.clone();
            return Ok((md, plain));
        }

        let raw = std::fs::read_to_string(&abs_path)?;
        let ext = abs_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let md = if raw.trim().is_empty() {
            "*Empty reference file.*".to_string()
        } else if matches!(ext.as_str(), "md" | "markdown" | "txt" | "org" | "rst" | "") {
            raw.clone()
        } else {
            format!("```{ext}\n{raw}\n```")
        };
        Ok((md, raw))
    }

    pub(crate) fn open_zen_reference_doc(&mut self, source: ZenRefSource, cx: &mut Context<Self>) {
        match self.load_zen_reference_content(&source) {
            Ok((md, raw_text)) => {
                if let Some(existing_idx) = self
                    .workspace
                    .zen_ref_tabs
                    .iter()
                    .position(|t| t.source == source)
                {
                    let md_state = self.workspace.zen_ref_tabs[existing_idx].md_state.clone();
                    md_state.update(cx, |st, cx| st.set_text(&md, cx));
                    self.workspace.zen_ref_tabs[existing_idx].raw_text = raw_text;
                    self.workspace.zen_ref_active = Some(existing_idx);
                } else {
                    let md_state = cx.new(|cx| TextViewState::markdown(&md, cx));
                    cx.observe(&md_state, |_, _, cx| cx.notify()).detach();
                    self.workspace.zen_ref_tabs.push(ZenReferenceTab {
                        source: source.clone(),
                        md_state,
                        raw_text,
                        include_in_ai: true,
                    });
                    self.workspace.zen_ref_active = Some(self.workspace.zen_ref_tabs.len() - 1);
                }
                self.layout.zen_preview_open = true;
                self.status_text = SharedString::from(format!(
                    "Reference: {} (read-only)",
                    source.short_label()
                ));
                cx.notify();
            }
            Err(err) => {
                self.status_text =
                    SharedString::from(format!("Could not open reference: {err}"));
                cx.notify();
            }
        }
    }

    pub(crate) fn select_zen_reference_tab(&mut self, tab: Option<usize>, cx: &mut Context<Self>) {
        match tab {
            None => {
                self.workspace.zen_ref_active = None;
                self.layout.zen_preview_open = true;
                self.snapshot_zen_preview_from_editor(cx);
            }
            Some(idx) if idx < self.workspace.zen_ref_tabs.len() => {
                self.workspace.zen_ref_active = Some(idx);
                self.layout.zen_preview_open = true;
                cx.notify();
            }
            _ => {}
        }
    }

    pub(crate) fn close_zen_reference_tab(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx >= self.workspace.zen_ref_tabs.len() {
            return;
        }
        self.workspace.zen_ref_tabs.remove(idx);
        self.workspace.zen_ref_active = match self.workspace.zen_ref_active {
            None => None,
            Some(active) if active == idx => {
                if self.workspace.zen_ref_tabs.is_empty() {
                    self.snapshot_zen_preview_from_editor(cx);
                    None
                } else {
                    Some(idx.min(self.workspace.zen_ref_tabs.len() - 1))
                }
            }
            Some(active) if active > idx => Some(active - 1),
            Some(active) => Some(active),
        };
        cx.notify();
    }

    pub(crate) fn toggle_zen_reference_ai_pin(&mut self, idx: usize, cx: &mut Context<Self>) {
        if let Some(tab) = self.workspace.zen_ref_tabs.get_mut(idx) {
            tab.include_in_ai = !tab.include_in_ai;
            let state = if tab.include_in_ai {
                "pinned to Companion (read-only)"
            } else {
                "unpinned from Companion"
            };
            self.status_text =
                SharedString::from(format!("Reference `{}` {state}", tab.source.short_label()));
            cx.notify();
        }
    }

    pub(crate) fn refresh_active_zen_reference(&mut self, cx: &mut Context<Self>) {
        if let Some(idx) = self.workspace.zen_ref_active
            && let Some(source) = self.workspace.zen_ref_tabs.get(idx).map(|t| t.source.clone())
        {
            self.open_zen_reference_doc(source, cx);
        } else {
            self.snapshot_zen_preview_from_editor(cx);
        }
    }

    pub(crate) fn swap_active_zen_reference_to_working(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(idx) = self.workspace.zen_ref_active else {
            return;
        };
        let Some(ref_rel) = self
            .workspace
            .zen_ref_tabs
            .get(idx)
            .and_then(|t| t.source.workspace_rel().map(str::to_string))
        else {
            return;
        };
        if is_readonly_doc_path(std::path::Path::new(&ref_rel)) {
            self.status_text = SharedString::from(format!(
                "Read-only file `{ref_rel}` stays in Reference — open in Document view and click Edit as .md copy"
            ));
            cx.notify();
            return;
        }
        let prev_working = self
            .workspace
            .editing_file
            .clone()
            .or_else(|| self.workspace.active_doc.clone());

        if self.workspace.draft_stash.contains_key(&ref_rel) {
            self.restore_stashed_draft(&ref_rel, window, cx);
        } else {
            self.open_workspace_doc(&ref_rel, Some(window), cx);
        }

        if let Some(prev) = prev_working
            && prev != ref_rel
        {
            self.open_zen_reference_doc(ZenRefSource::Workspace(prev), cx);
        }
        self.status_text = SharedString::from(format!("Working document: {ref_rel}"));
        cx.notify();
    }

    pub(crate) fn browse_external_zen_reference(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(SharedString::from("Open Read-Only Reference Document")),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(chosen) = paths.into_iter().next()
            {
                let _ = this.update_in(cx, |app, _window, cx| {
                    app.open_zen_reference_doc(ZenRefSource::External(chosen), cx);
                });
            }
        })
        .detach();
    }

    pub(crate) fn build_zen_reference_ai_context(
        &self,
        active_working_rel: Option<&str>,
    ) -> Option<String> {
        if !self.layout.zen_mode {
            return None;
        }
        const MAX_PER_DOC_CHARS: usize = 16_000;
        const MAX_TOTAL_CHARS: usize = 32_000;
        let working_label = active_working_rel.unwrap_or("Shosai Scratchpad");
        let mut sections = Vec::new();
        let mut used_chars = 0usize;

        for tab in &self.workspace.zen_ref_tabs {
            if !tab.include_in_ai || tab.raw_text.trim().is_empty() {
                continue;
            }
            if active_working_rel.is_some() && tab.source.workspace_rel() == active_working_rel {
                continue;
            }
            let remaining = MAX_TOTAL_CHARS.saturating_sub(used_chars);
            if remaining < 200 {
                break;
            }
            let budget = remaining.min(MAX_PER_DOC_CHARS);
            let mut body: String = tab.raw_text.chars().take(budget).collect();
            if tab.raw_text.chars().count() > budget {
                body.push_str("\n…[truncated for context budget]");
            }
            used_chars += body.len();
            sections.push(format!(
                "### Reference: `{}`\n\n{}",
                tab.source.display_path(),
                body
            ));
        }

        if sections.is_empty() {
            return None;
        }
        Some(format!(
            "## READ-ONLY REFERENCE DOCUMENTS (background only — DO NOT edit)\n\
             The user is actively writing the WORKING DOCUMENT (`{working_label}`). \
             The document(s) below are open side-by-side strictly as read-only reference material (outline, notes, facts, continuity). \
             Never propose `jinrai-file` blocks or edits for reference documents; any edits must target ONLY `{working_label}`.\n\n{}",
            sections.join("\n\n---\n\n")
        ))
    }

    pub(crate) fn clear_ai_drawer_history(&mut self, cx: &mut Context<Self>) {
        self.ai_drawer.history.clear();
        self.ai_drawer.pending_prompt = None;
        self.ai_drawer.reply_raw.clear();
        self.ai_drawer.md_state.update(cx, |st, cx| {
            st.set_text("", cx);
        });
        self.status_text = SharedString::from("Cleared Assistant conversation");
        cx.notify();
    }

    pub(crate) fn rebuild_ai_drawer_markdown(&mut self, streaming_reply: Option<&str>, cx: &mut Context<Self>) {
        let mut md = String::new();
        for (idx, (q, a)) in self.ai_drawer.history.iter().enumerate() {
            if idx > 0 {
                md.push_str("\n\n---\n\n");
            }
            let a_fmt = format_turn_data_blocks_for_display(
                &format!("drawer-{idx}"),
                a,
                &self.results.edit_blocks_expanded,
            );
            md.push_str(&format!("**You:** {q}\n\n{a_fmt}"));
        }
        if let Some(live) = streaming_reply {
            if !md.is_empty() {
                md.push_str("\n\n---\n\n");
            }
            let live_fmt = format_turn_data_blocks_for_display(
                "drawer-live",
                live,
                &self.results.edit_blocks_expanded,
            );
            if let Some(ref q) = self.ai_drawer.pending_prompt {
                md.push_str(&format!("**You:** {q}\n\n{live_fmt}"));
            } else {
                md.push_str(&live_fmt);
            }
        } else if md.is_empty() && !self.ai_drawer.reply_raw.is_empty() {
            md = format_turn_data_blocks_for_display(
                "drawer-live",
                &self.ai_drawer.reply_raw,
                &self.results.edit_blocks_expanded,
            );
        }
        self.ai_drawer.md_state.update(cx, |st, cx| {
            st.set_text(&md, cx);
        });
    }


    pub(crate) fn stop_ai_drawer(&mut self, cx: &mut Context<Self>) {
        if let Some(flag) = self.ai_drawer.cancel.take() {
            flag.store(true, Ordering::Relaxed);
        }
        self.ai_drawer.busy = false;
        self.status_text = SharedString::from("Stopped Companion generation");
        cx.notify();
    }


    pub(crate) fn set_ai_drawer_reply(&mut self, md: String, cx: &mut Context<Self>) {
        self.ai_drawer.reply_raw = md.clone();
        if self.layout.zen_mode && (!self.ai_drawer.history.is_empty() || self.ai_drawer.pending_prompt.is_some()) {
            self.rebuild_ai_drawer_markdown(Some(&md), cx);
        } else {
            let formatted = format_turn_data_blocks_for_display(
                "drawer-live",
                &md,
                &self.results.edit_blocks_expanded,
            );
            self.ai_drawer.md_state.update(cx, |st, cx| {
                st.set_text(&formatted, cx);
            });
        }
        cx.notify();
    }

    pub(crate) fn commit_ai_drawer_turn(&mut self, final_reply: String, cx: &mut Context<Self>) {
        self.ai_drawer.reply_raw = final_reply.clone();
        if self.layout.zen_mode {
            if let Some(q) = self.ai_drawer.pending_prompt.take() {
                self.ai_drawer.history.push((q, final_reply));
                if self.ai_drawer.history.len() > 16 {
                    self.ai_drawer.history.remove(0);
                }
            }
            self.rebuild_ai_drawer_markdown(None, cx);
        } else {
            self.ai_drawer.pending_prompt = None;
            let formatted = format_turn_data_blocks_for_display(
                "drawer-live",
                &final_reply,
                &self.results.edit_blocks_expanded,
            );
            self.ai_drawer.md_state.update(cx, |st, cx| {
                st.set_text(&formatted, cx);
            });
        }
        cx.notify();
    }

    pub(crate) fn replace_selection_with_ai_drawer(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = self.ai_drawer.reply_raw.trim().to_string();
        if text.is_empty() {
            return;
        }
        let (cur_val, sel) = {
            let ed = self.prompt.input.read(cx);
            (ed.value().to_string(), ed.selected_range())
        };
        if sel.start == sel.end {
            self.insert_ai_drawer_at_cursor(window, cx);
            return;
        }
        let start = clamp_char_boundary(&cur_val, sel.start);
        let end = clamp_char_boundary(&cur_val, sel.end).max(start);
        let mut next = String::with_capacity(cur_val.len() + text.len());
        next.push_str(&cur_val[..start]);
        next.push_str(&text);
        let new_pos = next.len();
        next.push_str(&cur_val[end..]);
        self.prompt.input.update(cx, |ed, cx| {
            ed.set_value(next, window, cx);
            ed.set_selections(vec![(new_pos..new_pos, false)], cx);
            ed.focus(window, cx);
        });
        self.on_prompt_changed(cx);
        if !self.layout.zen_mode {
            self.ai_drawer.open = false;
        }
        self.status_text = SharedString::from("Replaced selection with reply");
        cx.notify();
    }


    pub(crate) fn insert_ai_drawer_at_cursor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.ai_drawer.reply_raw.trim().to_string();
        if text.is_empty() {
            return;
        }
        if self.doc.active_table_editor.is_some() {
            self.table_editor_paste_text(&text, Some(window), cx);
            self.ai_drawer.open = false;
            self.ai_drawer.slash_matches.clear();
            self.focus_after_overlay(window, cx);
            cx.notify();
            return;
        }
        let (cur_val, pos) = {
            let ed = self.prompt.input.read(cx);
            (ed.value().to_string(), ed.cursor().min(ed.value().len()))
        };
        let mut next = String::with_capacity(cur_val.len() + text.len() + 4);
        let prefix = &cur_val[..pos];
        let suffix = &cur_val[pos..];
        next.push_str(prefix);
        if !prefix.is_empty() && !prefix.ends_with('\n') && !prefix.ends_with(' ') {
            next.push_str("\n\n");
        }
        next.push_str(&text);
        let new_pos = next.len();
        if !suffix.is_empty() && !suffix.starts_with('\n') {
            next.push('\n');
        }
        next.push_str(suffix);

        self.prompt.input.update(cx, |ed, cx| {
            ed.set_value(next.clone(), window, cx);
            ed.set_selections(vec![(new_pos..new_pos, false)], cx);
            ed.focus(window, cx);
        });
        self.on_prompt_changed(cx);
        if !self.layout.zen_mode {
            self.ai_drawer.open = false;
        }
        self.status_text = SharedString::from("Inserted reply at cursor");
        cx.notify();
    }


    pub(crate) fn copy_ai_drawer_reply(&mut self, cx: &mut Context<Self>) {
        let text = self.ai_drawer.reply_raw.trim().to_string();
        if text.is_empty() {
            return;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.status_text = SharedString::from("Copied reply");
        cx.notify();
    }


    pub(crate) fn resolve_ai_drawer_target(&self, cx: &App) -> ResolvedDrawerTarget {
        let (live_prose, sel) = {
            let ed = self.prompt.input.read(cx);
            (ed.value().to_string(), ed.selected_range())
        };
        let selected_excerpt: Option<(std::ops::Range<usize>, String)> = if sel.end > sel.start {
            let start = clamp_char_boundary(&live_prose, sel.start);
            let end = clamp_char_boundary(&live_prose, sel.end).max(start);
            live_prose
                .get(start..end)
                .map(|s| s.to_string())
                .filter(|s| !s.trim().is_empty())
                .map(|s| (start..end, s))
        } else {
            None
        };

        let doc_rel = self
            .doc
            .active_table_editor
            .as_ref()
            .map(|te| te.rel_path.clone())
            .or_else(|| self.workspace.editing_file.clone())
            .or_else(|| self.workspace.active_doc.clone());

        let doc_text = if self.workspace.editing_file.is_some()
            && self.workspace.editing_snippet.is_none()
        {
            live_prose.clone()
        } else if let (Some(root), Some(rel)) = (&self.workspace.dir, doc_rel.as_deref())
            && !is_table_path(std::path::Path::new(rel))
            && !is_pdf_path(std::path::Path::new(rel))
            && let Ok((_, disk_txt)) = read_workspace_file(root, rel)
        {
            disk_txt
        } else if !self.doc.content.trim().is_empty() {
            self.doc.content.to_string()
        } else {
            String::new()
        };

        let has_live_prompt = !live_prose.trim().is_empty();
        let has_active_doc = self.doc.active_table_editor.is_some()
            || self.workspace.editing_file.is_some()
            || doc_rel.is_some()
            || !doc_text.trim().is_empty();

        let available: Vec<DrawerTarget> = if self.doc.active_table_editor.is_some() {
            vec![DrawerTarget::ActiveDoc]
        } else if self.workspace.editing_file.is_some() {
            if selected_excerpt.is_some() {
                vec![DrawerTarget::PromptSelection, DrawerTarget::ActiveDoc]
            } else {
                vec![DrawerTarget::ActiveDoc]
            }
        } else {
            let mut list = Vec::new();
            if selected_excerpt.is_some() {
                list.push(DrawerTarget::PromptSelection);
            }
            if has_live_prompt {
                list.push(DrawerTarget::PromptDraft);
            }
            if !self.layout.zen_mode && has_active_doc {
                list.push(DrawerTarget::ActiveDoc);
            }
            if list.is_empty() {
                list.push(DrawerTarget::PromptDraft);
            }
            list
        };

        let target = self
            .ai_drawer
            .target_override
            .filter(|t| available.contains(t))
            .unwrap_or(available[0]);

        let (label, text, selection_range) = match target {
            DrawerTarget::PromptSelection => {
                if let Some((range, excerpt)) = selected_excerpt {
                    let wc = excerpt.split_whitespace().count();
                    (format!("Selection ({wc}w)"), excerpt, Some(range))
                } else {
                    ("Selection".to_string(), String::new(), None)
                }
            }
            DrawerTarget::PromptDraft => {
                let wc = live_prose.split_whitespace().count();
                let lbl = if wc > 0 {
                    format!("Prompt ({wc}w)")
                } else {
                    "Prompt Draft".to_string()
                };
                (lbl, live_prose.clone(), None)
            }
            DrawerTarget::ActiveDoc => {
                let lbl = if let Some(te) = self.doc.active_table_editor.as_ref()
                    && let Some(sh) = self
                        .doc
                        .active_table
                        .as_ref()
                        .and_then(|wb| wb.sheets.get(te.sheet_idx))
                {
                    format!("Live Grid • {} ({})", te.rel_path, te.coord_label(sh))
                } else if let Some(ref rel) = doc_rel {
                    if self
                        .workspace
                        .manuscript_stats
                        .as_ref()
                        .map(|m| m.is_structured)
                        .unwrap_or(false)
                    {
                        format!("Context Pack • {rel}")
                    } else {
                        rel.clone()
                    }
                } else {
                    "Document".to_string()
                };
                (lbl, doc_text, None)
            }
        };

        ResolvedDrawerTarget {
            target,
            label,
            text,
            full_prompt: live_prose,
            selection_range,
            doc_rel,
            available,
        }
    }

    pub(crate) fn cycle_ai_drawer_target(&mut self, cx: &mut Context<Self>) {
        let resolved = self.resolve_ai_drawer_target(cx);
        if resolved.available.len() <= 1 {
            return;
        }
        let pos = resolved
            .available
            .iter()
            .position(|&t| t == resolved.target)
            .unwrap_or(0);
        let next = resolved.available[(pos + 1) % resolved.available.len()];
        self.ai_drawer.target_override = Some(next);
        cx.notify();
    }


    /// Phase 1.2: Live Typed Command Signature Help & Dataspace (`file::node`) autocomplete
    /// inside the AI / Prompt Popover (`Alt+I` & Zen Companion).
    pub(crate) fn compute_ai_drawer_completions(
        &mut self,
        val: &str,
        cursor: usize,
        explicit_trigger: bool,
    ) -> (Option<ActiveSignatureHelp>, Vec<CompletionItem>, bool) {
        self.refresh_predictive_sources();
        let sig = self.with_command_runtime_context(|rt| inspect_command_at_cursor(val, cursor, rt));

        // Always make workspace docs & active document structures available in the AI Drawer
        // (even in Zen mode or while editing a file when Column 2 is collapsed!).
        let active_doc_structs = {
            let mut structs = self.doc_structures_for_prompt_cursor(val, cursor);
            if structs.is_empty() && !self.prompt.cached_doc_structures.is_empty() {
                structs = self.prompt.cached_doc_structures.clone();
            }
            structs
        };
        let ws_docs: Vec<String> = if !self.prompt.cached_workspace_docs.is_empty() {
            self.prompt.cached_workspace_docs.clone()
        } else {
            self.workspace.files.iter().map(|f| f.rel.clone()).collect()
        };
        let (ws, _, raw_tok) = token_at_cursor(val, cursor);
        let safe_cur = cursor.min(val.len());
        let typed_tok = if safe_cur >= ws && val.is_char_boundary(ws) && val.is_char_boundary(safe_cur) {
            &val[ws..safe_cur]
        } else {
            raw_tok
        };
        let is_dataspace_trigger = typed_tok.contains("::") || typed_tok.starts_with('@');

        let dict_suggs = if explicit_trigger {
            self.dict_completions_for_cursor(val, cursor, 10)
        } else {
            Vec::new()
        };
        let pctx = PredictiveContext {
            prompt: val,
            cursor: Some(cursor),
            history: &self.prompt.history,
            session_vocab: &self.prompt.session_vocab,
            workspace_docs: &ws_docs,
            doc_structures: &active_doc_structs,
            comfy_images: if self.comfy.diffusion_enabled {
                &self.prompt.cached_comfy_images
            } else {
                &[]
            },
            spell_suggestions: &[],
            dict_completions: &dict_suggs,
        };

        let mut merged: Vec<CompletionItem> = Vec::new();
        if let Some(ref s) = sig {
            for item in &s.completions {
                if !merged.iter().any(|m| m.full_text == item.full_text) {
                    merged.push(item.clone());
                }
            }
        }
        let should_collect_predictive =
            explicit_trigger || is_dataspace_trigger || self.ai_drawer.completion_open;
        if should_collect_predictive {
            for item in suggest_completions(&pctx, 12) {
                if !explicit_trigger
                    && is_dataspace_trigger
                    && !matches!(
                        item.source,
                        SuggestionSource::DocStructure | SuggestionSource::WorkspaceDoc
                    )
                {
                    continue;
                }
                if !merged.iter().any(|m| m.full_text == item.full_text) {
                    merged.push(item);
                }
            }
        }
        merged.truncate(12);
        let auto_open = (explicit_trigger || is_dataspace_trigger) && !merged.is_empty();
        (sig, merged, auto_open)
    }

    pub(crate) fn on_ai_drawer_changed(&mut self, cx: &mut Context<Self>) {
        let (val, cursor) = {
            let inp = self.ai_drawer.input.read(cx);
            (inp.value().to_string(), inp.cursor())
        };
        self.ai_drawer.slash_matches = filter_slash_commands(&val);
        self.ai_drawer.slash_idx = 0;
        self.ai_drawer.slash_scroll.scroll_to_item(0);

        if !self.ai_drawer.slash_matches.is_empty() {
            self.ai_drawer.active_signature_help = None;
            self.ai_drawer.completion_items.clear();
            self.ai_drawer.completion_open = false;
            self.ai_drawer.completion_idx = 0;
            cx.notify();
            return;
        }

        let was_open = self.ai_drawer.completion_open;
        let (sig, items, auto_open) = self.compute_ai_drawer_completions(&val, cursor, false);
        self.ai_drawer.active_signature_help = sig;
        if auto_open || (was_open && !items.is_empty()) {
            self.ai_drawer.completion_items = items;
            self.ai_drawer.completion_open = true;
            self.ai_drawer.completion_idx = self
                .ai_drawer
                .completion_idx
                .min(self.ai_drawer.completion_items.len().saturating_sub(1));
        } else {
            self.ai_drawer.completion_items.clear();
            self.ai_drawer.completion_open = false;
            self.ai_drawer.completion_idx = 0;
        }
        cx.notify();
    }

    pub(crate) fn open_ai_drawer_completions(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (val, cursor) = {
            let inp = self.ai_drawer.input.read(cx);
            (inp.value().to_string(), inp.cursor())
        };
        self.ai_drawer.slash_matches.clear();
        let (sig, items, _) = self.compute_ai_drawer_completions(&val, cursor, true);
        self.ai_drawer.active_signature_help = sig;
        self.ai_drawer.completion_items = items;
        self.ai_drawer.completion_open = !self.ai_drawer.completion_items.is_empty();
        self.ai_drawer.completion_idx = 0;
        self.ai_drawer.completion_scroll.scroll_to_item(0);
        if !self.ai_drawer.completion_open {
            self.status_text = SharedString::from("No command or dataspace completions at cursor");
        }
        cx.notify();
    }

    pub(crate) fn accept_ai_drawer_completion_text(
        &mut self,
        full_text: String,
        cursor_after: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let safe_cur = cursor_after.min(full_text.len());
        self.ai_drawer.completion_open = false;
        self.ai_drawer.completion_items.clear();
        self.ai_drawer.completion_idx = 0;
        self.ai_drawer.input.update(cx, |inp, cx| {
            inp.set_value(full_text, window, cx);
            inp.set_selections(vec![(safe_cur..safe_cur, false)], cx);
            inp.focus(window, cx);
        });
        self.on_ai_drawer_changed(cx);
    }

    pub(crate) fn accept_ai_drawer_completion(
        &mut self,
        idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(item) = self.ai_drawer.completion_items.get(idx).cloned() {
            self.accept_ai_drawer_completion_text(item.full_text, item.cursor_after, window, cx);
        }
    }

    pub(crate) fn run_ai_drawer_command(&mut self, raw_cmd: String, window: &mut Window, cx: &mut Context<Self>) {
        let raw = raw_cmd.trim().to_string();
        if raw.is_empty() {
            return;
        }
        self.ai_drawer.slash_matches.clear();
        self.ai_drawer.slash_idx = 0;
        self.ai_drawer.active_signature_help = None;
        self.ai_drawer.completion_items.clear();
        self.ai_drawer.completion_open = false;
        self.ai_drawer.completion_idx = 0;

        // Commit any in-flight active cell edit before sending live table context to Ollama or a command
        if self.doc.active_table_editor.is_some() {
            self.table_editor_commit_cell_input(cx);
        }

        let resolved = self.resolve_ai_drawer_target(cx);
        let is_editorial_slash = parse_slash_command(&raw).is_some_and(|(cmd, _)| {
            matches!(
                cmd.cmd,
                "/proofread" | "/grammar" | "/preflight" | "/radar" | "/write-file" | "/write"
            )
        });
        let is_prompt_edit_sidechannel = is_editorial_slash
            || (!resolved.text.trim().is_empty()
                && is_prompt_rewrite_intent(&raw, resolved.target));

        // Session mode: full command & multi-turn chat parity straight into Results without touching
        // the Prompt Table Editor or Markdown Editor underneath — except prompt/doc editorial tools
        // (/proofread, /grammar, /radar, /write, and direct prompt rewrites), which run silently
        // against the active DrawerTarget so they never clutter main Session chat!
        if self.ai_drawer.mode == AiDrawerMode::Session && !is_prompt_edit_sidechannel {
            self.ai_drawer.input.update(cx, |inp, cx| {
                inp.set_value("", window, cx);
            });
            self.ai_drawer.open = false;
            self.focus_after_overlay(window, cx);
            self.send_prompt_from_text(raw, false, window, cx);
            return;
        }

        if self.ai_drawer.busy {
            return;
        }
        self.ai_drawer.input.update(cx, |inp, cx| {
            inp.set_value("", window, cx);
        });

        let target_kind = resolved.target;
        let target_label = resolved.label.clone();
        let target_text = resolved.text.clone();
        let original_full_prompt = resolved.full_prompt.clone();
        let selection_range = resolved.selection_range.clone();
        let editing_file_rel = self.workspace.editing_file.clone();
        let active_rel = if target_kind == DrawerTarget::ActiveDoc {
            resolved.doc_rel.clone()
        } else {
            None
        };
        let is_prompt_target = matches!(
            target_kind,
            DrawerTarget::PromptSelection | DrawerTarget::PromptDraft
        ) || self.workspace.editing_file.is_some();
        let mut proofread_focus: Option<String> = None;

        // Instant zero-token local slash commands inside the AI Drawer
        if let Some((cmd, arg)) = parse_slash_command(&raw) {
            self.record_prompt_history_entry(&raw);
            match cmd.cmd {
                "/radar" => {
                    if arg.eq_ignore_ascii_case("reset") {
                        self.reset_writing_analytics(cx);
                        self.set_ai_drawer_reply(self.status_text.to_string(), cx);
                        return;
                    }
                    let banned = self
                        .workspace.dir
                        .as_deref()
                        .and_then(read_style_guide)
                        .map(|sg| parse_style_guide_banned_words(&sg))
                        .unwrap_or_default();
                    let report = analyze_prose(&target_text, &banned);
                    let mut md = report.format_markdown(&target_label);
                    if let Ok(snap) = self.store.load_writing_voice_snapshot() {
                        md.push_str(&format_voice_analytics_markdown(&snap));
                    }
                    self.set_ai_drawer_reply(md, cx);
                    self.status_text = SharedString::from(format!(
                        "Prose Radar ({target_label}): {} words • {} echoes • {} filters",
                        report.word_count,
                        report.echoes.len(),
                        report.filter_words.len()
                    ));
                    return;
                }
                "/continuity" => {
                    let Some(root) = self.workspace.dir.clone() else {
                        self.set_ai_drawer_reply(
                            "*Attach a Workspace folder (`Alt+W`) to run `/continuity`.*".to_string(),
                            cx,
                        );
                        return;
                    };
                    if arg.is_empty() {
                        self.set_ai_drawer_reply(
                            "*Usage:* `/continuity <character, place, or item>`".to_string(),
                            cx,
                        );
                        return;
                    }
                    let hits = search_manuscript_continuity(&root, &arg, 40);
                    let md = if hits.is_empty() {
                        format!("### Continuity: `{arg}`\n\n*No mentions found across the workspace.*")
                    } else {
                        let mut s = format!(
                            "### Continuity: `{arg}` ({} mentions)\n\n",
                            hits.len()
                        );
                        for h in &hits {
                            s.push_str(&format!(
                                "- **`{}`** *(L{})*: {}\n",
                                h.rel_path, h.line_no, h.snippet
                            ));
                        }
                        s
                    };
                    self.set_ai_drawer_reply(md, cx);
                    self.status_text = SharedString::from(format!(
                        "Continuity: {} mention(s) of '{arg}'",
                        hits.len()
                    ));
                    return;
                }
                "/manuscript" => {
                    let Some(root) = self.workspace.dir.clone() else {
                        self.set_ai_drawer_reply(
                            "*Attach a Workspace folder (`Alt+W`) first.*".to_string(),
                            cx,
                        );
                        return;
                    };
                    if arg.trim().eq_ignore_ascii_case("init") {
                        let md = match scaffold_manuscript_workspace(&root) {
                            Ok(created) => {
                                self.refresh_workspace_files();
                                self.open_workspace_doc("chapters/01-opening.md", Some(window), cx);
                                if created.is_empty() {
                                    "Manuscript structure already exists (`bible/`, `outline/`, `chapters/`).".to_string()
                                } else {
                                    let list = created
                                        .iter()
                                        .map(|p| format!("- `{p}`"))
                                        .collect::<Vec<_>>()
                                        .join("\n");
                                    format!("### Manuscript Workspace Initialized\n\nCreated:\n{list}")
                                }
                            }
                            Err(err) => format!("Failed to scaffold manuscript: {err}"),
                        };
                        self.set_ai_drawer_reply(md, cx);
                        return;
                    }
                    let st = analyze_manuscript(&root);
                    let mut md = format!(
                        "### Manuscript Dashboard\n\n- **Total words:** {} across {} docs\n- **Chapters:** {} ({} words) • **Bible files:** {} • **Style Guide:** {} • **Summaries:** {}\n",
                        st.total_words,
                        st.doc_count,
                        st.chapter_count,
                        st.chapter_words,
                        st.bible_files,
                        if st.has_style_guide { "yes" } else { "no" },
                        if st.has_summaries { "yes" } else { "no" }
                    );
                    if !st.chapters.is_empty() {
                        md.push_str("\n| Chapter | Words |\n| --- | ---: |\n");
                        for ch in &st.chapters {
                            md.push_str(&format!("| `{}` | {} |\n", ch.rel_path, ch.words));
                        }
                    }
                    self.set_ai_drawer_reply(md, cx);
                    return;
                }
                "/validate" => {
                    let Some(doc) = self.doc.active_structured.as_ref().cloned() else {
                        self.set_ai_drawer_reply(
                            "*Open a `.json`, `.yaml`/`.yml`, `.toml`, or `.xml` file first (`Ctrl+P`).*".to_string(),
                            cx,
                        );
                        return;
                    };
                    let md = match &doc.validation {
                        StructuredValidation::Valid {
                            nodes,
                            max_depth,
                            lines,
                        } => format!(
                            "### Valid {} ✓ (`{}`)\n\n- **Lines:** {lines}\n- **Nodes:** {nodes} • **Max depth:** {max_depth} • **{:.2} ms**",
                            doc.format.label(),
                            doc.rel_path,
                            doc.parse_ms
                        ),
                        StructuredValidation::Invalid { line, col, message } => {
                            self.jump_to_structured_line(*line, cx);
                            format!(
                                "### {} Syntax Error at L{line}:{col} (`{}`)\n\n> {message}",
                                doc.format.label(),
                                doc.rel_path
                            )
                        }
                    };
                    self.set_ai_drawer_reply(md, cx);
                    return;
                }
                "/format" => {
                    let sub = arg.trim();
                    if sub.eq_ignore_ascii_case("check") || sub.eq_ignore_ascii_case("validate") {
                        let md = if let Some(doc) = self.doc.active_structured.as_ref().cloned() {
                            match &doc.validation {
                                StructuredValidation::Valid {
                                    nodes,
                                    max_depth,
                                    lines,
                                } => format!(
                                    "### Valid {} ✓ (`{}`)\n\n- **Lines:** {lines}\n- **Nodes:** {nodes} • **Max depth:** {max_depth} • **{:.2} ms**",
                                    doc.format.label(),
                                    doc.rel_path,
                                    doc.parse_ms
                                ),
                                StructuredValidation::Invalid { line, col, message } => {
                                    self.jump_to_structured_line(*line, cx);
                                    format!(
                                        "### {} Syntax Error at L{line}:{col} (`{}`)\n\n> {message}",
                                        doc.format.label(),
                                        doc.rel_path
                                    )
                                }
                            }
                        } else {
                            "*Open a `.json`, `.yaml`/`.yml`, `.toml`, or `.xml` file first (`Ctrl+P`).*".to_string()
                        };
                        self.set_ai_drawer_reply(md, cx);
                    } else {
                        self.format_active_structured_doc(cx);
                        self.set_ai_drawer_reply(self.status_text.to_string(), cx);
                    }
                    return;
                }
                "/go" => {
                    self.navigate_to_dataspace_address(&arg, false, Some(window), cx);
                    self.set_ai_drawer_reply(self.status_text.to_string(), cx);
                    return;
                }
                "/yank" => {
                    self.ai_drawer.open = false;
                    self.navigate_to_dataspace_address(&arg, true, Some(window), cx);
                    return;
                }
                "/export" => {
                    let msg = match self.run_unified_export_command(&arg, Some(window), cx) {
                        Ok(m) | Err(m) => m,
                    };
                    self.set_ai_drawer_reply(msg, cx);
                    return;
                }
                "/chart" => {
                    self.run_chart_command(&arg, Some(window), cx);
                    self.set_ai_drawer_reply(self.status_text.to_string(), cx);
                    return;
                }
                "/filter" => {
                    self.set_table_filter_query(&arg, Some(window), cx);
                    self.set_ai_drawer_reply(self.status_text.to_string(), cx);
                    return;
                }
                "/help" | "/commands" => {
                    let filter = arg.trim();
                    self.show_slash_commands_help(
                        (!filter.is_empty()).then_some(filter),
                        window,
                        cx,
                    );
                    return;
                }
                "/guide" => {
                    let q = arg
                        .strip_prefix("--fast")
                        .or_else(|| arg.strip_prefix("-f"))
                        .unwrap_or(&arg)
                        .trim();
                    let hits = if q.is_empty() {
                        Vec::new()
                    } else {
                        self.store.search_app_guide(q, 8).unwrap_or_default()
                    };
                    let snap = self.capture_live_app_state();
                    let md = format_instant_guide_markdown(q, &hits, &snap);
                    self.set_ai_drawer_reply(md, cx);
                    self.status_text = SharedString::from(if q.is_empty() {
                        "App Guide — browse playbooks or ask /guide <question>".to_string()
                    } else {
                        format!("App Guide: {} match(es) for '{q}'", hits.len())
                    });
                    return;
                }
                "/grammar" => {
                    match parse_grammar_args(&arg) {
                        GrammarCommand::SetEnabled(on) => {
                            if self.prompt.grammar_enabled != on {
                                self.toggle_grammar(cx);
                            }
                            self.set_ai_drawer_reply(self.status_text.to_string(), cx);
                        }
                        GrammarCommand::SetMode(mode) => {
                            self.set_grammar_mode(mode, true, cx);
                            self.set_ai_drawer_reply(self.status_text.to_string(), cx);
                        }
                        GrammarCommand::SetDialect(dialect) => {
                            self.set_grammar_dialect(dialect, cx);
                            self.set_ai_drawer_reply(self.status_text.to_string(), cx);
                        }
                        GrammarCommand::IgnoreRule(rule) => {
                            self.ignore_grammar_rule(&rule, cx);
                            self.set_ai_drawer_reply(self.status_text.to_string(), cx);
                        }
                        GrammarCommand::ResetIgnored => {
                            self.reset_ignored_grammar_rules(cx);
                            self.set_ai_drawer_reply(self.status_text.to_string(), cx);
                        }
                        GrammarCommand::SetAutocorrect(on) => {
                            self.set_autocorrect(on, cx);
                            self.set_ai_drawer_reply(self.status_text.to_string(), cx);
                        }
                        GrammarCommand::ResetAnalytics => {
                            self.reset_writing_analytics(cx);
                            self.set_ai_drawer_reply(self.status_text.to_string(), cx);
                        }
                        GrammarCommand::AiProofread(focus) => {
                            proofread_focus = Some(focus);
                        }
                        GrammarCommand::CheckFile(file_opt) => {
                            let target_rel = file_opt
                                .or_else(|| self.workspace.active_doc.clone());
                            let (Some(root), Some(file_rel)) = (self.workspace.dir.as_ref(), target_rel) else {
                                self.set_ai_drawer_reply(
                                    "*Attach a Workspace folder (`Alt+W`) and open or name a file to run `/grammar doc`.*".to_string(),
                                    cx,
                                );
                                return;
                            };
                            match read_workspace_file(root, &file_rel) {
                                Ok((rel, content)) => {
                                    let issues = self.check_text_grammar_snapshot(&content);
                                    let md = format_grammar_report_markdown(
                                        &rel,
                                        self.prompt.grammar_mode,
                                        self.prompt.grammar_dialect,
                                        &issues,
                                        false,
                                    );
                                    self.set_ai_drawer_reply(md, cx);
                                    self.status_text = SharedString::from(format!(
                                        "Grammar ({rel}): {} note(s)",
                                        issues.len()
                                    ));
                                }
                                Err(err) => {
                                    self.set_ai_drawer_reply(
                                        format!("Could not read `{file_rel}`: {err}"),
                                        cx,
                                    );
                                }
                            }
                        }
                        GrammarCommand::CheckDefault => {
                            let issues = self.check_text_grammar_snapshot(&target_text);
                            let md = format_grammar_report_markdown(
                                &target_label,
                                self.prompt.grammar_mode,
                                self.prompt.grammar_dialect,
                                &issues,
                                is_prompt_target,
                            );
                            self.set_ai_drawer_reply(md, cx);
                            self.status_text = SharedString::from(format!(
                                "Grammar ({target_label}): {} note(s)",
                                issues.len()
                            ));
                        }
                    }
                    if proofread_focus.is_none() {
                        return;
                    }
                }
                "/preflight" => {
                    let report = self.run_preflight_check(false, window, cx);
                    self.set_ai_drawer_reply(report.format_markdown(), cx);
                    return;
                }
                "/proofread" => {
                    proofread_focus = Some(arg.clone());
                }
                "/history" => {
                    if arg.trim().eq_ignore_ascii_case("undo") {
                        self.undo_last_doc_edit(Some(window), cx);
                    } else {
                        self.open_doc_history(Some(window), cx);
                    }
                    self.set_ai_drawer_reply(self.status_text.to_string(), cx);
                    return;
                }
                "/undo-edit" => {
                    self.undo_last_doc_edit(Some(window), cx);
                    self.set_ai_drawer_reply(self.status_text.to_string(), cx);
                    return;
                }
                "/scaffold" => {
                    let Some(root) = self.workspace.dir.clone() else {
                        self.set_ai_drawer_reply(
                            "*Attach a Workspace folder (`Alt+W`) first.*".to_string(),
                            cx,
                        );
                        return;
                    };
                    let Some(kind) = ProjectScaffoldKind::parse(&arg) else {
                        self.set_ai_drawer_reply(
                            "Usage: `/scaffold story` • `/scaffold business` • `/scaffold novel`".to_string(),
                            cx,
                        );
                        return;
                    };
                    match scaffold_project_workspace(&root, kind) {
                        Ok(created) => {
                            self.refresh_workspace_files();
                            self.open_workspace_doc(kind.default_open_file(), None, cx);
                            self.refresh_predictive_sources();
                            let md = if created.is_empty() {
                                format!("{} scaffold files already exist in workspace.", kind.label())
                            } else {
                                let list = created
                                    .iter()
                                    .map(|p| format!("- `{p}`"))
                                    .collect::<Vec<_>>()
                                    .join("\n");
                                format!("### {} Initialized\n\nCreated:\n{list}", kind.label())
                            };
                            self.set_ai_drawer_reply(md, cx);
                            self.status_text = SharedString::from(format!(
                                "Scaffolded {} ({} file(s))",
                                kind.label(),
                                created.len()
                            ));
                        }
                        Err(err) => {
                            self.set_ai_drawer_reply(format!("Scaffold failed: {err}"), cx);
                        }
                    }
                    return;
                }
                "/summarize" => {
                    self.ai_drawer.open = false;
                    self.summarize_active_chapter(cx);
                    return;
                }
                _ => {}
            }
        }

        let model = self.llm.selected_model.trim().to_string();
        if model.is_empty() {
            self.set_ai_drawer_reply(
                "*Select a model (`Alt+M`) first to run Smart commands.*".to_string(),
                cx,
            );
            return;
        }

        let targeting_prompt_buffer = matches!(
            target_kind,
            DrawerTarget::PromptSelection | DrawerTarget::PromptDraft
        );
        let selected_excerpt: Option<String> = if target_kind == DrawerTarget::PromptSelection {
            Some(target_text.clone())
        } else {
            None
        };

        let active_is_specialized = active_rel.as_deref().is_some_and(|r| {
            let p = std::path::Path::new(r);
            is_structured_path(p) || is_table_path(p) || is_readonly_doc_path(p)
        });

        let active_doc_text: Option<String> = if !target_text.trim().is_empty() {
            Some(target_text.clone())
        } else {
            None
        };

        let mut proofread_sys: Option<String> = None;
        let (is_write_cmd, user_instruction) = if let Some(focus) = proofread_focus {
            if target_text.trim().is_empty() {
                self.set_ai_drawer_reply(
                    "*Nothing to proofread yet — write a few lines in the prompt or open a document first.*"
                        .to_string(),
                    cx,
                );
                self.status_text = SharedString::from("Proofread: empty draft");
                cx.notify();
                return;
            }
            let issues = self.check_text_grammar_snapshot(&target_text);
            proofread_sys = Some(build_proofread_system_prompt(
                &focus,
                self.prompt.grammar_dialect,
                &issues,
            ));
            let can_propose = targeting_prompt_buffer
                || (self.workspace.dir.is_some()
                    && active_rel.is_some()
                    && !active_is_specialized);
            let instr = if let Some(ref excerpt) = selected_excerpt {
                format!(
                    "Please proofread only the highlighted passage gently while preserving my voice. Give 2–5 brief observations of only the actual edits you make, then return the complete polished passage:\n\n{excerpt}"
                )
            } else if let Some(ref rel) = active_rel {
                format!(
                    "Please proofread `{rel}` gently while preserving my voice. Give 2–5 brief observations of only the actual edits you make, then return the complete polished file."
                )
            } else {
                "Please proofread my current draft gently while preserving my voice. Give 2–5 brief observations of only the actual edits you make, then return the complete polished draft."
                    .to_string()
            };
            (can_propose, instr)
        } else if let Some((cmd, arg)) = parse_slash_command(&raw)
            && matches!(cmd.cmd, "/write-file" | "/write")
        {
            (true, arg)
        } else {
            let low = raw.to_ascii_lowercase();
            let wants_edit = if targeting_prompt_buffer {
                !target_text.trim().is_empty()
                    && is_prompt_rewrite_intent(&raw, target_kind)
            } else {
                self.workspace.dir.is_some()
                    && active_rel.is_some()
                    && (detect_workspace_write_intent(&raw, true, active_rel.as_deref())
                        || low.starts_with("edit ")
                        || low.starts_with("rewrite ")
                        || low.starts_with("revise ")
                        || low.starts_with("tighten ")
                        || low.starts_with("polish ")
                        || low.starts_with("expand ")
                        || low.starts_with("fix ")
                        || low.starts_with("update ")
                        || low.starts_with("add ")
                        || low.starts_with("change ")
                        || low.starts_with("set ")
                        || low.contains("this chapter")
                        || low.contains("this scene")
                        || low.contains("the document"))
            };
            (wants_edit, raw.clone())
        };

        let mut msgs = Vec::new();

        // 1. KV-cache-ordered Context Pack when inside a structured manuscript workspace
        let mut sys_parts = Vec::new();
        if targeting_prompt_buffer {
            if !original_full_prompt.trim().is_empty() {
                sys_parts.push(format!(
                    "You are an expert writing & editing partner inside Jinrai. The user's current prompt draft is below:\n\n```markdown\n{original_full_prompt}\n```"
                ));
            }
        } else if let Some(ref root) = self.workspace.dir {
            if is_manuscript_workspace(root) {
                let effective_ctx = self
                    .llm.ctx_override
                    .or(self.llm.running_model_ctx)
                    .unwrap_or(DEFAULT_OLLAMA_CTX) as usize;
                if let Some(pack) = build_manuscript_context_pack(
                    root,
                    active_rel.as_deref(),
                    active_doc_text.as_deref().unwrap_or(""),
                    &user_instruction,
                    effective_ctx,
                ) {
                    if !pack.stable_prefix.is_empty() {
                        msgs.push(ChatMessage::text("system", pack.stable_prefix));
                    }
                    if !pack.scene_context.is_empty() {
                        msgs.push(ChatMessage::text("system", pack.scene_context));
                    }
                }
            } else if let Some(ref rel) = active_rel {
                let files = list_workspace_files(root, 40).unwrap_or_default();
                if is_table_path(std::path::Path::new(rel))
                    && let Some(wb) = self
                        .doc.active_table
                        .as_ref()
                        .filter(|w| w.rel_path == *rel)
                        .cloned()
                        .or_else(|| {
                            resolve_workspace_path(root, rel, true)
                                .ok()
                                .and_then(|(p, r)| load_workbook_file(&p, &r, None).ok())
                        })
                {
                    let mut tbl_ctx = build_table_context_for_llm(
                        &wb,
                        self.doc.active_table_sheet,
                        &raw_cmd,
                        60,
                        is_write_cmd,
                    );
                    if let Some(te) = self.doc.active_table_editor.as_ref()
                        && te.rel_path == *rel
                        && let Some(sh) = wb.sheets.get(te.sheet_idx)
                    {
                        tbl_ctx.push_str(&format!(
                            "\nActive Prompt Table Editor cell: `{}` = `{}` (live unsaved grid state included above).\n",
                            te.coord_label(sh),
                            sh.raw_cell_text(te.active_row, te.active_col)
                        ));
                    }
                    sys_parts.push(tbl_ctx);
                } else if is_structured_path(std::path::Path::new(rel))
                    && let Some(doc) = self
                        .doc.active_structured
                        .as_ref()
                        .filter(|d| d.rel_path == *rel)
                        .cloned()
                        .or_else(|| {
                            let fmt = StructuredFormat::from_path(std::path::Path::new(rel))?;
                            let (_, raw) = read_workspace_file(root, rel).ok()?;
                            Some(analyze_structured_doc(rel, &raw, fmt))
                        })
                {
                    let sel_node = self
                        .doc.active_structured
                        .as_ref()
                        .filter(|d| d.rel_path == *rel)
                        .and_then(|_| self.doc.active_structured_node);
                    let struct_ctx =
                        build_structured_context_for_llm(&doc, &raw_cmd, sel_node, is_write_cmd);
                    sys_parts.push(struct_ctx);
                } else if is_pdf_path(std::path::Path::new(rel))
                    && let Some(pdf) = self
                        .doc.active_pdf
                        .as_ref()
                        .filter(|p| p.rel_path == *rel)
                        .cloned()
                        .or_else(|| {
                            resolve_workspace_path(root, rel, true)
                                .ok()
                                .and_then(|(p, r)| load_pdf_file(&p, &r).ok())
                        })
                {
                    let page_idx = if self.doc.active_pdf.as_ref().is_some_and(|p| p.rel_path == *rel) {
                        self.doc.active_pdf_page
                    } else {
                        0
                    };
                    sys_parts.push(build_pdf_context_for_llm(&pdf, &raw_cmd, page_idx));
                } else if is_html_path(std::path::Path::new(rel))
                    && let Some(html) = self
                        .doc.active_html
                        .as_ref()
                        .filter(|h| h.rel_path == *rel)
                        .cloned()
                        .or_else(|| {
                            resolve_workspace_path(root, rel, true)
                                .ok()
                                .and_then(|(p, r)| load_html_file(&p, &r).ok())
                        })
                {
                    let sec_idx = self
                        .doc.active_html
                        .as_ref()
                        .filter(|h| h.rel_path == *rel)
                        .and_then(|_| self.doc.active_html_section);
                    sys_parts.push(build_html_context_for_llm(&html, &raw_cmd, sec_idx));
                } else if is_word_doc_path(std::path::Path::new(rel))
                    && let Some(word) = self
                        .doc.active_word
                        .as_ref()
                        .filter(|w| w.rel_path == *rel)
                        .cloned()
                        .or_else(|| {
                            resolve_workspace_path(root, rel, true)
                                .ok()
                                .and_then(|(p, r)| load_word_doc_file(&p, &r).ok())
                        })
                {
                    let sec_idx = self
                        .doc.active_word
                        .as_ref()
                        .filter(|w| w.rel_path == *rel)
                        .and_then(|_| self.doc.active_word_section);
                    sys_parts.push(build_word_doc_context_for_llm(&word, &raw_cmd, sec_idx));
                } else if is_deck_path(std::path::Path::new(rel))
                    && let Some(deck) = self
                        .doc.active_deck
                        .as_ref()
                        .filter(|d| d.rel_path == *rel)
                        .cloned()
                        .or_else(|| {
                            resolve_workspace_path(root, rel, true)
                                .ok()
                                .and_then(|(p, r)| load_deck_file(&p, &r).ok())
                        })
                {
                    let slide_idx = if self.doc.active_deck.as_ref().is_some_and(|d| d.rel_path == *rel)
                    {
                        self.doc.active_deck_slide
                    } else {
                        0
                    };
                    sys_parts.push(build_deck_context_for_llm(&deck, &raw_cmd, slide_idx));
                } else {
                    let ws_sys = build_workspace_system_prompt(
                        Some(root),
                        Some(rel.as_str()),
                        active_doc_text.as_deref(),
                        &files,
                        is_write_cmd,
                    );
                    if !ws_sys.is_empty() {
                        sys_parts.push(ws_sys);
                    }
                }
            }
        } else if let Some(ref draft) = active_doc_text {
            sys_parts.push(format!(
                "You are an expert writing & editing partner inside Jinrai's Focus Mode. The user's current draft is below:\n\n```markdown\n{draft}\n```"
            ));
        }

        if let Some(p_sys) = proofread_sys {
            sys_parts.push(p_sys);
        }
        if is_write_cmd && target_kind == DrawerTarget::PromptSelection {
            sys_parts.push(
                "The user wants to revise ONLY the highlighted passage. Do NOT claim you already edited it directly. To propose a revision that Jinrai can diff and apply cleanly, include ONLY the revised passage inside a fenced block formatted EXACTLY like:\n````jinrai-file path=\"selection.md\"\n<revised passage only>\n````\nOnly list changes in your commentary that actually appear inside that block."
                    .to_string(),
            );
        } else if is_write_cmd && target_kind == DrawerTarget::PromptDraft {
            sys_parts.push(
                "The user wants to revise their current prompt draft. Do NOT claim you already edited it directly. To propose a revision that Jinrai can diff and apply cleanly, include the COMPLETE updated draft inside a fenced block formatted EXACTLY like:\n````jinrai-file path=\"draft.md\"\n<full updated draft content>\n````\nOnly list changes in your commentary that actually appear inside that block."
                    .to_string(),
            );
        } else if is_write_cmd && !active_is_specialized && let Some(ref rel) = active_rel {
            sys_parts.push(format!(
                "The user wants to revise `{rel}`. Do NOT claim you already edited or saved the file directly. To propose an actual file update that Jinrai can diff and apply, include the COMPLETE updated file inside a fenced block formatted EXACTLY like:\n````jinrai-file path=\"{rel}\"\n<full updated file content>\n````\nOnly list changes in your commentary that actually appear inside that block."
            ));
        } else if !is_write_cmd {
            sys_parts.push(
                "Respond concisely and directly in clean Markdown so the user can read or insert your reply at cursor without losing writing flow. Never claim you edited or saved a file directly."
                    .to_string(),
            );
        }

        // If the user has text highlighted in Zen Mode, include the selected excerpt explicitly so
        // requests like "reword this" or "tighten selection" act directly on what's highlighted!
        if let Some(ref excerpt) = selected_excerpt {
            sys_parts.push(format!(
                "The user currently has the following passage selected in their draft:\n\n> {}",
                excerpt.replace('\n', "\n> ")
            ));
        }

        // In Zen Mode, inject any pinned read-only Reference Documents distinctly from the Working Document.
        if let Some(ref_ctx) = self.build_zen_reference_ai_context(active_rel.as_deref()) {
            sys_parts.push(ref_ctx);
        }

        msgs.push(ChatMessage::text("system", sys_parts.join("\n\n")));
        // Preserve multi-turn context in Zen Mode's docked Companion conversation!
        if self.layout.zen_mode {
            for (prev_q, prev_a) in self.ai_drawer.history.iter().rev().take(6).rev() {
                msgs.push(ChatMessage::text("user", prev_q.clone()));
                msgs.push(ChatMessage::text("assistant", prev_a.clone()));
            }
            self.ai_drawer.pending_prompt = Some(raw.clone());
        } else {
            self.ai_drawer.pending_prompt = None;
        }
        msgs.push(ChatMessage::text("user", user_instruction));

        let prov = self.active_llm_provider();
        let api_key = self.active_llm_api_key(&prov);
        let global_online = self.config.providers.global_online;
        if let Err(err) = enforce_global_online_gate(&prov.base_url, global_online, &prov.name) {
            self.set_ai_drawer_reply(format!("*Blocked:* {err}"), cx);
            self.status_text = SharedString::from(err.to_string());
            cx.notify();
            return;
        }
        let drawer_opts = self.effective_chat_options(&prov);
        let drawer_caps = self.active_provider_capabilities();
        let think_opt = if drawer_caps.supports_thinking {
            Some(self.llm.thinking_enabled)
        } else {
            None
        };
        let rt = self.rt.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.ai_drawer.cancel = Some(cancel.clone());
        self.ai_drawer.busy = true;
        self.set_ai_drawer_reply("*Thinking…*".to_string(), cx);
        self.status_text = SharedString::from(format!("Companion ({model}) streaming…"));

        let (tx, mut rx) = mpsc::unbounded_channel::<StreamDelta>();
        let cancel_bg = cancel.clone();
        rt.spawn(async move {
            stream_provider_chat(
                &prov,
                api_key.as_deref(),
                global_online,
                model,
                msgs,
                think_opt,
                drawer_opts,
                cancel_bg,
                tx,
            )
            .await;
        });

        cx.spawn_in(window, async move |this, cx| {
            let mut acc = String::new();
            let mut err_msg: Option<String> = None;
            let mut cancelled = false;
            let mut last_tick = std::time::Instant::now();
            while let Some(delta) = rx.recv().await {
                match delta {
                    StreamDelta::Content(s) => {
                        acc.push_str(&s);
                        if last_tick.elapsed() >= Duration::from_millis(60) {
                            last_tick = std::time::Instant::now();
                            let snap = normalize_lexicon_ai_markdown(&acc);
                            if !snap.is_empty() {
                                let _ = this.update_in(cx, |app, _window, cx| {
                                    app.set_ai_drawer_reply(snap, cx);
                                });
                            }
                        }
                    }
                    StreamDelta::Thinking(_) => {}
                    StreamDelta::Error(e) => {
                        err_msg = Some(e);
                        break;
                    }
                    StreamDelta::Cancelled => {
                        cancelled = true;
                        break;
                    }
                    StreamDelta::Done { .. } => break,
                }
            }
            let _ = this.update_in(cx, |app, window, cx| {
                app.ai_drawer.busy = false;
                app.ai_drawer.cancel = None;
                if let Some(err) = err_msg {
                    app.commit_ai_drawer_turn(format!("**Error:** {err}"), cx);
                    app.status_text = SharedString::from(format!("Companion error: {err}"));
                } else if cancelled {
                    let norm = normalize_assistant_output(&acc, "");
                    if norm.content.trim().is_empty() {
                        app.commit_ai_drawer_turn("*Cancelled.*".to_string(), cx);
                    } else {
                        app.commit_ai_drawer_turn(norm.content, cx);
                    }
                    app.status_text = SharedString::from("Companion cancelled");
                } else if targeting_prompt_buffer {
                    let norm = normalize_assistant_output(&acc, "");
                    let final_text = norm.content;
                    let virtual_path = if target_kind == DrawerTarget::PromptSelection {
                        "selection.md"
                    } else {
                        "draft.md"
                    };
                    let proposals = extract_file_proposals_with_fallback(
                        &final_text,
                        Some(virtual_path),
                        is_write_cmd || app.layout.zen_mode,
                    );
                    if let Some(prop) = proposals.first() {
                        // Match the original target's trailing-newline convention so fenced
                        // code-block newlines never inject stray line breaks into prompts or
                        // mid-paragraph selections.
                        let mut revised_content = prop.new_content.clone();
                        if !target_text.ends_with('\n') {
                            while revised_content.ends_with('\n') {
                                revised_content.pop();
                            }
                        }
                        let notes = strip_file_proposal_blocks(
                            &final_text,
                            Some(virtual_path),
                            true,
                        );
                        let join_notes = |footer: String| {
                            if notes.is_empty() {
                                footer
                            } else {
                                format!("{notes}\n\n---\n{footer}")
                            }
                        };
                        if app.layout.zen_mode {
                            let reconstructed = if let Some(ref range) = selection_range {
                                let start = clamp_char_boundary(&original_full_prompt, range.start);
                                let end = clamp_char_boundary(&original_full_prompt, range.end).max(start);
                                let mut s = String::with_capacity(
                                    original_full_prompt.len() + revised_content.len(),
                                );
                                s.push_str(&original_full_prompt[..start]);
                                s.push_str(&revised_content);
                                s.push_str(&original_full_prompt[end..]);
                                s
                            } else {
                                revised_content.clone()
                            };
                            let rel_opt = if app.workspace.dir.is_some() {
                                editing_file_rel.clone()
                            } else {
                                None
                            };
                            let count = app.enter_zen_redline(rel_opt, &reconstructed, window, cx);
                            let msg = if count == 0 {
                                join_notes(
                                    "*No changes were applied — the returned text matched your current draft verbatim (0 lines changed).*"
                                        .to_string(),
                                )
                            } else {
                                join_notes(format!(
                                    "✓ **{count} inline suggestion(s) ready on your draft** — `F8`/`↓` step · `Enter`/`Alt+Y` accept · `Alt+N` reject · `Alt+Shift+Y` accept all · `Esc` return to writing (`Ctrl+S` to save)."
                                ))
                            };
                            app.commit_ai_drawer_turn(msg, cx);
                        } else {
                            let outcome = app.propose_prompt_draft_diff(
                                selection_range.clone(),
                                original_full_prompt.clone(),
                                revised_content,
                                if notes.is_empty() {
                                    None
                                } else {
                                    Some(notes.clone())
                                },
                                Some(window),
                                cx,
                            );
                            match outcome {
                                WsWriteOutcome::QueuedForApproval {
                                    primary_rel,
                                    added,
                                    removed,
                                    ..
                                } => {
                                    let msg = join_notes(format!(
                                        "✓ **Proposed revision ready for {primary_rel} (+{added} / -{removed})** — review the diff in the Document panel and press **Alt+Y** to apply or **Alt+N** to reject."
                                    ));
                                    app.commit_ai_drawer_turn(msg, cx);
                                    app.ai_drawer.open = false;
                                    app.ai_drawer.slash_matches.clear();
                                    app.focus_after_overlay(window, cx);
                                }
                                WsWriteOutcome::NoChanges { rel_path } => {
                                    app.commit_ai_drawer_turn(
                                        join_notes(format!(
                                            "*No changes were applied to {rel_path} — the returned text matched verbatim (0 lines changed).*"
                                        )),
                                        cx,
                                    );
                                }
                                _ => {
                                    app.commit_ai_drawer_turn(final_text, cx);
                                }
                            }
                        }
                    } else if final_text.is_empty() {
                        app.commit_ai_drawer_turn("*(empty response)*".to_string(), cx);
                    } else if is_write_cmd {
                        app.commit_ai_drawer_turn(
                            format!(
                                "{final_text}\n\n---\n⚠ **No prompt revision was queued** — the AI returned commentary without a revised block. Use **Insert**, **Replace**, or **Copy** below."
                            ),
                            cx,
                        );
                        app.status_text = SharedString::from(
                            "AI replied with commentary only — no prompt changes applied",
                        );
                    } else {
                        let reply_for_actions = final_text.clone();
                        app.commit_ai_drawer_turn(final_text, cx);
                        app.apply_validated_llm_actions_from_reply(
                            &reply_for_actions,
                            Some(window),
                            cx,
                        );
                        app.status_text = SharedString::from("Companion ready — Insert, Replace, or Copy");
                    }
                } else {
                    let norm = normalize_assistant_output(&acc, "");
                    let final_text = norm.content;
                    let fallback_doc = active_rel.as_deref();
                    let table_patches = extract_table_patches(&final_text, fallback_doc);
                    let structured_splices = extract_structured_splices(&final_text, fallback_doc);
                    let mut proposals = if is_write_cmd {
                        extract_file_proposals_with_fallback(&final_text, fallback_doc, true)
                    } else if app.layout.zen_mode && fallback_doc.is_none() {
                        // Scratchpad proofread/tighten in Zen Mode: accept a polished markdown block
                        extract_file_proposals_with_fallback(&final_text, Some("draft.md"), true)
                    } else {
                        extract_file_proposals(&final_text, fallback_doc)
                    };
                    proposals.retain(|p| {
                        !is_binary_workspace_path(std::path::Path::new(&p.rel_path))
                    });
                    let structured_or_table_edits = table_patches.len() + structured_splices.len();
                    let total_edits = structured_or_table_edits + proposals.len();

                    // In Zen Mode (Approval mode, or scratchpad with no workspace), route single-draft
                    // prose revisions into our calm In-Place Editorial Redline Sheet (strikethrough +
                    // inline replacement) instead of jarring coder unified diffs!
                    let zen_in_place_prose = app.layout.zen_mode
                        && structured_or_table_edits == 0
                        && proposals.len() == 1
                        && (app.workspace.dir.is_none()
                            || (app.workspace.mode == WorkspaceMode::Approval
                                && app.workspace.editing_file.as_deref()
                                    == Some(proposals[0].rel_path.as_str())
                                && app.workspace.editing_snippet.is_none()
                                && !is_structured_path(std::path::Path::new(&proposals[0].rel_path))
                                && !is_table_path(std::path::Path::new(&proposals[0].rel_path))
                                && !is_readonly_doc_path(std::path::Path::new(&proposals[0].rel_path))));

                    if zen_in_place_prose {
                        let prop = &proposals[0];
                        let rel_opt = if app.workspace.dir.is_some() {
                            Some(prop.rel_path.clone())
                        } else {
                            None
                        };
                        let notes = strip_file_proposal_blocks(
                            &final_text,
                            fallback_doc.or(Some("draft.md")),
                            true,
                        );
                        let join_notes = |footer: String| {
                            if notes.is_empty() {
                                footer
                            } else {
                                format!("{notes}\n\n---\n{footer}")
                            }
                        };
                        let count = app.enter_zen_redline(rel_opt, &prop.new_content, window, cx);
                        let msg = if count == 0 {
                            let tgt = fallback_doc
                                .map(|r| format!("`{r}`"))
                                .unwrap_or_else(|| "your current draft".to_string());
                            join_notes(format!(
                                "*No changes were applied to {tgt} — the returned text matched your current draft verbatim (0 lines changed).*"
                            ))
                        } else {
                            join_notes(format!(
                                "✓ **{count} inline suggestion(s) ready on your draft** — `F8`/`↓` step · `Enter`/`Alt+Y` accept · `Alt+N` reject · `Alt+Shift+Y` accept all · `Esc` return to writing (`Ctrl+S` to save)."
                            ))
                        };
                        app.commit_ai_drawer_turn(msg, cx);
                    } else if total_edits > 0 {
                        if !table_patches.is_empty() {
                            let _ = app.propose_or_apply_table_patches(table_patches, cx);
                        }
                        if !structured_splices.is_empty() {
                            let _ = app.propose_or_apply_structured_splices(structured_splices, cx);
                        }
                        let ws_outcome = if !proposals.is_empty() {
                            Some(app.propose_or_apply_ws_writes_in_window(
                                proposals,
                                Some(window),
                                cx,
                            ))
                        } else {
                            None
                        };
                        let notes = strip_file_proposal_blocks(
                            &final_text,
                            fallback_doc,
                            is_write_cmd,
                        );
                        let join_notes = |footer: String| {
                            if notes.is_empty() {
                                footer
                            } else {
                                format!("{notes}\n\n---\n{footer}")
                            }
                        };
                        let msg = match ws_outcome {
                            Some(WsWriteOutcome::QueuedForApproval {
                                count,
                                primary_rel,
                                added,
                                removed,
                            }) => {
                                let total_q = count + structured_or_table_edits;
                                if total_q == 1 {
                                    join_notes(format!(
                                        "✓ **Proposed edit ready for `{primary_rel}` (+{added} / -{removed})** — review the diff and press **Alt+Y** to apply or **Alt+N** to reject."
                                    ))
                                } else {
                                    join_notes(format!(
                                        "✓ **Proposed {total_q} file edits** — review diffs and press **Alt+Y** to approve each, **Alt+Shift+Y** for all, or **Alt+N** to reject."
                                    ))
                                }
                            }
                            Some(WsWriteOutcome::AppliedYolo { files }) => {
                                let list = files
                                    .iter()
                                    .map(|(r, a, rm)| format!("`{r}` (+{a} / -{rm})"))
                                    .collect::<Vec<_>>()
                                    .join(", ");
                                join_notes(format!(
                                    "✓ **Applied in YOLO mode:** {list} — updated in editor and on disk."
                                ))
                            }
                            Some(WsWriteOutcome::NoChanges { rel_path }) => {
                                let tgt = if rel_path.is_empty() {
                                    "your current draft".to_string()
                                } else {
                                    format!("`{rel_path}`")
                                };
                                join_notes(format!(
                                    "*No changes were applied to {tgt} — the returned text matched your current draft verbatim (0 lines changed).*"
                                ))
                            }
                            Some(WsWriteOutcome::NoWorkspace) => {
                                format!(
                                    "{final_text}\n\n---\n*No workspace file is attached — nothing was modified automatically. Use **Insert**, **Replace selection**, or **Copy** below to apply.*"
                                )
                            }
                            Some(WsWriteOutcome::Blocked(err)) => {
                                join_notes(format!("⚠ **Could not modify file:** {err}"))
                            }
                            None => {
                                if structured_or_table_edits == 1 {
                                    join_notes(
                                        "✓ **Proposed structured/table edit ready** — review the diff and press **Alt+Y** to apply or **Alt+N** to reject."
                                            .to_string(),
                                    )
                                } else {
                                    join_notes(format!(
                                        "✓ **Proposed {structured_or_table_edits} structured/table edits ready** — press **Alt+Y** to approve each, **Alt+Shift+Y** for all, or **Alt+N** to reject."
                                    ))
                                }
                            }
                        };
                        app.commit_ai_drawer_turn(msg, cx);
                    } else if final_text.is_empty() {
                        app.commit_ai_drawer_turn("*(empty response)*".to_string(), cx);
                    } else if is_write_cmd {
                        app.commit_ai_drawer_turn(
                            format!(
                                "{final_text}\n\n---\n⚠ **No document changes were queued or applied** — the AI returned commentary without a file revision block. Use **Insert**, **Replace**, or **Copy** below, or run `/write <change>`."
                            ),
                            cx,
                        );
                        app.status_text = SharedString::from(
                            "AI replied with commentary only — no file changes applied",
                        );
                    } else {
                        let reply_for_actions = final_text.clone();
                        app.commit_ai_drawer_turn(final_text, cx);
                        app.apply_validated_llm_actions_from_reply(
                            &reply_for_actions,
                            Some(window),
                            cx,
                        );
                        app.status_text = SharedString::from("Companion ready — Insert, Replace, or Copy");
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }


    pub(crate) fn submit_ai_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.ai_drawer.input.read(cx).value().to_string();
        self.run_ai_drawer_command(raw, window, cx);
    }

    // ── Phase 1.4B: Experimental Ctrl+K Command Palette & Unified Hairline Action Row ─────────

    /// Snapshots a stable anchor just below the active cursor line (using live font `line_h`,
    /// never hardcoded pixel assumptions) so the popover and its input never jump as results grow
    /// or shrink. Flips cleanly above the active line with bottom-pinned input only when the cursor
    /// is too close to the bottom edge of the viewport to fit below.
    fn snapshot_command_palette_anchor(
        &self,
        window: &Window,
        cx: &App,
    ) -> (Point<Pixels>, f32, bool) {
        let vp_h: f32 = window.viewport_size().height.into();
        let ed = self.prompt.input.read(cx);
        let (cb, line_h_px) = if let Some((cb, lh)) = ed
            .prepaint_caret_geometry()
            .map(|g| (g.cursor_bounds(), g.line_height()))
            .or_else(|| ed.cursor_layout())
        {
            let lh_f: f32 = lh.into();
            (cb, lh_f.max(16.0))
        } else {
            let ib = ed.input_bounds();
            let lh_f = (self.config.ui.prompt_font_size * 1.45).max(18.0);
            (
                Bounds::new(
                    point(ib.origin.x + px(8.0), ib.origin.y + px(4.0)),
                    size(px(2.0), px(lh_f)),
                ),
                lh_f,
            )
        };
        let top_y: f32 = cb.origin.y.into();
        let bottom_y = top_y + line_h_px + 2.0;
        let margin = (line_h_px * 0.4).max(6.0);
        let remaining_below = (vp_h - bottom_y - margin).max(0.0);
        // Prefer opening just below the active cursor line whenever at least ~6 lines fit below.
        if remaining_below >= line_h_px * 6.0 {
            let max_body_h = (remaining_below - line_h_px * 3.0)
                .clamp(line_h_px * 3.0, line_h_px * 14.0);
            (point(cb.origin.x, px(bottom_y)), max_body_h, true)
        } else {
            let anchor_y = (top_y - 2.0).max(margin);
            let max_body_h = (anchor_y - line_h_px * 3.5)
                .clamp(line_h_px * 3.5, line_h_px * 14.0);
            (point(cb.origin.x, px(anchor_y)), max_body_h, false)
        }
    }

    pub(crate) fn open_command_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_command_palette_with_slash(false, window, cx);
    }

    pub(crate) fn open_command_palette_with_slash(
        &mut self,
        opened_by_slash: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.prompt.history_popup_open = false;
        self.prompt.predictive_popup_open = false;
        self.prompt.predictive_items.clear();
        self.prompt.slash_matches.clear();
        if let Some(ref mut act) = self.prompt.armed_action {
            act.dropdown_open = false;
            act.focused_slot = None;
        }
        if !self.prompt.command_palette_open || self.prompt.command_palette_anchor.is_none() {
            self.prompt.command_palette_anchor =
                Some(self.snapshot_command_palette_anchor(window, cx));
        }
        self.prompt.command_palette_open = true;
        self.prompt.command_palette_browse_all = false;
        self.prompt.command_palette_opened_by_slash = opened_by_slash;
        self.prompt.command_palette_in_params = false;
        self.prompt.command_palette_idx = 0;
        self.prompt.command_palette_matches.clear();
        self.prompt.command_palette_input.update(cx, |inp, cx| {
            inp.set_value("", window, cx);
            inp.focus(window, cx);
        });
        self.prompt.command_palette_scroll.scroll_to_item(0);
        cx.notify();
    }

    pub(crate) fn close_command_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.prompt.command_palette_open {
            return;
        }
        let insert_literal_slash = self.prompt.command_palette_opened_by_slash
            && self
                .prompt
                .command_palette_input
                .read(cx)
                .value()
                .is_empty();
        self.prompt.command_palette_open = false;
        self.prompt.command_palette_browse_all = false;
        self.prompt.command_palette_opened_by_slash = false;
        self.prompt.command_palette_in_params = false;
        self.prompt.command_palette_anchor = None;
        self.prompt.command_palette_matches.clear();
        self.prompt.command_palette_idx = 0;
        if let Some(ref mut act) = self.prompt.armed_action {
            act.dropdown_open = false;
            act.focused_slot = None;
        }
        self.prompt.input.update(cx, |ed, cx| {
            if insert_literal_slash {
                let cur_val = ed.value().to_string();
                let pos = clamp_char_boundary(&cur_val, ed.cursor());
                let mut next = String::with_capacity(cur_val.len() + 1);
                next.push_str(&cur_val[..pos]);
                next.push('/');
                next.push_str(&cur_val[pos..]);
                let new_cur = pos + 1;
                ed.set_value(next, window, cx);
                ed.set_selections(vec![(new_cur..new_cur, false)], cx);
            }
            ed.focus(window, cx);
        });
        cx.notify();
    }

    pub(crate) fn is_workspace_only_command(cmd: &str) -> bool {
        matches!(
            cmd,
            "/edit-file"
                | "/edit"
                | "/open-file"
                | "/open"
                | "/go"
                | "/save-file"
                | "/save"
                | "/write-file"
                | "/write"
                | "/new-file"
                | "/new"
                | "/scaffold"
                | "/yank"
                | "/pin"
                | "/unpin"
                | "/format"
                | "/table"
                | "/chart"
                | "/filter"
                | "/history"
                | "/export"
                | "/undo-edit"
                | "/validate"
                | "/continuity"
                | "/summarize"
                | "/radar"
                | "/read"
        )
    }

    /// Handles typing in the unified `/ [search]` input:
    /// - Strips redundant leading `/` (since `/` is already pinned to the left of the box).
    /// - Auto-completes hyphens visibly when the user hits Space after a hyphenated command
    ///   prefix (e.g. `create ` -> `create-`, `edit ` -> `edit-`, `pose ` -> `pose-`) without
    ///   breaking multi-word description searches like `web search`.
    pub(crate) fn on_command_palette_input_changed(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let raw = self.prompt.command_palette_input.read(cx).value().to_string();
        if let Some(stripped) = raw.strip_prefix('/') {
            let next = stripped.to_string();
            let end = next.len();
            self.prompt.command_palette_input.update(cx, |inp, cx| {
                inp.set_value(next, window, cx);
                inp.set_selections(vec![(end..end, false)], cx);
            });
            return;
        }
        if raw.ends_with(' ') && !raw.trim().is_empty() {
            let stem = raw.trim_end_matches(' ').to_ascii_lowercase();
            let hyphen_prefix = format!("/{stem}-");
            if SLASH_COMMANDS
                .iter()
                .any(|s| s.cmd.starts_with(&hyphen_prefix))
            {
                let next = format!("{stem}-");
                let end = next.len();
                self.prompt.command_palette_input.update(cx, |inp, cx| {
                    inp.set_value(next, window, cx);
                    inp.set_selections(vec![(end..end, false)], cx);
                });
                return;
            }
        }
        self.recompute_command_palette_matches(cx);
    }

    pub(crate) fn recompute_command_palette_matches(&mut self, cx: &mut Context<Self>) {
        let q = self
            .prompt
            .command_palette_input
            .read(cx)
            .value()
            .trim()
            .trim_start_matches('/')
            .to_ascii_lowercase();
        if q.is_empty() && !self.prompt.command_palette_browse_all {
            self.prompt.command_palette_matches.clear();
            self.prompt.command_palette_idx = 0;
            cx.notify();
            return;
        }
        let q_hyphen = q.replace(' ', "-");
        let q_flat = q_hyphen.replace('-', "");
        // Pure deterministic sort: exact match (0) -> prefix (1) -> substring (2) -> category (3)
        // -> description (4) -> fuzzy (5), strictly flat alphabetical A -> Z by `/cmd` within each tier.
        let mut scored: Vec<(u8, &'static str, &'static SlashCommandSpec)> = SLASH_COMMANDS
            .iter()
            .filter_map(|spec| {
                if q.is_empty() {
                    return Some((0, spec.cmd, spec));
                }
                let bare = spec.cmd.trim_start_matches('/');
                let bare_flat = bare.replace('-', "");
                let bare_space = bare.replace('-', " ");
                let cat = spec.category.to_ascii_lowercase();
                let desc = spec.description.to_ascii_lowercase();
                let rank = if bare == q_hyphen || bare == q || bare_flat == q_flat {
                    0
                } else if bare.starts_with(&q_hyphen)
                    || bare.starts_with(&q)
                    || bare_flat.starts_with(&q_flat)
                    || bare_space.starts_with(&q)
                {
                    1
                } else if bare.contains(&q_hyphen)
                    || bare.contains(&q)
                    || bare_flat.contains(&q_flat)
                {
                    2
                } else if cat.contains(&q) {
                    3
                } else if desc.contains(&q) {
                    4
                } else if is_fuzzy_cmd_subseq(&q_flat, &bare_flat) {
                    5
                } else {
                    return None;
                };
                Some((rank, spec.cmd, spec))
            })
            .collect();
        scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(b.1)));
        self.prompt.command_palette_matches = scored.into_iter().map(|(_, _, s)| s).collect();
        if self.prompt.command_palette_idx >= self.prompt.command_palette_matches.len() {
            self.prompt.command_palette_idx = 0;
        }
        cx.notify();
    }

    pub(crate) fn accept_command_palette_item(
        &mut self,
        idx: usize,
        focus_first_param: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(spec) = self.prompt.command_palette_matches.get(idx).copied() else {
            return;
        };
        self.prompt.command_palette_matches.clear();
        self.prompt.command_palette_idx = 0;
        self.prompt.command_palette_browse_all = false;
        self.arm_command_in_action_row(spec.cmd, focus_first_param, window, cx);
    }

    pub(crate) fn arm_command_in_action_row(
        &mut self,
        cmd: &'static str,
        focus_first_param: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(schema) = find_command_schema(cmd) else {
            self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
            cx.notify();
            return;
        };
        // Guard: never trap the user in an empty required `target:` / `file:` dropdown when no
        // Workspace is attached — tell them clearly and return focus cleanly to Prompt!
        if self.workspace.dir.is_none()
            && Self::is_workspace_only_command(schema.cmd)
            && schema.params.iter().any(|p| {
                p.required
                    && matches!(p.kind, ParamKind::WorkspaceFile | ParamKind::DataspaceAddress)
            })
        {
            let lbl = schema.cmd;
            self.prompt.command_palette_opened_by_slash = false;
            self.close_command_palette(window, cx);
            self.status_text = SharedString::from(format!(
                "Attach a Workspace (Alt+W) to use {lbl}"
            ));
            cx.notify();
            return;
        }
        let body_on_newline = schema.body_on_newline();
        let last_is_prose_body = schema
            .params
            .last()
            .is_some_and(|p| matches!(p.kind, ParamKind::FreeText))
            && (body_on_newline
                || matches!(
                    schema.cmd,
                    "/search-web"
                        | "/search-picture"
                        | "/write-file"
                        | "/write"
                        | "/new-file"
                        | "/new"
                        | "/describe"
                        | "/critique"
                        | "/reverse-prompt"
                        | "/compare"
                        | "/diverge"
                        | "/storyboard"
                        | "/continuity"
                        | "/proofread"
                        | "/guide"
                ));

        let param_slice = if last_is_prose_body {
            &schema.params[..schema.params.len().saturating_sub(1)]
        } else {
            schema.params
        };

        // Zero-arg non-prose commands execute immediately on Enter!
        if !last_is_prose_body && param_slice.is_empty() {
            self.prompt.command_palette_open = false;
            self.prompt.command_palette_in_params = false;
            self.prompt.armed_action = None;
            self.send_prompt_from_text(schema.cmd.to_string(), false, window, cx);
            return;
        }

        // Auto-switch the top bar to the matching Kōbō mode when priming any Kōbō command!
        match schema.cmd {
            "/create-image" | "/render-image-prompt" | "/draft-image-prompt" => {
                self.set_config_bar_mode(ModelBarMode::Comfy, Some(window), cx);
            }
            "/edit-image" | "/render-image-edit" | "/draft-image-edit" => {
                self.set_config_bar_mode(ModelBarMode::ComfyEdit, Some(window), cx);
            }
            "/pose-image" => {
                self.set_config_bar_mode(ModelBarMode::ComfyPose, Some(window), cx);
            }
            "/inpaint-image" | "/outpaint-image" | "/erase-image" => {
                self.set_config_bar_mode(ModelBarMode::ComfyInpaint, Some(window), cx);
            }
            "/cutout-image" => {
                self.set_config_bar_mode(ModelBarMode::ComfyCutout, Some(window), cx);
            }
            "/upscale-image" => {
                self.set_config_bar_mode(ModelBarMode::ComfyUpscale, Some(window), cx);
            }
            _ => {}
        }

        let mut params: Vec<ArmedActionParam> = Vec::new();
        // For Edit / Pose / Upscale, expose the target image as a REAL, readable first parameter
        // slot (`image: henry-cavill-2`) pre-filled from Active Image and pickable from any session image!
        let active_slug = self.resolve_target_active_image().map(|p| {
            let p_str = p.to_string_lossy().to_string();
            self.prompt
                .session_images
                .iter()
                .find(|d| d.path == p_str)
                .map(|d| d.slug.clone())
                .unwrap_or_else(|| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("active")
                        .to_string()
                })
        });
        if matches!(
            schema.cmd,
            "/edit-image" | "/draft-image-edit" | "/render-image-edit" | "/pose-image" | "/upscale-image"
        ) {
            params.push(ArmedActionParam {
                name: "image",
                kind: ParamKind::ComfyImage,
                required: true,
                hint: "Target session image (pick from dropdown or use Active Image)",
                value: active_slug.clone(),
            });
        }
        for p in param_slice {
            let init_val = if matches!(p.kind, ParamKind::ComfyImage) {
                active_slug.clone()
            } else {
                None
            };
            params.push(ArmedActionParam {
                name: p.name,
                kind: p.kind,
                required: p.required,
                hint: p.hint,
                value: init_val,
            });
        }

        let should_focus_slot =
            !params.is_empty() && (focus_first_param || !last_is_prose_body);
        // Canonical lowercase `/kebab-case` name in the docked command header (matches `/` list & history 1:1).
        let label = schema.cmd.to_string();
        let slot_bounds: Vec<Rc<Cell<Bounds<Pixels>>>> = (0..params.len())
            .map(|_| Rc::new(Cell::new(Bounds::default())))
            .collect();
        let armed = ArmedActionState {
            cmd: schema.cmd,
            label: label.clone(),
            takes_prompt_body: last_is_prose_body,
            body_on_newline,
            params,
            focused_slot: should_focus_slot.then_some(0),
            dropdown_open: false,
            dropdown_items: Vec::new(),
            dropdown_idx: 0,
            dropdown_scroll: ScrollHandle::new(),
            slot_bounds,
        };
        // Option A: Search popover closes immediately and hands off directly to the Horizontal
        // Function Signature Bar docked inside the top of Prompt (never vanishes while armed!).
        self.prompt.command_palette_open = false;
        self.prompt.command_palette_in_params = false;
        self.prompt.command_palette_browse_all = false;
        self.prompt.command_palette_opened_by_slash = false;
        self.prompt.command_palette_anchor = None;
        self.prompt.armed_action = Some(armed);
        if should_focus_slot {
            self.status_text = SharedString::from(format!(
                "{label} — Space/↓/type pick · ←/→/Tab move · Enter {} · Esc cancel",
                if last_is_prose_body { "prompt" } else { "run" }
            ));
            window.focus(&self.prompt.armed_action_focus, cx);
        } else {
            self.status_text = SharedString::from(format!(
                "Primed {label} — type plain text below · Ctrl+Enter runs · Esc cancels"
            ));
            self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
        }
        self.sync_prompt_placeholder(window, cx);
        cx.notify();
    }

    pub(crate) fn confirm_armed_action_bar(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((label, takes_prompt_body)) = self
            .prompt
            .armed_action
            .as_ref()
            .map(|a| (a.label.clone(), a.takes_prompt_body))
        else {
            self.close_command_palette(window, cx);
            return;
        };
        if takes_prompt_body {
            if let Some(ref mut act) = self.prompt.armed_action {
                act.dropdown_open = false;
                act.focused_slot = None;
            }
            if self.prompt.vim_enabled {
                self.prompt.vim.mode = VimMode::Insert;
                self.sync_vim_cursor(cx);
            }
            self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
            self.status_text = SharedString::from(format!(
                "Primed {label} — type your prompt below and press Ctrl+Enter (Shift+Tab edits params · Esc cancels)"
            ));
            cx.notify();
        } else {
            self.execute_armed_action(window, cx);
        }
    }

    pub(crate) fn compute_prompt_placeholder(&self) -> String {
        if let Some(ref act) = self.prompt.armed_action {
            let body_hint = match act.cmd {
                "/create-image" => {
                    "Describe the image to render directly in ComfyUI… (Ctrl+Enter to run · Shift+Tab params · Esc cancels)"
                        .to_string()
                }
                "/edit-image" => {
                    "Describe the visual edit to apply… (Ctrl+Enter to run · Shift+Tab params · Esc cancels)"
                        .to_string()
                }
                "/pose-image" => {
                    "Describe the scene — write SUBJECT in ALL CAPS where the reference belongs… (Ctrl+Enter to run · Esc cancels)"
                        .to_string()
                }
                "/render-image-prompt" => {
                    "Describe what you want the LLM to craft and render… (Ctrl+Enter to run · Shift+Tab params · Esc cancels)"
                        .to_string()
                }
                "/draft-image-prompt" => {
                    "Describe or refine a Create prompt (drafts without rendering)… (Ctrl+Enter to run · Esc cancels)"
                        .to_string()
                }
                "/render-image-edit" => {
                    "Describe your edit — Vision LLM rewrites a precise prompt and runs ComfyUI Edit… (Ctrl+Enter to run · Esc cancels)"
                        .to_string()
                }
                "/draft-image-edit" => {
                    "Describe your edit — Vision LLM inspects the image and drafts an Edit prompt card… (Ctrl+Enter to run · Esc cancels)"
                        .to_string()
                }
                "/search-web" => {
                    "Enter a live web search query… (Ctrl+Enter to search · Esc cancels)".to_string()
                }
                "/search-picture" => {
                    "Describe the reference photo to search on Wikimedia… (Ctrl+Enter to search · Esc cancels)"
                        .to_string()
                }
                "/describe" | "/critique" | "/compare" | "/reverse-prompt" => {
                    "Optional focus — or press Ctrl+Enter directly… (Esc cancels)".to_string()
                }
                _ if act.takes_prompt_body => {
                    let schema_hint = find_command_schema(act.cmd)
                        .and_then(|s| s.params.last())
                        .map(|p| p.hint)
                        .unwrap_or("Enter text");
                    format!("{schema_hint}… (Ctrl+Enter to run · Esc cancels)")
                }
                _ => format!(
                    "Configure {} above, then press Enter or Ctrl+Enter to run… (Esc cancels)",
                    act.label
                ),
            };
            sc_hint(&body_hint)
        } else if !self.comfy.posing_source_images.is_empty() {
            sc_hint(
                "Describe the scene — write SUBJECT in ALL CAPS where the reference belongs… (Ctrl+Enter to run · Esc cancels)",
            )
        } else if self.comfy.editing_source_image.is_some() {
            sc_hint("Describe the visual edit to apply… (Ctrl+Enter to run · Esc cancels)")
        } else {
            sc_hint("Type a prompt… (Ctrl+Enter to send · Ctrl+K commands · Tab accepts ghost predict)")
        }
    }

    pub(crate) fn sync_prompt_placeholder(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let hint = self.compute_prompt_placeholder();
        self.prompt.input.update(cx, |ed, cx| {
            ed.set_placeholder(hint, window, cx);
        });
    }

    pub(crate) fn disarm_action_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.prompt.command_palette_open = false;
        self.prompt.command_palette_in_params = false;
        self.prompt.command_palette_browse_all = false;
        self.prompt.command_palette_anchor = None;
        let had_edit = self.prompt.editing_turn.is_some();
        if let Some(act) = self.prompt.armed_action.take() {
            if had_edit {
                self.prompt.editing_turn = None;
                let restored = std::mem::take(&mut self.prompt.edit_saved_draft);
                self.set_prompt_text_at_end(restored, true, window, cx);
                self.status_text = SharedString::from(format!("Cancelled {} edit", act.label));
            } else {
                self.status_text = SharedString::from(format!("Cancelled {}", act.label));
                self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
            }
            self.sync_prompt_placeholder(window, cx);
            cx.notify();
        }
    }

    /// Resolves a human-readable session image slug (or filename fallback) for an image path.
    pub(crate) fn image_slug_for_path(&self, path: &std::path::Path) -> String {
        let p_str = path.to_string_lossy().to_string();
        self.prompt
            .session_images
            .iter()
            .find(|d| d.path == p_str)
            .map(|d| d.slug.clone())
            .unwrap_or_else(|| {
                path.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("active")
                    .to_string()
            })
    }

    /// Enters command mode (docked `/cmd` header + typed parameter slots + clean plain-text body
    /// in Prompt) for a known slash command. Used by Edit, Re-render, Timeline, History, Guide,
    /// and Commands yanks so UI triggers NEVER dump raw inline `/cmd` syntax into Prompt.
    pub(crate) fn prime_command_mode(
        &mut self,
        cmd: &'static str,
        slot_values: &[(&str, String)],
        body: String,
        focus_body: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(schema) = find_command_schema(cmd) else {
            return false;
        };
        let body_on_newline = schema.body_on_newline();
        let last_is_prose_body = schema
            .params
            .last()
            .is_some_and(|p| matches!(p.kind, ParamKind::FreeText))
            && (body_on_newline
                || matches!(
                    schema.cmd,
                    "/search-web"
                        | "/search-picture"
                        | "/write-file"
                        | "/write"
                        | "/new-file"
                        | "/new"
                        | "/describe"
                        | "/critique"
                        | "/reverse-prompt"
                        | "/compare"
                        | "/diverge"
                        | "/storyboard"
                        | "/continuity"
                        | "/proofread"
                        | "/guide"
                ));
        let param_slice = if last_is_prose_body {
            &schema.params[..schema.params.len().saturating_sub(1)]
        } else {
            schema.params
        };
        // Zero-arg non-prose commands (e.g. `/workflows`, `/clear`): arm a 0-param command header
        // instead of auto-executing immediately so Edit / History / Yank always lets the user
        // review and press Ctrl+Enter (or Esc to cancel).
        if !last_is_prose_body && param_slice.is_empty() {
            self.prompt.command_palette_open = false;
            self.prompt.command_palette_in_params = false;
            self.prompt.command_palette_browse_all = false;
            self.prompt.command_palette_opened_by_slash = false;
            self.prompt.command_palette_anchor = None;
            let label = schema.cmd.to_string();
            self.prompt.armed_action = Some(ArmedActionState {
                cmd: schema.cmd,
                label: label.clone(),
                takes_prompt_body: false,
                body_on_newline: false,
                params: Vec::new(),
                focused_slot: None,
                dropdown_open: false,
                dropdown_items: Vec::new(),
                dropdown_idx: 0,
                dropdown_scroll: ScrollHandle::new(),
                slot_bounds: Vec::new(),
            });
            self.set_prompt_text_at_end(String::new(), true, window, cx);
            self.on_prompt_changed(cx);
            self.sync_prompt_placeholder(window, cx);
            self.status_text = SharedString::from(format!(
                "Primed {label} — press Ctrl+Enter to run · Esc cancels"
            ));
            cx.notify();
            return true;
        }

        // Standard parameterized/body commands go through `arm_command_in_action_row` so
        // workspace guards, Active Image default slot, and slot_bounds stay single-sourced.
        self.arm_command_in_action_row(schema.cmd, !focus_body, window, cx);
        let Some(ref mut act) = self.prompt.armed_action else {
            return false;
        };
        for (slot_name, val) in slot_values {
            let trimmed = val.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(slot) = act.params.iter_mut().find(|p| p.name == *slot_name) {
                slot.value = Some(trimmed.to_string());
            }
        }
        let takes_body = act.takes_prompt_body;
        let label = act.label.clone();
        let has_missing_required = act
            .params
            .iter()
            .position(|p| p.required && p.value.as_deref().map(str::trim).unwrap_or("").is_empty());

        if takes_body {
            if focus_body && has_missing_required.is_none() {
                act.focused_slot = None;
                act.dropdown_open = false;
            } else if let Some(req_idx) = has_missing_required {
                act.focused_slot = Some(req_idx);
                act.dropdown_open = false;
            }
        } else {
            act.focused_slot = (!act.params.is_empty()).then_some(0);
            act.dropdown_open = false;
        }
        let should_focus_bar = act.focused_slot.is_some();

        if takes_body {
            self.set_prompt_text_at_end(body, !should_focus_bar, window, cx);
        } else {
            self.set_prompt_text_at_end(String::new(), false, window, cx);
        }
        if should_focus_bar {
            window.focus(&self.prompt.armed_action_focus, cx);
        } else {
            if self.prompt.vim_enabled {
                self.prompt.vim.mode = VimMode::Insert;
                self.sync_vim_cursor(cx);
            }
            self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
        }
        self.on_prompt_changed(cx);
        self.sync_prompt_placeholder(window, cx);
        self.status_text = SharedString::from(if takes_body {
            format!(
                "Primed {label} — Ctrl+Enter runs · Shift+Tab edits params · Esc cancels"
            )
        } else {
            format!("Primed {label} — Enter or Ctrl+Enter runs · Esc cancels")
        });
        cx.notify();
        true
    }

    /// Parses a raw slash-command string (from History, Edit Entry, F1 Commands, Guide yank, or
    /// Timeline) into the docked `/cmd` header + typed parameter slots + clean plain-text Prompt
    /// body. Returns `false` if `raw` does not start with a known slash command.
    pub(crate) fn prime_prompt_from_slash_text(
        &mut self,
        raw: &str,
        focus_body: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let trimmed = raw.trim_start();
        let Some((spec, rest)) = parse_slash_command(trimmed) else {
            return false;
        };
        let Some(schema) = find_command_schema(spec.cmd) else {
            return false;
        };
        let mut slots: Vec<(&'static str, String)> = Vec::new();
        let body: String;

        if matches!(
            schema.cmd,
            "/create-image"
                | "/edit-image"
                | "/pose-image"
                | "/render-image-prompt"
                | "/draft-image-prompt"
                | "/render-image-edit"
                | "/draft-image-edit"
        ) {
            let normalized = trimmed
                .replace("\r\n", "\n")
                .replace(['\r', '\u{2028}', '\u{2029}'], "\n");
            let (first_line, body_raw) = match normalized.split_once('\n') {
                Some((l1, b)) => (l1, b),
                None => (normalized.as_str(), ""),
            };
            match parse_comfy_multiline_command(&normalized, schema.cmd, &self.comfy.workflows) {
                Ok(parsed) => {
                    if let Some(img) = parsed.source_image_hint {
                        slots.push(("image", img));
                    }
                    if let Some(wf) = parsed.overrides.workflow {
                        slots.push(("workflow", wf));
                    }
                    if let Some(ar) = parsed.overrides.aspect_ratio {
                        slots.push(("aspect", ar));
                    }
                    if let Some(mp) = parsed.overrides.megapixels {
                        slots.push(("mp", format_mp_slot_value(mp)));
                    }
                    if let Some(px) = parsed.edit_resolution {
                        slots.push(("mp", format_edit_res_slot_value(px)));
                    }
                    if let Some(n) = parsed.overrides.batch_count {
                        slots.push(("batch", format!("x{n}")));
                    }
                    body = parsed.body;
                }
                Err(_) => {
                    // Best-effort extraction when recalling an incomplete example (e.g. header-only
                    // snippet from F1 Commands or legacy single-line history entry).
                    let header_args_raw = first_line
                        .split_once(char::is_whitespace)
                        .map(|(_, r)| r.trim())
                        .unwrap_or("");
                    let (img_hint, header_args) =
                        if matches!(schema.cmd, "/edit-image" | "/pose-image")
                            && header_args_raw.starts_with('(')
                            && let Some(close_idx) = header_args_raw.find(')')
                        {
                            let h = header_args_raw[1..close_idx].trim();
                            let r = header_args_raw[close_idx + 1..].trim();
                            ((!h.is_empty()).then(|| h.to_string()), r)
                        } else {
                            (None, header_args_raw)
                        };
                    if let Some(img) = img_hint {
                        slots.push(("image", img));
                    }
                    let ov = parse_render_overrides(header_args, &self.comfy.workflows);
                    if let Some(wf) = ov.workflow {
                        slots.push(("workflow", wf));
                    }
                    if let Some(ar) = ov.aspect_ratio {
                        slots.push(("aspect", ar));
                    }
                    if let Some(mp) = ov.megapixels {
                        slots.push(("mp", format_mp_slot_value(mp)));
                    }
                    if let Some(n) = ov.batch_count {
                        slots.push(("batch", format!("x{n}")));
                    }
                    body = if !body_raw.trim().is_empty() {
                        body_raw.trim().to_string()
                    } else {
                        ov.leftover_text.trim().to_string()
                    };
                }
            }
        } else if schema.cmd == "/upscale-image" {
            let mut rem = rest.trim();
            if rem.starts_with('(')
                && let Some(close_idx) = rem.find(')')
            {
                let h = rem[1..close_idx].trim();
                if !h.is_empty() {
                    slots.push(("image", h.to_string()));
                }
                rem = rem[close_idx + 1..].trim();
            }
            let up_wfs = workflows_for_role(&self.comfy.workflows, WorkflowRole::Upscale);
            for tok in rem.split_whitespace() {
                let clean = tok.trim_matches(',');
                if let Some(w) = up_wfs.iter().find(|w| w.stem.eq_ignore_ascii_case(clean)) {
                    slots.push(("workflow", w.stem.clone()));
                } else {
                    let low = clean.to_ascii_lowercase();
                    if let Some(num) = low.strip_suffix('x')
                        && num.parse::<f64>().is_ok()
                    {
                        slots.push(("scale", low));
                    }
                }
            }
            body = String::new();
        } else {
            let body_on_newline = schema.body_on_newline();
            let last_is_prose_body = schema
                .params
                .last()
                .is_some_and(|p| matches!(p.kind, ParamKind::FreeText))
                && (body_on_newline
                    || matches!(
                        schema.cmd,
                        "/search-web"
                            | "/search-picture"
                            | "/write-file"
                            | "/write"
                            | "/new-file"
                            | "/new"
                            | "/describe"
                            | "/critique"
                            | "/reverse-prompt"
                            | "/compare"
                            | "/diverge"
                            | "/storyboard"
                            | "/continuity"
                            | "/proofread"
                            | "/guide"
                    ));
            let param_slice = if last_is_prose_body {
                &schema.params[..schema.params.len().saturating_sub(1)]
            } else {
                schema.params
            };
            let mut rem = rest.trim_start();
            for p in param_slice {
                if rem.is_empty() {
                    break;
                }
                let (tok, after) = match rem.find(char::is_whitespace) {
                    Some(idx) => (&rem[..idx], rem[idx..].trim_start()),
                    None => (rem, ""),
                };
                if !tok.is_empty() {
                    slots.push((p.name, tok.to_string()));
                }
                rem = after;
            }
            body = if last_is_prose_body {
                rem.trim().to_string()
            } else {
                String::new()
            };
        }

        self.prime_command_mode(schema.cmd, &slots, body, focus_body, window, cx)
    }

    pub(crate) fn focus_armed_action_row(
        &mut self,
        slot_idx: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(ref mut act) = self.prompt.armed_action else {
            return false;
        };
        if act.params.is_empty() {
            return false;
        }
        let target = slot_idx
            .unwrap_or(0)
            .min(act.params.len().saturating_sub(1));
        act.focused_slot = Some(target);
        act.dropdown_open = false;
        self.prompt.command_palette_open = false;
        self.prompt.command_palette_in_params = false;
        window.focus(&self.prompt.armed_action_focus, cx);
        cx.notify();
        true
    }

    pub(crate) fn handle_armed_action_shift_tab(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(ref act) = self.prompt.armed_action else {
            return false;
        };
        if act.params.is_empty() {
            return false;
        }
        if self.prompt.armed_action_focus.is_focused(window) {
            self.step_armed_action_slot(false, window, cx);
            true
        } else if self.prompt.input.read(cx).focus_handle(cx).is_focused(window) {
            self.focus_armed_action_row(Some(0), window, cx)
        } else {
            false
        }
    }

    pub(crate) fn handle_armed_action_tab(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(ref act) = self.prompt.armed_action else {
            return false;
        };
        if act.dropdown_open || !self.prompt.armed_action_focus.is_focused(window) {
            return false;
        }
        self.step_armed_action_slot(true, window, cx);
        true
    }

    pub(crate) fn step_armed_action_slot(
        &mut self,
        forward: bool,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(ref mut act) = self.prompt.armed_action {
            // Slots are `0..params.len()` (parameters) plus `params.len()` (explicit `[Prompt ↵]` / `[Run ↵]` button).
            let total = act.params.len() + 1;
            let cur = act.focused_slot.unwrap_or(0).min(total - 1);
            let next = if forward {
                (cur + 1) % total
            } else {
                (cur + total - 1) % total
            };
            act.focused_slot = Some(next);
        }
        cx.notify();
    }

    pub(crate) fn open_armed_action_dropdown(
        &mut self,
        slot_idx: usize,
        seed_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let valid = self
            .prompt
            .armed_action
            .as_ref()
            .is_some_and(|a| slot_idx < a.params.len());
        if !valid {
            return;
        }
        if let Some(ref mut act) = self.prompt.armed_action {
            act.focused_slot = Some(slot_idx);
            act.dropdown_open = true;
            act.dropdown_idx = 0;
        }
        let seed = seed_text.to_string();
        let end = seed.len();
        self.prompt.armed_action_dropdown_input.update(cx, |inp, cx| {
            inp.set_value(seed, window, cx);
            inp.set_selections(vec![(end..end, false)], cx);
            inp.focus(window, cx);
        });
        self.recompute_armed_action_dropdown(cx);
        if let Some(ref act) = self.prompt.armed_action {
            act.dropdown_scroll.scroll_to_item(0);
        }
        cx.notify();
    }

    pub(crate) fn recompute_armed_action_dropdown(&mut self, cx: &mut Context<Self>) {
        let Some((cmd, slot_idx, kind, has_override, prior_values)) =
            self.prompt.armed_action.as_ref().and_then(|act| {
                let idx = act.focused_slot?;
                let p = act.params.get(idx)?;
                let priors: Vec<Option<String>> =
                    act.params.iter().map(|pp| pp.value.clone()).collect();
                Some((act.cmd, idx, p.kind, p.value.is_some(), priors))
            })
        else {
            return;
        };
        let q = self
            .prompt
            .armed_action_dropdown_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        let q_low = q.to_ascii_lowercase();
        let mut items: Vec<String> = Vec::new();
        if kind == ParamKind::ComfyImage {
            // Live session image descriptors: Active Image first, then newest-first, matching slug/filename/prompt/time!
            let mut ordered: Vec<&SessionImageDescriptor> =
                self.prompt.session_images.iter().collect();
            ordered.sort_by(|a, b| {
                b.is_active
                    .cmp(&a.is_active)
                    .then_with(|| b.mtime_secs.cmp(&a.mtime_secs))
            });
            for img in ordered {
                let matches = q_low.is_empty()
                    || img.slug.to_ascii_lowercase().contains(&q_low)
                    || img.filename.to_ascii_lowercase().contains(&q_low)
                    || img.prompt_text.to_ascii_lowercase().contains(&q_low)
                    || img.workflow.to_ascii_lowercase().contains(&q_low)
                    || img
                        .time_hhmm
                        .as_deref()
                        .is_some_and(|t| t.contains(&q_low));
                if matches && !items.iter().any(|x| x.eq_ignore_ascii_case(&img.slug)) {
                    items.push(img.slug.clone());
                }
            }
        } else {
            let base_cands = self.with_command_runtime_context(|rt| {
                candidates_for_command_slot(cmd, slot_idx, kind, &prior_values, rt)
            });
            if has_override && q_low.is_empty() {
                items.push("✦ Default".to_string());
            }
            for c in base_cands {
                if q_low.is_empty() || c.to_ascii_lowercase().contains(&q_low) {
                    items.push(c);
                }
            }
            if !q_low.is_empty() {
                items.sort_by_key(|it| {
                    let l = it.to_ascii_lowercase();
                    (u8::from(!l.starts_with(&q_low)), l.len())
                });
                if !items.iter().any(|it| it.eq_ignore_ascii_case(&q)) {
                    items.push(q);
                }
            }
        }
        if let Some(ref mut act) = self.prompt.armed_action {
            act.dropdown_items = items;
            if act.dropdown_idx >= act.dropdown_items.len() {
                act.dropdown_idx = 0;
            }
        }
        cx.notify();
    }

    pub(crate) fn commit_armed_action_dropdown(
        &mut self,
        explicit_idx: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let typed = self
            .prompt
            .armed_action_dropdown_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        let mut should_refocus_row = false;
        if let Some(ref mut act) = self.prompt.armed_action {
            if let Some(slot_idx) = act.focused_slot {
                let pick = explicit_idx
                    .or(Some(act.dropdown_idx))
                    .and_then(|i| act.dropdown_items.get(i).cloned())
                    .or_else(|| (!typed.is_empty()).then_some(typed));
                if let Some(val) = pick {
                    if let Some(param) = act.params.get_mut(slot_idx) {
                        if val == "✦ Default" {
                            param.value = None;
                        } else {
                            param.value = Some(val);
                        }
                    }
                    // If `/table` subcmd changed, clear dependent slot 1 value so stale values don't linger
                    if act.cmd == "/table" && slot_idx == 0 {
                        if let Some(p1) = act.params.get_mut(1) {
                            p1.value = None;
                        }
                    }
                }
            }
            act.dropdown_open = false;
            act.dropdown_items.clear();
            act.dropdown_idx = 0;
            // Advance smoothly to the next horizontal slot (or `[Prompt ↵]`/`[Run ↵]` after the last param)
            // so the user can move through the entire command with Enter + arrows alone!
            if let Some(slot_idx) = act.focused_slot {
                act.focused_slot = Some((slot_idx + 1).min(act.params.len()));
            }
            should_refocus_row = true;
        }
        if should_refocus_row {
            window.focus(&self.prompt.armed_action_focus, cx);
        }
        cx.notify();
    }

    pub(crate) fn clear_armed_action_slot(&mut self, slot_idx: usize, cx: &mut Context<Self>) {
        if let Some(ref mut act) = self.prompt.armed_action
            && let Some(p) = act.params.get_mut(slot_idx)
        {
            p.value = None;
            cx.notify();
        }
    }

    pub(crate) fn handle_armed_action_keydown(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &ev.keystroke;
        if ks.modifiers.control || ks.modifiers.alt || ks.modifiers.platform {
            return;
        }
        if !self.prompt.armed_action_focus.is_focused(window) {
            return;
        }
        let Some((slot_idx, param_len, dropdown_open)) = self
            .prompt
            .armed_action
            .as_ref()
            .map(|a| (a.focused_slot.unwrap_or(0), a.params.len(), a.dropdown_open))
        else {
            return;
        };
        if dropdown_open {
            return;
        }
        let on_confirm_slot = slot_idx >= param_len;
        match ks.key.as_str() {
            "left" => {
                self.step_armed_action_slot(false, window, cx);
                cx.stop_propagation();
            }
            "right" => {
                self.step_armed_action_slot(true, window, cx);
                cx.stop_propagation();
            }
            "down" => {
                if !on_confirm_slot {
                    self.open_armed_action_dropdown(slot_idx, "", window, cx);
                }
                cx.stop_propagation();
            }
            "up" => {
                cx.stop_propagation();
            }
            "space" => {
                if on_confirm_slot {
                    self.confirm_armed_action_bar(window, cx);
                } else {
                    self.open_armed_action_dropdown(slot_idx, "", window, cx);
                }
                cx.stop_propagation();
            }
            "enter" => {
                // Enter on the horizontal function bar (when dropdown is closed) immediately moves
                // down to Line 1 of Prompt (or runs for non-prose commands) — never traps you!
                self.confirm_armed_action_bar(window, cx);
                cx.stop_propagation();
            }
            "backspace" | "delete" => {
                if !on_confirm_slot {
                    self.clear_armed_action_slot(slot_idx, cx);
                }
                cx.stop_propagation();
            }
            _ => {
                if !on_confirm_slot
                    && let Some(ref key_char) = ks.key_char
                    && !key_char.is_empty()
                    && !key_char.chars().all(char::is_control)
                {
                    self.open_armed_action_dropdown(slot_idx, key_char, window, cx);
                    cx.stop_propagation();
                }
            }
        }
    }

    /// Synthesizes the canonical slash command invocation from the armed Hairline Action Row +
    /// plain unquoted Prompt prose so 100% of existing execution, ComfyUI, and validation logic
    /// runs through one unified pipeline.
    pub(crate) fn synthesize_armed_action_command(
        act: &ArmedActionState,
        prompt_body: &str,
    ) -> String {
        let body = prompt_body.trim();
        // Defensive guard: if the prompt body already starts with the exact same `/cmd` prefix
        // (e.g. pasted verbatim), never double-prefix `/cmd\n/cmd\n...`.
        if let Some(after) = body.strip_prefix(act.cmd)
            && (after.is_empty() || after.starts_with(char::is_whitespace))
            && act.params.iter().all(|p| p.value.as_deref().map(str::trim).unwrap_or("").is_empty())
        {
            return body.to_string();
        }
        let mut head = String::from(act.cmd);
        for p in &act.params {
            if let Some(ref v) = p.value {
                let trimmed = v.trim();
                if !trimmed.is_empty() {
                    if p.kind == ParamKind::ComfyImage {
                        if matches!(
                            act.cmd,
                            "/edit-image"
                                | "/pose-image"
                                | "/draft-image-edit"
                                | "/render-image-edit"
                        ) {
                            head.push_str(&format!(" ({trimmed})"));
                        } else if matches!(
                            act.cmd,
                            "/inpaint-image"
                                | "/outpaint-image"
                                | "/erase-image"
                                | "/cutout-image"
                                | "/crop-image"
                        ) {
                            head.push(' ');
                            head.push_str(trimmed);
                        }
                    } else {
                        head.push(' ');
                        head.push_str(trimmed);
                    }
                }
            }
        }
        if act.takes_prompt_body && !body.is_empty() {
            if act.body_on_newline {
                format!("{head}\n{body}")
            } else {
                format!("{head} {body}")
            }
        } else {
            head
        }
    }

    pub(crate) fn execute_armed_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.llm.busy {
            return;
        }
        let Some(act) = self.prompt.armed_action.clone() else {
            return;
        };
        let prompt_body = self.prompt.input.read(cx).value().trim().to_string();
        if act.takes_prompt_body && prompt_body.is_empty() {
            let body_required = find_command_schema(act.cmd)
                .and_then(|s| s.params.last())
                .is_some_and(|p| p.required);
            if body_required {
                self.status_text = SharedString::from(format!(
                    "{}: enter {} in Prompt before running",
                    act.label,
                    find_command_schema(act.cmd)
                        .and_then(|s| s.params.last())
                        .map(|p| p.name)
                        .unwrap_or("text")
                ));
                self.close_command_palette(window, cx);
                return;
            }
        }
        for (i, p) in act.params.iter().enumerate() {
            if p.required && p.value.as_deref().map(str::trim).unwrap_or("").is_empty() {
                self.status_text = SharedString::from(format!(
                    "{}: set required parameter `{}`",
                    act.label, p.name
                ));
                self.open_armed_action_dropdown(i, "", window, cx);
                return;
            }
        }
        // If an explicit `image:` target was chosen (e.g. for `/upscale-image`, `/edit-image`, `/pose-image`),
        // pin that resolved file cleanly so `/upscale-image` (and any fallback) targets the exact image!
        if let Some(img_hint) = act
            .params
            .iter()
            .find(|p| p.kind == ParamKind::ComfyImage)
            .and_then(|p| p.value.as_deref())
            && let Some(desc) = find_session_image_by_hint(img_hint, &self.prompt.session_images)
        {
            let p = PathBuf::from(&desc.path);
            if p.is_file() {
                self.set_active_comfy_image(Some(p), cx);
            }
        }
        let cmd_text = Self::synthesize_armed_action_command(&act, &prompt_body);
        self.prompt.command_palette_open = false;
        self.prompt.command_palette_in_params = false;
        self.prompt.command_palette_browse_all = false;
        self.prompt.armed_action = None;
        self.sync_prompt_placeholder(window, cx);
        self.send_prompt_from_text(cmd_text, act.takes_prompt_body, window, cx);
    }
}

fn is_fuzzy_cmd_subseq(needle: &str, haystack: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    let mut n_chars = needle.chars();
    let Some(mut cur) = n_chars.next() else {
        return true;
    };
    for h in haystack.chars() {
        if h == cur {
            if let Some(next) = n_chars.next() {
                cur = next;
            } else {
                return true;
            }
        }
    }
    false
}

fn clamp_char_boundary(text: &str, mut byte_offset: usize) -> usize {
    byte_offset = byte_offset.min(text.len());
    while byte_offset > 0 && !text.is_char_boundary(byte_offset) {
        byte_offset -= 1;
    }
    byte_offset
}

pub(crate) struct ResolvedDrawerTarget {
    pub(crate) target: DrawerTarget,
    pub(crate) label: String,
    pub(crate) text: String,
    pub(crate) full_prompt: String,
    pub(crate) selection_range: Option<std::ops::Range<usize>>,
    pub(crate) doc_rel: Option<String>,
    pub(crate) available: Vec<DrawerTarget>,
}

pub(crate) fn is_prompt_rewrite_intent(raw: &str, target: DrawerTarget) -> bool {
    if !matches!(target, DrawerTarget::PromptSelection | DrawerTarget::PromptDraft) {
        return false;
    }
    let low = raw.trim().to_ascii_lowercase();
    const PREFIXES: &[&str] = &[
        "proofread",
        "rewrite",
        "revise",
        "tighten",
        "polish",
        "reword",
        "shorten",
        "condense",
        "paraphrase",
        "copyedit",
        "edit this",
        "fix grammar",
        "fix spelling",
        "fix tone",
        "fix typos",
        "fix this",
        "clean up",
        "improve this",
        "make this",
        "make it ",
        "expand this",
        "clarify this",
    ];
    PREFIXES.iter().any(|p| low == *p || low.starts_with(p))
}

pub(crate) fn format_mp_slot_value(mp: f64) -> String {
    if (mp - mp.round()).abs() < 0.01 {
        format!("{}mp", mp.round() as u32)
    } else {
        format!("{:.1}mp", mp)
    }
}

pub(crate) fn format_edit_res_slot_value(px: u32) -> String {
    match px {
        0 => "native".to_string(),
        704 => "0.5mp".to_string(),
        1024 => "1mp".to_string(),
        1216 => "1.5mp".to_string(),
        1408 => "2mp".to_string(),
        1728 => "3mp".to_string(),
        2048 => "4mp".to_string(),
        other => format!("{other}px"),
    }
}
