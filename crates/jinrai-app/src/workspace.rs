use crate::*;

impl JinraiApp {
    pub(crate) fn expand_user_path(raw: &str) -> PathBuf {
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


    pub(crate) fn persist_active_workspace(&mut self) {
        let dir_str = self
            .workspace.dir
            .as_ref()
            .map(|p| p.to_string_lossy().to_string());
        let active_doc = self.workspace.active_doc.clone();
        let _ = self.store.update_session_workspace(
            &self.active_session_id,
            dir_str.as_deref(),
            self.layout.doc_col_open,
            active_doc.as_deref(),
        );
        if let Some(s) = self
            .sessions
            .iter_mut()
            .find(|s| s.id == self.active_session_id)
        {
            s.workspace_dir = dir_str;
            s.workspace_pane_open = self.layout.doc_col_open;
            s.workspace_active_doc = active_doc;
        }
    }


    pub(crate) fn refresh_workspace_files(&mut self) {
        self.workspace.files = self
            .workspace.dir
            .as_ref()
            .and_then(|root| list_workspace_files(root, 500).ok())
            .unwrap_or_default();
        self.workspace.trash_items = self
            .workspace.dir
            .as_ref()
            .map(|root| list_workspace_trash(root))
            .unwrap_or_default();
        self.workspace.trash_count = self.workspace.trash_items.len();
        if self.workspace.trash_count == 0 {
            self.workspace.empty_trash_confirm = false;
        }
        if let Some(root) = self.workspace.dir.clone() {
            let stats = analyze_manuscript(&root);
            let same_root = self
                .workspace.manuscript_baseline_words
                .as_ref()
                .map(|(p, _)| p == &root)
                .unwrap_or(false);
            if !same_root {
                self.workspace.manuscript_baseline_words = Some((root.clone(), stats.total_words));
                self.workspace.manuscript_style_register = None;
            }
            if let Some(reg) = detect_style_guide_register(&root) {
                if self.workspace.manuscript_style_register != Some(reg) {
                    self.lexicon.register = reg;
                    self.workspace.manuscript_style_register = Some(reg);
                }
            }
            let sg_raw = read_style_guide(&root);
            self.workspace.target_words = sg_raw
                .as_deref()
                .and_then(parse_style_guide_target_words);
            self.prompt.style_guide_rules = sg_raw
                .as_deref()
                .map(parse_style_guide_rules)
                .filter(|r| !r.is_empty());
            self.workspace.manuscript_stats = Some(stats);
            self.prompt.workspace_style_baseline = Some(build_workspace_style_baseline(
                &root,
                self.workspace.active_doc.as_deref(),
            ));
            if let Ok(mut sc) = self.prompt.spell_checker.lock() {
                sc.set_workspace_root(Some(&root));
            }
        } else {
            self.workspace.manuscript_stats = None;
            self.workspace.manuscript_baseline_words = None;
            self.workspace.manuscript_style_register = None;
            self.workspace.target_words = None;
            self.workspace.trash_view = false;
            self.workspace.trash_items.clear();
            self.workspace.trash_count = 0;
            self.workspace.empty_trash_confirm = false;
            self.prompt.workspace_style_baseline = None;
            self.prompt.style_guide_rules = None;
            if let Ok(mut sc) = self.prompt.spell_checker.lock() {
                sc.set_workspace_root(None);
            }
        }
    }

    pub(crate) fn open_workspace_context_menu(
        &mut self,
        rel_path: String,
        trash_path: Option<PathBuf>,
        position: Point<Pixels>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.overlays.active_picker = None;
        self.overlays.image_context_menu = None;
        self.overlays.word_web_context_menu = None;
        self.overlays.spark_context_menu = None;
        self.overlays.timeline_context_menu = None;
        self.overlays.kobo_milestone_context_menu = None;
        self.overlays.workspace_context_menu = Some(WorkspaceContextMenuState {
            rel_path,
            trash_path,
            position,
        });
        cx.notify();
    }

    pub(crate) fn close_workspace_context_menu(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.overlays.workspace_context_menu.take().is_some() {
            if !self.workspace.panel_open {
                self.focus_after_overlay(window, cx);
            }
            cx.notify();
        }
    }

    /// Moves a workspace file into `<workspace>/.jinrai-trash/` (recoverable), updating active
    /// document, pins, FTS index, and predictive completions cleanly.
    pub(crate) fn trash_workspace_file_by_rel(
        &mut self,
        rel_path: &str,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.workspace.dir.clone() else {
            return;
        };
        match trash_workspace_file(&root, rel_path) {
            Ok(trashed) => {
                let norm = trashed.orig_rel.clone();
                // Remove any pins referencing the trashed file
                let before_pins = self.workspace.pinned_context.len();
                self.workspace
                    .pinned_context
                    .retain(|p| p.rel_path != norm);
                if self.workspace.pinned_context.len() != before_pins {
                    self.persist_pinned_context();
                    self.refresh_pinned_context_cache();
                }
                if self.workspace.editing_file.as_deref() == Some(norm.as_str()) {
                    self.workspace.editing_file = None;
                    self.workspace.editing_snippet = None;
                    self.workspace.edit_original_content.clear();
                    self.workspace.edit_commit_error = None;
                }
                self.refresh_workspace_files();
                if self.workspace.active_doc.as_deref() == Some(norm.as_str()) {
                    if let Some(next_rel) = self.workspace.files.first().map(|f| f.rel.clone()) {
                        self.open_workspace_doc(&next_rel, window, cx);
                    } else {
                        self.clear_doc_panel(true, window, cx);
                        self.persist_active_workspace();
                    }
                }
                self.trigger_workspace_index_sync(cx);
                self.refresh_predictive_sources();
                self.status_text = SharedString::from(format!(
                    "Moved {norm} to Trash (recoverable in Workspace → Trash)"
                ));
                cx.notify();
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Move to Trash failed: {err}"));
                cx.notify();
            }
        }
    }

    pub(crate) fn restore_workspace_trash_item(
        &mut self,
        trash_path: &std::path::Path,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.workspace.dir.clone() else {
            return;
        };
        match restore_trashed_workspace_file(&root, trash_path) {
            Ok(restored_rel) => {
                self.refresh_workspace_files();
                if self.workspace.trash_count == 0 {
                    self.workspace.trash_view = false;
                }
                if self.workspace.active_doc.is_none() {
                    self.open_workspace_doc(&restored_rel, window, cx);
                }
                self.trigger_workspace_index_sync(cx);
                self.refresh_predictive_sources();
                self.status_text =
                    SharedString::from(format!("Restored {restored_rel} from Trash"));
                cx.notify();
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Restore failed: {err}"));
                cx.notify();
            }
        }
    }

    pub(crate) fn delete_workspace_trash_item(
        &mut self,
        trash_path: &std::path::Path,
        orig_rel: &str,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.workspace.dir.clone() else {
            return;
        };
        match delete_trashed_workspace_file(&root, trash_path) {
            Ok(()) => {
                self.refresh_workspace_files();
                if self.workspace.trash_count == 0 {
                    self.workspace.trash_view = false;
                }
                self.status_text =
                    SharedString::from(format!("Permanently deleted {orig_rel}"));
                cx.notify();
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Delete failed: {err}"));
                cx.notify();
            }
        }
    }

    pub(crate) fn empty_workspace_trash_confirmed(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.workspace.dir.clone() else {
            return;
        };
        self.workspace.empty_trash_confirm = false;
        match empty_workspace_trash(&root) {
            Ok(n) => {
                self.refresh_workspace_files();
                self.workspace.trash_view = false;
                self.status_text = SharedString::from(format!(
                    "Emptied Workspace Trash ({n} {})",
                    if n == 1 { "file" } else { "files" }
                ));
                cx.notify();
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Empty Trash failed: {err}"));
                cx.notify();
            }
        }
    }


    pub(crate) fn summarize_active_chapter(&mut self, cx: &mut Context<Self>) {
        if self.llm.busy {
            return;
        }
        let Some(root) = self.workspace.dir.clone() else {
            self.status_text = SharedString::from("Attach a Workspace folder first to use /summarize");
            cx.notify();
            return;
        };
        let Some(rel) = self.workspace.active_doc.clone() else {
            self.status_text = SharedString::from("Open a chapter/document in the Document Column first");
            cx.notify();
            return;
        };
        let content = read_workspace_file(&root, &rel)
            .map(|(_, c)| c)
            .unwrap_or_else(|_| self.doc.content.to_string());
        if content.trim().is_empty() {
            self.status_text = SharedString::from(format!("'{rel}' is empty — nothing to summarize"));
            cx.notify();
            return;
        }
        let model = self.llm.selected_model.trim().to_string();
        if model.is_empty() {
            self.status_text = SharedString::from("Select a model first to summarize");
            cx.notify();
            return;
        }

        let msgs = build_chapter_summary_prompt(&rel, &content);
        let api_base = self.llm.api_base.clone();
        let ctx_override = self.llm.ctx_override;
        let rt = self.rt.clone();
        let session_id = self.active_session_id.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.llm.cancel_flag = Some(cancel.clone());
        self.llm.busy = true;
        self.status_text = SharedString::from(format!("Summarizing '{rel}' into outline/summaries.md…"));
        cx.notify();

        let prov = self.active_llm_provider();
        let api_key = self.active_llm_api_key(&prov);
        let global_online = self.config.providers.global_online;
        if let Err(err) = enforce_global_online_gate(&prov.base_url, global_online, &prov.name) {
            self.llm.busy = false;
            self.llm.cancel_flag = None;
            self.status_text = SharedString::from(err.to_string());
            cx.notify();
            return;
        }
        let _ = api_base;
        let (tx, mut rx) = mpsc::unbounded_channel::<StreamDelta>();
        let cancel_bg = cancel.clone();
        rt.spawn(async move {
            let opts = ChatOptions {
                num_ctx: ctx_override,
                temperature: Some(0.3),
                repeat_penalty: Some(1.05),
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
            let mut cancelled = false;
            while let Some(delta) = rx.recv().await {
                match delta {
                    StreamDelta::Content(s) => acc.push_str(&s),
                    StreamDelta::Error(e) => {
                        err_msg = Some(e);
                        break;
                    }
                    StreamDelta::Cancelled => {
                        cancelled = true;
                        break;
                    }
                    StreamDelta::Done { .. } => break,
                    StreamDelta::Thinking(_) => {}
                }
            }
            let _ = this.update(cx, |app, cx| {
                app.llm.busy = false;
                app.llm.cancel_flag = None;
                if cancelled {
                    app.status_text = SharedString::from("Chapter summary cancelled");
                } else if let Some(err) = err_msg {
                    app.status_text = SharedString::from(format!("Summarize error: {err}"));
                } else if !acc.trim().is_empty() {
                    match upsert_chapter_summary(&root, &rel, &acc) {
                        Ok(target_rel) => {
                            app.refresh_workspace_files();
                            let reply = format!(
                                "### Updated `{target_rel}` — `{rel}`\n\n{}",
                                acc.trim()
                            );
                            if let Ok(t) = app.store.append_turn(
                                &session_id,
                                "assistant",
                                &reply,
                                "",
                                "Manuscript",
                            ) {
                                app.turns.push(t);
                            }
                            app.sync_results_views(None, cx);
                            if app.results.autoscroll {
                                app.results.scroll.scroll_to_bottom();
                            }
                            app.status_text = SharedString::from(format!(
                                "Saved continuity summary for '{rel}' → {target_rel}"
                            ));
                        }
                        Err(err) => {
                            app.status_text =
                                SharedString::from(format!("Failed to save summary: {err}"));
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }


    pub(crate) fn toggle_workspace_panel(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        self.workspace.panel_open = !self.workspace.panel_open;
        if self.workspace.panel_open {
            self.refresh_workspace_files();
            if let Some(w) = window {
                self.workspace.dir_input.update(cx, |inp, cx| inp.focus(w, cx));
            }
        } else if let Some(w) = window {
            self.focus_after_overlay(w, cx);
        }
        cx.notify();
    }


    pub(crate) fn browse_workspace_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(SharedString::from("Select Planning Workspace Folder")),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(chosen) = paths.into_iter().next()
            {
                let chosen_str = chosen.to_string_lossy().to_string();
                let _ = this.update_in(cx, |app, window, cx| {
                    app.workspace.dir_input.update(cx, |inp, cx| {
                        inp.set_value(chosen_str, window, cx);
                    });
                    app.attach_workspace_from_input(window, cx);
                });
            }
        })
        .detach();
    }


    pub(crate) fn create_session_workspace_in_dir(
        &mut self,
        base_root: &std::path::Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let sess_name = self.active_session_name();
        match create_session_starter_workspace_in(base_root, &sess_name) {
            Ok((canon, starter_rel)) => {
                let canon_str = canon.to_string_lossy().to_string();
                self.workspace.dir = Some(canon);
                self.workspace.dir_input.update(cx, |inp, cx| {
                    inp.set_value(canon_str.clone(), window, cx);
                });
                self.refresh_workspace_files();
                self.workspace.disk_conflict_file = None;
                self.refresh_pinned_context_cache();
                self.trigger_workspace_index_sync(cx);
                self.layout.doc_col_open = true;
                self.open_workspace_doc(&starter_rel, Some(window), cx);
                self.persist_session_layout();
                self.refresh_predictive_sources();
                self.workspace.panel_open = false;
                self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                self.status_text = SharedString::from(format!(
                    "Created workspace {canon_str} ({starter_rel})"
                ));
            }
            Err(err) => {
                self.status_text =
                    SharedString::from(format!("Could not create workspace: {err}"));
            }
        }
        cx.notify();
    }

    /// Returns the parent folder for per-session workspaces (`<OS Documents>/jinrai` in production,
    /// or `<config_dir>/workspaces` inside `cfg(test)` when `config.workspace.root_dir` is unmodified
    /// so tests exercise real auto-creation without touching the user's real `~/Documents/jinrai/`).
    pub(crate) fn resolved_workspaces_root(&self) -> PathBuf {
        Self::resolve_workspaces_root_for(&self.config, self.config_path.as_deref())
    }

    pub(crate) fn resolve_workspaces_root_for(
        config: &JinraiConfig,
        config_path: Option<&std::path::Path>,
    ) -> PathBuf {
        let os_default = default_workspaces_root();
        let cfg_raw = config.workspace.root_dir.trim();
        let cfg_path = if cfg_raw.is_empty() {
            os_default.clone()
        } else {
            expand_tilde_path(cfg_raw)
        };
        #[cfg(test)]
        if cfg_path == os_default
            && let Some(cp) = config_path
            && let Some(parent) = cp.parent()
        {
            return parent.join("workspaces");
        }
        let _ = config_path;
        cfg_path
    }

    /// Ensures the active session has an attached workspace directory, automatically creating and
    /// attaching `<OS Documents>/jinrai/<session-slug>/` (mirroring `~/Pictures/jinrai/<session>/`).
    pub(crate) fn ensure_session_workspace_dir(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> Option<PathBuf> {
        if let Some(existing) = self.workspace.dir.clone() {
            return Some(existing);
        }
        let root = self.resolved_workspaces_root();
        let target = default_session_workspace_dir_in(&root, &self.active_session_name());
        if let Err(err) = std::fs::create_dir_all(&target) {
            self.status_text = SharedString::from(format!(
                "Could not create default session workspace: {err}"
            ));
            cx.notify();
            return None;
        }
        let canon = std::fs::canonicalize(&target).unwrap_or(target);
        let canon_str = canon.to_string_lossy().to_string();
        self.workspace.dir = Some(canon.clone());
        if let Some(s) = self
            .sessions
            .iter_mut()
            .find(|s| s.id == self.active_session_id)
        {
            s.workspace_dir = Some(canon_str.clone());
        }
        if let Some(win) = window {
            self.workspace.dir_input.update(cx, |inp, cx| {
                inp.set_value(canon_str.clone(), win, cx);
            });
        }
        let _ = self.store.update_session_workspace(
            &self.active_session_id,
            Some(&canon_str),
            self.layout.doc_col_open,
            self.workspace.active_doc.as_deref(),
        );
        self.refresh_workspace_files();
        self.refresh_pinned_context_cache();
        self.trigger_workspace_index_sync(cx);
        self.refresh_predictive_sources();
        Some(canon)
    }

    pub(crate) fn create_default_session_workspace(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = self.resolved_workspaces_root();
        self.create_session_workspace_in_dir(&root, window, cx);
    }


    pub(crate) fn tag_workspace_file_into_prompt(
        &mut self,
        rel: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_workspace_doc(rel, Some(window), cx);
        let cur = self.prompt.input.read(cx).value().to_string();
        let tag = format!("`{rel}`");
        if !cur.contains(&tag) {
            let next = if cur.is_empty() {
                format!("{tag} ")
            } else if cur.ends_with(char::is_whitespace) {
                format!("{cur}{tag} ")
            } else {
                format!("{cur} {tag} ")
            };
            let end = next.len();
            self.prompt.input.update(cx, |ed, cx| {
                ed.set_value(next, window, cx);
                ed.set_selections(vec![(end..end, false)], cx);
            });
            self.on_prompt_changed(cx);
        }
        self.status_text = SharedString::from(format!(
            "Tagged {rel} in prompt & preloaded in Document column"
        ));
        cx.notify();
    }


    pub(crate) fn clear_doc_panel(
        &mut self,
        close_panel: bool,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        self.workspace.active_doc = None;
        self.clear_pending_ws_approvals();
        self.workspace.editing_file = None;
        self.workspace.editing_snippet = None;
        self.doc.active_table = None;
        self.doc.active_table_error = None;
        self.doc.pending_table_action = None;
        self.doc.active_table_sheet = 0;
        self.doc.active_table_selected_col = None;
        self.doc.active_table_selected_row = None;
        self.doc.active_table_selected_cell = None;
        self.doc.active_table_editor = None;
        self.doc.active_table_page = 0;
        self.doc.active_table_loading = false;
        self.doc.active_structured = None;
        self.doc.active_structured_node = None;
        self.doc.active_structured_page = 0;
        self.doc.active_md_tree = MarkdownTree::default();
        self.doc.active_md_node = None;
        self.doc.active_md_sections.clear();
        self.doc.active_md_section = None;
        self.doc.active_md_para = None;
        self.doc.active_md_sent = None;
        self.doc.active_md_word = None;
        self.doc.active_pdf = None;
        self.doc.active_pdf_page = 0;
        self.doc.active_pdf_loading = false;
        self.doc.active_pdf_page_image = None;
        self.doc.active_html = None;
        self.doc.active_html_section = None;
        self.doc.active_word = None;
        self.doc.active_word_section = None;
        self.doc.active_deck = None;
        self.doc.active_deck_slide = 0;
        self.doc.active_deck_loading = false;
        self.doc.title = SharedString::from("No document open");
        self.doc.content = SharedString::from("");
        self.sync_doc_views(window, cx);
        if close_panel && self.layout.doc_col_open {
            self.layout.doc_col_open = false;
            self.persist_session_layout();
        }
        self.refresh_predictive_sources();
    }


    pub(crate) fn attach_workspace_from_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.workspace.dir_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            self.status_text = SharedString::from("Enter a folder path to attach as Workspace");
            cx.notify();
            return;
        }
        let path = Self::expand_user_path(&raw);
        if !path.exists()
            && let Err(err) = std::fs::create_dir_all(&path)
        {
            self.status_text = SharedString::from(format!("Could not create folder: {err}"));
            cx.notify();
            return;
        }
        match path.canonicalize() {
            Ok(canon) if canon.is_dir() => {
                let canon_str = canon.to_string_lossy().to_string();
                self.workspace.dir = Some(canon);
                self.workspace.dir_input.update(cx, |inp, cx| {
                    inp.set_value(canon_str.clone(), window, cx);
                });
                self.refresh_workspace_files();
                self.workspace.disk_conflict_file = None;
                self.refresh_pinned_context_cache();
                self.trigger_workspace_index_sync(cx);
                if let Some(first) = self.workspace.files.first().map(|f| f.rel.clone()) {
                    self.layout.doc_col_open = true;
                    self.open_workspace_doc(&first, Some(window), cx);
                    self.persist_session_layout();
                } else {
                    self.clear_doc_panel(true, Some(window), cx);
                    self.persist_active_workspace();
                }
                self.refresh_predictive_sources();
                self.workspace.panel_open = false;
                self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                self.status_text = SharedString::from(format!(
                    "Attached workspace: {} ({} files)",
                    canon_str,
                    self.workspace.files.len()
                ));
            }
            Ok(_) => {
                self.status_text = SharedString::from("Workspace path must be a folder");
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Invalid workspace path: {err}"));
            }
        }
        cx.notify();
    }


    pub(crate) fn detach_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.workspace.dir = None;
        self.workspace.files.clear();
        self.workspace.file_stamps.clear();
        self.workspace.disk_conflict_file = None;
        self.workspace.pinned_resolved.clear();
        self.workspace.dir_input.update(cx, |inp, cx| {
            inp.set_value("", window, cx);
        });
        self.refresh_workspace_files();
        self.clear_doc_panel(true, Some(window), cx);
        self.persist_active_workspace();
        self.refresh_predictive_sources();
        self.status_text = SharedString::from("Detached session workspace");
        cx.notify();
    }


    pub(crate) fn set_workspace_mode(&mut self, mode: WorkspaceMode, cx: &mut Context<Self>) {
        self.workspace.mode = mode;
        let mode_str = match mode {
            WorkspaceMode::Approval => "approval",
            WorkspaceMode::Yolo => "yolo",
        };
        let _ = self
            .store
            .update_session_workspace_mode(&self.active_session_id, mode_str);
        if let Some(s) = self
            .sessions
            .iter_mut()
            .find(|s| s.id == self.active_session_id)
        {
            s.workspace_mode = mode_str.to_string();
        }
        self.status_text = SharedString::from(match mode {
            WorkspaceMode::Approval => "Workspace mode: Approval / Diff (review every LLM edit)",
            WorkspaceMode::Yolo => "Workspace mode: YOLO (direct writes with rolling backups)",
        });
        cx.notify();
    }


    pub(crate) fn create_ws_file_from_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.workspace.dir.clone() else {
            self.status_text = SharedString::from("Attach a Workspace folder first");
            cx.notify();
            return;
        };
        let name = self.workspace.new_name_input.read(cx).value().trim().to_string();
        match create_empty_workspace_files(&root, &name) {
            Ok(created) => {
                self.workspace.new_name_input
                    .update(cx, |inp, cx| inp.set_value("", window, cx));
                self.refresh_workspace_files();
                if let Some(first) = created.first() {
                    self.open_workspace_doc(first, Some(window), cx);
                }
                self.refresh_predictive_sources();
                if created.len() == 1 {
                    self.status_text =
                        SharedString::from(format!("Created empty file '{}'", created[0]));
                } else {
                    self.status_text = SharedString::from(format!(
                        "Created {} files: {}",
                        created.len(),
                        created.join(", ")
                    ));
                }
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Create file failed: {err}"));
            }
        }
        cx.notify();
    }


    /// Preloads a session's saved active workspace document without forcing the Document panel open
    /// (respecting the session's persisted `doc_col_open` / `workspace_pane_open` visibility).
    pub(crate) fn restore_workspace_doc(
        &mut self,
        rel: &str,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.workspace.dir.clone() else {
            return;
        };
        if is_table_path(std::path::Path::new(rel)) {
            self.load_table_workspace_doc(rel, false, window, cx);
            return;
        }
        if is_pdf_path(std::path::Path::new(rel)) {
            self.load_pdf_workspace_doc(rel, false, window, cx);
            return;
        }
        if is_html_path(std::path::Path::new(rel)) {
            self.load_html_workspace_doc(rel, false, window, cx);
            return;
        }
        if is_word_doc_path(std::path::Path::new(rel)) {
            self.load_word_workspace_doc(rel, false, window, cx);
            return;
        }
        if is_deck_path(std::path::Path::new(rel)) {
            self.load_deck_workspace_doc(rel, false, window, cx);
            return;
        }
        if let Ok((norm_rel, content)) = read_workspace_file(&root, rel) {
            self.doc.active_table = None;
            self.doc.active_table_error = None;
            self.doc.pending_table_action = None;
            self.doc.active_table_loading = false;
            self.doc.active_pdf = None;
            self.doc.active_pdf_loading = false;
            self.doc.active_pdf_page_image = None;
            self.doc.active_html = None;
            self.doc.active_html_section = None;
            self.doc.active_word = None;
            self.doc.active_word_section = None;
            self.doc.active_deck = None;
            self.doc.active_deck_loading = false;
            self.refresh_active_structured_from_doc(&norm_rel, &content);
            self.workspace.active_doc = Some(norm_rel.clone());
            self.doc.title = SharedString::from(norm_rel);
            self.doc.content = SharedString::from(content);
            self.sync_doc_views(window, cx);
            self.refresh_predictive_sources();
        }
    }


    pub(crate) fn open_workspace_doc(
        &mut self,
        rel: &str,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.workspace.dir.clone() else {
            return;
        };
        if is_table_path(std::path::Path::new(rel)) {
            self.load_table_workspace_doc(rel, true, window, cx);
            return;
        }
        if is_pdf_path(std::path::Path::new(rel)) {
            self.load_pdf_workspace_doc(rel, true, window, cx);
            return;
        }
        if is_html_path(std::path::Path::new(rel)) {
            self.load_html_workspace_doc(rel, true, window, cx);
            return;
        }
        if is_word_doc_path(std::path::Path::new(rel)) {
            self.load_word_workspace_doc(rel, true, window, cx);
            return;
        }
        if is_deck_path(std::path::Path::new(rel)) {
            self.load_deck_workspace_doc(rel, true, window, cx);
            return;
        }
        match read_workspace_file(&root, rel) {
            Ok((norm_rel, content)) => {
                self.doc.active_table = None;
                self.doc.active_table_error = None;
                self.doc.pending_table_action = None;
                self.doc.active_table_sheet = 0;
                self.doc.active_table_selected_col = None;
                self.doc.active_table_selected_row = None;
                self.doc.active_table_page = 0;
                self.doc.active_table_loading = false;
                self.doc.table_filter_open = false;
                self.doc.table_filter_query.clear();
                self.doc.table_sort = None;
                self.doc.table_chart_open = false;
                self.doc.history_open = false;
                self.doc.history_diff_preview = None;
                self.doc.active_pdf = None;
                self.doc.active_pdf_loading = false;
                self.doc.active_pdf_page_image = None;
                self.doc.active_html = None;
                self.doc.active_html_section = None;
                self.doc.active_word = None;
                self.doc.active_word_section = None;
                self.doc.active_deck = None;
                self.doc.active_deck_loading = false;
                let switching_doc =
                    self.workspace.active_doc.as_deref() != Some(norm_rel.as_str());
                // In Zen mode, smoothly auto-save any dirty edits to the previous chapter before switching.
                if self.layout.zen_mode
                    && let Some(prev_rel) = self.workspace.editing_file.clone()
                    && prev_rel != norm_rel
                {
                    let cur_txt = self.prompt.input.read(cx).value().to_string();
                    if cur_txt != self.doc.content.as_ref() {
                        let _ = write_workspace_file(&root, &prev_rel, &cur_txt, true);
                        self.refresh_workspace_files();
                    }
                }
                self.workspace.active_doc = Some(norm_rel.clone());
                self.doc.title = SharedString::from(norm_rel.clone());
                // Strictly preserve Depth 0 (Files) when cycling across documents; only clamp
                // deeper stale depths (>1) back to Depth 1 when switching files at Depth 1+.
                if switching_doc && self.workspace.dataspace_depth > 1 {
                    self.workspace.dataspace_depth = 1;
                }
                self.refresh_active_structured_from_doc(&norm_rel, &content);
                if switching_doc {
                    self.doc.active_md_node = None;
                    self.doc.active_md_section = None;
                    self.doc.active_md_para = None;
                    self.doc.active_md_sent = None;
                    self.doc.active_md_word = None;
                    self.reset_doc_md_scroll(cx);
                }
                self.refresh_active_md_sections(&norm_rel, &content);
                self.doc.content = SharedString::from(content.clone());
                if !self.layout.zen_mode {
                    self.layout.doc_col_open = true;
                }
                self.clear_pending_ws_approvals();
                self.persist_active_workspace();
                if self.layout.zen_mode {
                    if self.workspace.editing_file.is_none() {
                        self.workspace.edit_saved_draft = self.prompt.input.read(cx).value().to_string();
                        self.layout.zen_auto_opened_doc = true;
                    }
                    self.workspace.editing_file = Some(norm_rel.clone());
                    if let Some(win) = window {
                        self.prompt.input.update(cx, |ed, cx| {
                            ed.set_value(content, win, cx);
                        });
                        self.sync_doc_views(Some(win), cx);
                    } else {
                        self.sync_doc_views(None, cx);
                    }
                    self.status_text = SharedString::from(format!("Shosai: {norm_rel}"));
                } else {
                    self.sync_doc_views(window, cx);
                    self.status_text = SharedString::from(format!("Viewing {norm_rel}"));
                }
                self.refresh_predictive_sources();
                if self.workspace.editing_file.is_none() {
                    self.on_prompt_changed(cx);
                }
                cx.notify();
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Cannot read '{rel}': {err}"));
                cx.notify();
            }
        }
    }


    pub(crate) fn cycle_workspace_doc(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        if self.workspace.files.is_empty() {
            self.refresh_workspace_files();
        }
        if self.workspace.files.is_empty() {
            self.status_text = SharedString::from("No files in active Workspace");
            cx.notify();
            return;
        }
        let len = self.workspace.files.len() as isize;
        let cur = self
            .workspace.active_doc
            .as_deref()
            .and_then(|a| self.workspace.files.iter().position(|f| f.rel == a))
            .map(|i| i as isize)
            .unwrap_or(0);
        let next = ((cur + delta) % len + len) % len;
        let rel = self.workspace.files[next as usize].rel.clone();
        let keep_depth_zero = self.workspace.dataspace_depth == 0;
        self.open_workspace_doc(&rel, Some(window), cx);
        if keep_depth_zero {
            self.workspace.dataspace_depth = 0;
            self.doc.active_structured_node = None;
            self.doc.active_md_node = None;
            self.doc.active_md_section = None;
            self.doc.active_md_para = None;
            self.doc.active_md_sent = None;
            self.doc.active_md_word = None;
            self.doc.active_html_section = None;
            self.doc.active_word_section = None;
            self.doc.active_table_selected_cell = None;
            self.doc.active_table_selected_row = None;
            self.doc.active_table_selected_col = None;
            self.status_text = SharedString::from(sc_hint(format!(
                "Depth 0 (Files): {rel} — Alt+←/→ cycles files • Alt+↓ enters document"
            )));
            cx.notify();
        }
    }


    pub(crate) fn run_workspace_export(
        &mut self,
        format: ExportFormat,
        raw_arg: &str,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> Result<String, String> {
        let Some(root) = self.workspace.dir.clone() else {
            let msg = "Attach a Workspace folder (Alt+W) first to export".to_string();
            self.status_text = SharedString::from(msg.clone());
            cx.notify();
            return Err(msg);
        };
        let req = parse_export_args(raw_arg, format);
        if self.doc.active_pdf.is_some()
            && !req.compile_all
            && req.source_rel.is_none()
        {
            let msg = format!(
                "Active file is already a PDF — open a .md/.csv/.xlsx/.json/.yaml/.toml/.xml/.html/.pptx/.odp file, or run `/export-{} all`",
                format.ext()
            );
            self.status_text = SharedString::from(msg.clone());
            cx.notify();
            return Err(msg);
        }
        let active_rel = self
            .workspace.editing_file
            .clone()
            .or_else(|| self.workspace.active_doc.clone());

        match export_workspace_document(&root, active_rel.as_deref(), &req, format) {
            Ok(outcome) => {
                self.refresh_workspace_files();
                self.refresh_predictive_sources();
                self.open_workspace_doc(&outcome.output_rel, window, cx);
                let size_str = if outcome.bytes >= 1024 {
                    format!("{:.1} KiB", outcome.bytes as f64 / 1024.0)
                } else {
                    format!("{} B", outcome.bytes)
                };
                let pages_part = if format == ExportFormat::Pdf {
                    format!(
                        "{} page{} • ",
                        outcome.pages,
                        if outcome.pages == 1 { "" } else { "s" }
                    )
                } else {
                    String::new()
                };
                let msg = format!(
                    "Exported {} ({} • {pages_part}{size_str} • {:.1} ms) → {}",
                    outcome.format.label(),
                    outcome.preset.label(),
                    outcome.elapsed_ms,
                    outcome.output_rel
                );
                self.status_text = SharedString::from(msg.clone());
                cx.notify();
                Ok(msg)
            }
            Err(err) => {
                let msg = format!("{} export failed: {err}", format.label());
                self.status_text = SharedString::from(msg.clone());
                cx.notify();
                Err(msg)
            }
        }
    }


    pub(crate) fn export_active_table_quick(&mut self, to_xlsx: bool, cx: &mut Context<Self>) {
        let Some(root) = self.workspace.dir.clone() else {
            return;
        };
        let Some(wb) = self.doc.active_table.as_ref().cloned() else {
            return;
        };
        let stem = std::path::Path::new(&wb.rel_path)
            .with_extension("")
            .to_string_lossy()
            .to_string();
        let out_rel = if to_xlsx {
            format!("{stem}.xlsx")
        } else {
            format!("{stem}.csv")
        };
        match export_workbook_to_path(&root, &out_rel, &wb, self.doc.active_table_sheet) {
            Ok((written_rel, bytes)) => {
                self.refresh_workspace_files();
                self.refresh_predictive_sources();
                self.status_text = SharedString::from(format!(
                    "Exported table -> {written_rel} ({:.1} KiB)",
                    bytes as f64 / 1024.0
                ));
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Table export failed: {err}"));
            }
        }
        cx.notify();
    }


    pub(crate) fn open_active_ws_doc_external(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.workspace.dir.clone() else {
            return;
        };
        let target_rel = self
            .workspace.editing_file
            .clone()
            .or_else(|| self.workspace.active_doc.clone());
        let Some(rel) = target_rel else {
            return;
        };
        if let Ok((abs, _)) = resolve_workspace_path(&root, &rel, false) {
            open_external_target(&format!("file://{}", abs.display()));
            self.status_text = SharedString::from(format!("Opened {}", abs.display()));
            cx.notify();
        }
    }


    /// Maximum line count opened directly as a full raw file on broken-document fallback;
    /// larger files open a ±15 line raw window spliced back cleanly by line numbers.
    pub(crate) const RAW_FULL_FILE_LINE_THRESHOLD: usize = 250;

    /// Returns the byte offset of the start of 1-based line `target_line` in `text`.
    pub(crate) fn byte_offset_of_line(text: &str, target_line: usize) -> usize {
        if target_line <= 1 {
            return 0;
        }
        let mut cur = 1usize;
        for (idx, b) in text.bytes().enumerate() {
            if b == b'\n' {
                cur += 1;
                if cur == target_line {
                    return (idx + 1).min(text.len());
                }
            }
        }
        text.len()
    }

    /// Replaces 1-based inclusive `[start_line..=end_line]` in `original` with `replacement`,
    /// preserving surrounding lines and trailing newline behavior.
    pub(crate) fn splice_raw_line_range(
        original: &str,
        start_line: usize,
        end_line: usize,
        replacement: &str,
    ) -> String {
        let had_crlf = original.contains("\r\n");
        let eol = if had_crlf { "\r\n" } else { "\n" };
        let had_trailing_nl = original.ends_with('\n');
        let orig_lines: Vec<&str> = original.lines().collect();
        if orig_lines.is_empty() {
            return replacement.to_string();
        }
        let s_idx = start_line.saturating_sub(1).min(orig_lines.len());
        let e_idx = end_line.min(orig_lines.len()).max(s_idx);
        let repl_clean = replacement.replace("\r\n", "\n");
        let repl_trimmed = repl_clean.strip_suffix('\n').unwrap_or(&repl_clean);
        let mut out_lines: Vec<&str> = Vec::with_capacity(orig_lines.len() + 8);
        out_lines.extend_from_slice(&orig_lines[..s_idx]);
        if !repl_trimmed.is_empty() || replacement.is_empty() {
            if !replacement.is_empty() {
                out_lines.extend(repl_trimmed.split('\n'));
            }
        }
        if e_idx < orig_lines.len() {
            out_lines.extend_from_slice(&orig_lines[e_idx..]);
        }
        let mut joined = out_lines.join(eol);
        if had_trailing_nl && !joined.ends_with('\n') {
            joined.push_str(eol);
        }
        joined
    }

    pub(crate) fn start_edit_ws_file_in_prompt(
        &mut self,
        rel_opt: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.start_edit_ws_file_at_line_in_prompt(rel_opt, None, window, cx);
    }

    /// Opens the full active workspace file in the Prompt editor, optionally placing the caret
    /// directly on 1-based `focus_line`. Broken text tables (`.csv`/`.tsv`) automatically fall
    /// through to raw text editing so formatting errors can be repaired in place.
    pub(crate) fn start_edit_ws_file_at_line_in_prompt(
        &mut self,
        rel_opt: Option<String>,
        focus_line: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.llm.busy {
            return;
        }
        if let Some(te) = self.doc.active_table_editor.clone()
            && (rel_opt.is_none() || rel_opt.as_deref() == Some(te.rel_path.as_str()))
        {
            if !self.table_editor_is_dirty(cx) {
                self.cancel_table_editor(Some(window), cx);
                self.status_text = SharedString::from(format!(
                    "Closed table editor for {} (no changes)",
                    te.rel_path
                ));
            } else {
                self.status_text = SharedString::from(format!(
                    "Unsaved table edits in {} — press Ctrl+Enter to commit or Ctrl+L to discard",
                    te.rel_path
                ));
            }
            cx.notify();
            return;
        }
        if let Some(active_edit) = self.workspace.editing_file.clone()
            && self.workspace.editing_snippet.is_none()
            && focus_line.is_none()
            && (rel_opt.is_none() || rel_opt.as_deref() == Some(active_edit.as_str()))
        {
            let cur_text = self.prompt.input.read(cx).value().to_string();
            if cur_text == self.workspace.edit_original_content {
                self.workspace.editing_file = None;
                self.workspace.editing_snippet = None;
                self.workspace.edit_original_content.clear();
                let restored = std::mem::take(&mut self.workspace.edit_saved_draft);
                self.prompt.input.update(cx, |ed, cx| {
                    ed.set_value(restored, window, cx);
                    ed.focus(window, cx);
                });
                self.open_workspace_doc(&active_edit, Some(window), cx);
                self.status_text = SharedString::from(format!(
                    "Closed editor for {active_edit} (no changes)"
                ));
            } else {
                self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                self.status_text = SharedString::from(format!(
                    "Unsaved changes in {active_edit} — press Ctrl+Enter to commit or Ctrl+L to clear and discard changes"
                ));
            }
            cx.notify();
            return;
        }
        let Some(root) = self.workspace.dir.clone() else {
            self.status_text = SharedString::from("Attach a Workspace folder first (Alt+W)");
            cx.notify();
            return;
        };
        let rel = rel_opt
            .or_else(|| self.workspace.active_doc.clone())
            .or_else(|| self.workspace.files.first().map(|f| f.rel.clone()));
        let Some(rel) = rel else {
            self.status_text = SharedString::from("No Workspace file to edit — create one first");
            cx.notify();
            return;
        };
        if is_table_path(std::path::Path::new(&rel)) {
            if self
                .workspace.active_doc
                .as_deref()
                .map(|cur| !cur.eq_ignore_ascii_case(&rel))
                .unwrap_or(true)
            {
                self.open_workspace_doc(&rel, Some(window), cx);
            }
            if let Some(wb) = self.doc.active_table.as_ref() {
                if wb.kind.is_writable() {
                    let norm = wb.rel_path.clone();
                    self.start_table_editor_in_prompt(&norm, window, cx);
                } else {
                    self.status_text = SharedString::from(format!(
                        "{} is read-only ({}) — export to .xlsx or .csv first (`/table export out.xlsx`)",
                        wb.rel_path,
                        wb.kind.label()
                    ));
                    cx.notify();
                }
                return;
            } else if self.doc.active_table_loading {
                self.doc.pending_table_action = Some(PendingTableAction::OpenEditor);
                self.status_text = SharedString::from(
                    "Loading table off-thread — Prompt Table Editor will open automatically…",
                );
                cx.notify();
                return;
            } else if is_binary_workspace_path(std::path::Path::new(&rel)) {
                let msg = self.doc.active_table_error.clone().unwrap_or_else(|| {
                    format!("Could not load table '{rel}' for editing")
                });
                self.status_text = SharedString::from(msg);
                cx.notify();
                return;
            }
            // Broken text table (`.csv` / `.tsv`) with a parse error falls through to raw text editing below!
        }
        if is_readonly_doc_path(std::path::Path::new(&rel)) {
            self.status_text = SharedString::from(
                "PDF, HTML & Slide Deck files are read-only — use prompts to summarize, critique, cite pages/slides, or extract into a new .md/.csv file",
            );
            cx.notify();
            return;
        }
        match read_workspace_file(&root, &rel) {
            Ok((norm_rel, content)) => {
                if self.workspace.editing_file.is_none() {
                    self.workspace.edit_saved_draft = self.prompt.input.read(cx).value().to_string();
                }
                self.prompt.editing_turn = None;
                self.clear_pending_ws_approvals();
                self.workspace.panel_open = false;
                self.workspace.editing_file = Some(norm_rel.clone());
                self.workspace.editing_snippet = None;
                self.workspace.edit_original_content = content.clone();
                self.workspace.active_doc = Some(norm_rel.clone());
                self.layout.doc_col_open = true;
                self.doc.title = SharedString::from(norm_rel.clone());
                self.refresh_active_structured_from_doc(&norm_rel, &content);
                self.refresh_active_md_sections(&norm_rel, &content);
                self.doc.content = SharedString::from(content.clone());
                let caret_off = focus_line.map(|ln| Self::byte_offset_of_line(&content, ln));
                self.prompt.input.update(cx, |ed, cx| {
                    ed.set_value(content, window, cx);
                    if let Some(off) = caret_off {
                        ed.set_selections(vec![(off..off, false)], cx);
                    }
                    ed.focus(window, cx);
                });
                self.persist_active_workspace();
                self.sync_doc_views(Some(window), cx);
                self.status_text = SharedString::from(if let Some(ln) = focus_line {
                    format!(
                        "Editing {norm_rel} (line {ln}) — Ctrl+Enter commits • Alt+E / Ctrl+L closes • Vim :w / :wq"
                    )
                } else {
                    format!(
                        "Editing {norm_rel} — Ctrl+Enter commits • Alt+E / Ctrl+L closes • Vim :w / :wq"
                    )
                });
                cx.notify();
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Edit failed: {err}"));
                cx.notify();
            }
        }
    }

    /// Raw text edit fallback for broken/malformed documents (syntax errors or unindexed lines):
    /// - Files with `<= 250` lines open the full file in Prompt with caret placed at `center_line`.
    /// - Larger files open a `±radius` line window spliced back cleanly by exact line numbers.
    pub(crate) fn start_edit_ws_line_range_in_prompt(
        &mut self,
        rel: &str,
        center_line: usize,
        radius: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.llm.busy {
            return;
        }
        let Some(root) = self.workspace.dir.clone() else {
            self.status_text = SharedString::from("Attach a Workspace folder first (Alt+W)");
            cx.notify();
            return;
        };
        if is_readonly_doc_path(std::path::Path::new(rel))
            || is_binary_workspace_path(std::path::Path::new(rel))
        {
            self.status_text = SharedString::from(format!("Cannot raw-edit binary/read-only file '{rel}'"));
            cx.notify();
            return;
        }
        let Ok((norm_rel, content)) = read_workspace_file(&root, rel) else {
            self.status_text = SharedString::from(format!("Could not read '{rel}' for raw edit"));
            cx.notify();
            return;
        };
        let all_lines: Vec<&str> = content.lines().collect();
        let total_lines = all_lines.len().max(1);
        let clamped_center = center_line.clamp(1, total_lines);
        if total_lines <= Self::RAW_FULL_FILE_LINE_THRESHOLD {
            self.start_edit_ws_file_at_line_in_prompt(
                Some(norm_rel),
                Some(clamped_center),
                window,
                cx,
            );
            return;
        }
        let start_line = clamped_center.saturating_sub(radius).max(1);
        let end_line = (clamped_center + radius).min(total_lines);
        let snippet = all_lines[(start_line - 1)..end_line].join("\n");
        let caret_in_snip = Self::byte_offset_of_line(&snippet, clamped_center - start_line + 1);
        if self.workspace.editing_file.is_none() {
            self.workspace.edit_saved_draft = self.prompt.input.read(cx).value().to_string();
        }
        self.prompt.editing_turn = None;
        self.clear_pending_ws_approvals();
        self.workspace.panel_open = false;
        self.layout.doc_col_open = true;
        self.workspace.editing_file = Some(norm_rel.clone());
        self.workspace.editing_snippet = Some(ActiveSnippetEdit::LineRange {
            start_line,
            end_line,
        });
        self.workspace.edit_original_content = snippet.clone();
        self.prompt.input.update(cx, |ed, cx| {
            ed.set_value(snippet, window, cx);
            ed.set_selections(vec![(caret_in_snip..caret_in_snip, false)], cx);
            ed.focus(window, cx);
        });
        self.status_text = SharedString::from(format!(
            "Raw-editing {norm_rel} :: lines {start_line}-{end_line} (line {clamped_center}) — Ctrl+Enter splices back • Ctrl+L cancels"
        ));
        cx.notify();
    }


    pub(crate) fn start_edit_ws_snippet_in_prompt(
        &mut self,
        target_opt: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.llm.busy {
            return;
        }
        // Quick-undo toggle when pressing Alt+Shift+E again while already editing a snippet
        if let Some(active_snip) = self.workspace.editing_snippet.clone()
            && let Some(active_file) = self.workspace.editing_file.clone()
        {
            let active_lbl = active_snip.display_label(self.doc.active_table.as_ref());
            let same_target = target_opt.is_none()
                || target_opt.is_some_and(|t| t.trim().eq_ignore_ascii_case(&active_lbl));
            if same_target {
                let cur_text = self.prompt.input.read(cx).value().to_string();
                if cur_text == self.workspace.edit_original_content {
                    self.workspace.editing_file = None;
                    self.workspace.editing_snippet = None;
                    self.workspace.edit_original_content.clear();
                    let restored = std::mem::take(&mut self.workspace.edit_saved_draft);
                    self.prompt.input.update(cx, |ed, cx| {
                        ed.set_value(restored, window, cx);
                        ed.focus(window, cx);
                    });
                    self.status_text = SharedString::from(format!(
                        "Closed snippet editor for {active_file} :: {active_lbl} (no changes)"
                    ));
                } else {
                    self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
                    self.status_text = SharedString::from(format!(
                        "Unsaved snippet edits in {active_lbl} — press Ctrl+Enter to commit or Ctrl+L to discard"
                    ));
                }
                cx.notify();
                return;
            }
        }

        // 1. Structured Data (JSON / YAML / TOML / XML)
        if let Some(doc) = self.doc.active_structured.as_ref().cloned() {
            let err_line = match doc.validation {
                StructuredValidation::Invalid { line, .. } => Some(line),
                StructuredValidation::Valid { .. } => None,
            };
            let fallback_line = self
                .doc
                .active_structured_node
                .and_then(|i| doc.nodes.get(i))
                .map(|n| n.line_start)
                .or(err_line)
                .unwrap_or(1);
            // If the file currently has a syntax/formatting error, AST node splicing cannot fix
            // broken delimiters/indentation — fall back seamlessly to raw full-file (<=250 lines)
            // or a ±15 raw line-range window centered on the clicked/error line!
            if !doc.validation.is_valid() && target_opt.is_none() {
                self.start_edit_ws_line_range_in_prompt(&doc.rel_path, fallback_line, 15, window, cx);
                return;
            }
            let node = if let Some(tgt) = target_opt {
                doc.find_node_by_target(tgt).cloned()
            } else {
                self.doc.active_structured_node
                    .and_then(|i| doc.nodes.get(i))
                    .or_else(|| doc.nodes.first())
                    .cloned()
            };
            let Some(node) = node else {
                if target_opt.is_none() {
                    self.start_edit_ws_line_range_in_prompt(
                        &doc.rel_path,
                        fallback_line,
                        15,
                        window,
                        cx,
                    );
                    return;
                }
                self.status_text = SharedString::from(if let Some(tgt) = target_opt {
                    format!("No structural node matching '{tgt}' in {}", doc.rel_path)
                } else {
                    format!("No selectable structural node found in {}", doc.rel_path)
                });
                cx.notify();
                return;
            };
            if node.entry_start >= node.byte_end || node.byte_end > doc.raw.len() {
                self.start_edit_ws_line_range_in_prompt(&doc.rel_path, fallback_line, 15, window, cx);
                return;
            }
            let raw_snippet = doc.raw[node.entry_start..node.byte_end]
                .strip_suffix('\n')
                .unwrap_or(&doc.raw[node.entry_start..node.byte_end]);
            let snippet = maybe_pretty_format_yanked_snippet(raw_snippet, doc.format);

            if self.workspace.editing_file.is_none() {
                self.workspace.edit_saved_draft = self.prompt.input.read(cx).value().to_string();
            }
            self.prompt.editing_turn = None;
            self.clear_pending_ws_approvals();
            self.workspace.panel_open = false;
            self.layout.doc_col_open = true;
            self.workspace.editing_file = Some(doc.rel_path.clone());
            self.workspace.editing_snippet = Some(ActiveSnippetEdit::Structured(node.path.clone()));
            self.workspace.edit_original_content = snippet.clone();
            self.focus_structured_post_save(Some(&node.path), Some(node.line_start), cx);
            self.prompt.input.update(cx, |ed, cx| {
                ed.set_value(snippet, window, cx);
                ed.focus(window, cx);
            });
            self.status_text = SharedString::from(format!(
                "Editing snippet {} :: {} ({}) — Ctrl+Enter splices back • Alt+Shift+E / Ctrl+L cancels",
                doc.rel_path,
                node.path,
                node.line_span_label()
            ));
            cx.notify();
            return;
        }

        // 2. Tabular Data (CSV / TSV / Excel .xlsx) — extrapolates cells, rows, columns, and ranges to raw values & live formulas!
        if let Some(wb) = self.doc.active_table.as_ref().cloned() {
            if !wb.kind.is_writable() {
                self.status_text = SharedString::from(format!(
                    "{} is read-only ({}) — export to .xlsx or .csv first (`/table export out.xlsx`)",
                    wb.rel_path,
                    wb.kind.label()
                ));
                cx.notify();
                return;
            }
            // Bare worksheet name (`/yank Projections` or `/yank ["Q1 / Q2 Budget"]`) -> switch sheet & open Interactive Table Editor!
            if let Some(tgt) = target_opt {
                let bare_sheet = strip_file_anchor(tgt)
                    .trim()
                    .trim_start_matches("[\"")
                    .trim_end_matches("\"]")
                    .trim_matches('"')
                    .trim_end_matches(['/', '!', '.']);
                if let Some(sheet_idx) = wb.sheet_index_by_name(bare_sheet) {
                    self.doc.active_table_sheet = sheet_idx;
                    self.doc.active_table_page = 0;
                    self.doc.active_table_selected_col = None;
                    self.doc.active_table_selected_row = None;
                    self.start_table_editor_in_prompt(&wb.rel_path, window, cx);
                    return;
                }
            }
            let sheet_i = self
                .doc
                .active_table_sheet
                .min(wb.sheets.len().saturating_sub(1));
            let target = if let Some(tgt) = target_opt {
                parse_table_snippet_target(&wb, sheet_i, tgt)
            } else if let Some((r_idx, c_idx)) = self.doc.active_table_selected_cell {
                Some(TableSnippetTarget::Cell {
                    sheet_idx: sheet_i,
                    row_idx: Some(r_idx),
                    col_idx: c_idx,
                })
            } else if let Some(r_idx) = self.doc.active_table_selected_row {
                Some(TableSnippetTarget::Row {
                    sheet_idx: sheet_i,
                    row_idx: r_idx,
                })
            } else if let Some(c_idx) = self.doc.active_table_selected_col {
                Some(TableSnippetTarget::Column {
                    sheet_idx: sheet_i,
                    col_idx: c_idx,
                })
            } else {
                Some(TableSnippetTarget::Row {
                    sheet_idx: sheet_i,
                    row_idx: 0,
                })
            };
            let Some(target) = target else {
                let msg = target_opt
                    .and_then(crate::dataspace::zero_based_axis_hint)
                    .map(str::to_string)
                    .unwrap_or_else(|| {
                        format!(
                            "No cell/row/column matching '{}' in {} (try B2, row[1], column[1], column[B], or column[<header>])",
                            target_opt.unwrap_or(""),
                            wb.rel_path
                        )
                    });
                self.status_text = SharedString::from(msg);
                cx.notify();
                return;
            };
            let (label, snippet) = match extract_table_snippet(&wb, &target) {
                Ok(pair) => pair,
                Err(err) => {
                    self.status_text = SharedString::from(format!("Snippet extract failed: {err}"));
                    cx.notify();
                    return;
                }
            };
            if self.workspace.editing_file.is_none() {
                self.workspace.edit_saved_draft = self.prompt.input.read(cx).value().to_string();
            }
            self.prompt.editing_turn = None;
            self.clear_pending_ws_approvals();
            self.workspace.panel_open = false;
            self.layout.doc_col_open = true;
            self.doc.active_table_sheet = target.sheet_idx();
            let focus_r = target.focus_data_row(&wb);
            let focus_c = target.focus_col();
            if let Some(r) = focus_r {
                self.doc.active_table_selected_row = Some(r);
            }
            if let Some(c) = focus_c {
                self.doc.active_table_selected_col = Some(c);
            }
            match &target {
                TableSnippetTarget::Column { .. } => {
                    self.doc.active_table_axis_is_col = true;
                    self.doc.active_table_selected_row = None;
                    self.doc.active_table_selected_cell = None;
                    self.workspace.dataspace_depth = 2;
                }
                TableSnippetTarget::Row { .. } => {
                    self.doc.active_table_axis_is_col = false;
                    self.doc.active_table_selected_col = None;
                    self.doc.active_table_selected_cell = None;
                    self.workspace.dataspace_depth = 2;
                }
                TableSnippetTarget::Cell {
                    row_idx: Some(r),
                    col_idx,
                    ..
                } => {
                    self.doc.active_table_selected_cell = Some((*r, *col_idx));
                    self.workspace.dataspace_depth = 3;
                }
                _ => {}
            }
            self.scroll_table_row_col_into_view(focus_r, focus_c, true);
            self.workspace.editing_file = Some(wb.rel_path.clone());
            self.workspace.editing_snippet = Some(ActiveSnippetEdit::Table(target));
            self.workspace.edit_original_content = snippet.clone();
            self.prompt.input.update(cx, |ed, cx| {
                ed.set_value(snippet, window, cx);
                ed.focus(window, cx);
            });
            self.status_text = SharedString::from(format!(
                "Editing table snippet {} :: {} — Ctrl+Enter writes back (raw values & =formulas) • Alt+Shift+E / Ctrl+L cancels",
                wb.rel_path, label
            ));
            cx.notify();
            return;
        }

        // 3. Read-Only PDF, HTML, Word/ODT & Slide Deck guard
        if self.doc.active_pdf.is_some()
            || self.doc.active_html.is_some()
            || self.doc.active_word.is_some()
            || self.doc.active_deck.is_some()
        {
            self.status_text = SharedString::from(
                "PDF, HTML, Word/ODT & Slide Deck files are read-only — use `/go` to navigate, or click Edit as .md copy",
            );
            cx.notify();
            return;
        }

        // 4. Markdown / Prose Documents (Hierarchical MarkdownTree node, sentence/word, or prose range plucking!)
        if let Some(rel) = self.workspace.active_doc.clone() {
            if self.doc.active_md_tree.is_empty() {
                let raw_doc = self.doc.content.clone();
                self.refresh_active_md_sections(&rel, raw_doc.as_ref());
            }
            // 4a. Multi-paragraph range (`para[1..2]`) falls back to legacy MarkdownProse range slicer
            let explicit_multi_para: Option<MarkdownProseQuery> = target_opt
                .and_then(DataspaceAddress::parse)
                .map(|a| a.to_markdown_prose_query())
                .filter(|pq| pq.para_range.is_some_and(|(a, b)| a != b));
            if let Some(pq) = explicit_multi_para {
                let sec = pq.section.as_deref().and_then(|sq| {
                    find_markdown_section(&self.doc.active_md_sections, sq).cloned()
                });
                let raw_str = self.doc.content.to_string();
                let Some((bs, be, snippet)) = extract_markdown_prose_slice(
                    &raw_str,
                    sec.as_ref(),
                    pq.para_range,
                    pq.sent_range,
                    pq.word_range,
                ) else {
                    self.status_text = SharedString::from(format!(
                        "No matching paragraph/sentence/word slice in {rel}"
                    ));
                    cx.notify();
                    return;
                };
                if self.workspace.editing_file.is_none() {
                    self.workspace.edit_saved_draft = self.prompt.input.read(cx).value().to_string();
                }
                self.prompt.editing_turn = None;
                self.clear_pending_ws_approvals();
                self.workspace.panel_open = false;
                self.layout.doc_col_open = true;
                let edit_kind = ActiveSnippetEdit::MarkdownProse {
                    section_slug: sec.as_ref().map(|s| s.slug.clone()),
                    para_range: pq.para_range,
                    sent_range: pq.sent_range,
                    word_range: pq.word_range,
                    byte_start: bs,
                    byte_end: be,
                };
                let lbl = edit_kind.display_label(None);
                self.workspace.editing_file = Some(rel.clone());
                self.workspace.editing_snippet = Some(edit_kind);
                self.workspace.edit_original_content = snippet.clone();
                self.prompt.input.update(cx, |ed, cx| {
                    ed.set_value(snippet, window, cx);
                    ed.focus(window, cx);
                });
                self.status_text = SharedString::from(format!(
                    "Editing prose {rel} :: {lbl} — Ctrl+Enter splices back • Ctrl+L cancels"
                ));
                cx.notify();
                return;
            }
            // 4b. Hierarchical MarkdownTree node (or sentence/word inside a leaf Paragraph/ListItem)
            if !self.doc.active_md_tree.is_empty() {
                let resolved = if let Some(tgt) = target_opt {
                    self.doc.active_md_tree.resolve_with_prose_tail(tgt)
                } else {
                    self.doc
                        .active_md_node
                        .or_else(|| {
                            self.doc
                                .active_md_section
                                .and_then(|i| self.doc.active_md_sections.get(i))
                                .and_then(|sec| {
                                    self.doc
                                        .active_md_tree
                                        .nodes
                                        .iter()
                                        .find(|n| n.is_section() && n.line_start == sec.line_start)
                                        .map(|n| n.id)
                                })
                        })
                        .or_else(|| self.doc.active_md_tree.roots.first().copied())
                        .map(|id| {
                            (
                                id,
                                self.doc.active_md_sent.map(|s| (s, s)),
                                self.doc.active_md_word.map(|w| (w, w)),
                            )
                        })
                };
                let Some((node_id, sent_range, word_range)) = resolved else {
                    let msg = target_opt
                        .and_then(crate::dataspace::zero_based_axis_hint)
                        .map(str::to_string)
                        .unwrap_or_else(|| {
                            format!(
                                "No Markdown node matching '{}' in {rel}",
                                target_opt.unwrap_or("")
                            )
                        });
                    self.status_text = SharedString::from(msg);
                    cx.notify();
                    return;
                };
                let raw_str = self.doc.content.to_string();
                let Some((bs, be, snippet)) = self
                    .doc
                    .active_md_tree
                    .slice_for_node_target(node_id, sent_range, word_range, &raw_str)
                else {
                    self.status_text = SharedString::from(format!(
                        "No matching sentence/word slice in {rel}"
                    ));
                    cx.notify();
                    return;
                };
                let (base_path, line_span) = self
                    .doc
                    .active_md_tree
                    .get(node_id)
                    .map(|n| (n.path.clone(), n.line_span_label()))
                    .unwrap_or_else(|| (String::new(), String::new()));
                let mut full_path = base_path;
                if let Some((s1, s2)) = sent_range {
                    if s1 == s2 {
                        full_path.push_str(&format!(".sentence[{s1}]"));
                    } else {
                        full_path.push_str(&format!(".sentence[{s1}..{s2}]"));
                    }
                }
                if let Some((w1, w2)) = word_range {
                    if w1 == w2 {
                        full_path.push_str(&format!(".word[{w1}]"));
                    } else {
                        full_path.push_str(&format!(".word[{w1}..{w2}]"));
                    }
                }
                if self.workspace.editing_file.is_none() {
                    self.workspace.edit_saved_draft = self.prompt.input.read(cx).value().to_string();
                }
                self.prompt.editing_turn = None;
                self.clear_pending_ws_approvals();
                self.workspace.panel_open = false;
                self.layout.doc_col_open = true;
                self.select_md_node(Some(node_id), Some(window), cx);
                if let Some((s1, _)) = sent_range {
                    self.select_md_sent(Some(s1), Some(window), cx);
                }
                if let Some((w1, _)) = word_range {
                    self.select_md_word(Some(w1), Some(window), cx);
                }
                self.workspace.editing_file = Some(rel.clone());
                self.workspace.editing_snippet = Some(ActiveSnippetEdit::MarkdownNode {
                    path: full_path.clone(),
                    byte_start: bs,
                    byte_end: be,
                });
                self.workspace.edit_original_content = snippet.clone();
                self.prompt.input.update(cx, |ed, cx| {
                    ed.set_value(snippet, window, cx);
                    ed.focus(window, cx);
                });
                self.status_text = SharedString::from(format!(
                    "Editing {rel} :: {full_path} ({line_span}) — Ctrl+Enter splices back • Alt+Shift+E / Ctrl+L cancels"
                ));
                cx.notify();
                return;
            }
            self.status_text = SharedString::from(format!(
                "No Markdown blocks found in {rel} — press Alt+E to edit the full document"
            ));
            cx.notify();
            return;
        }

        self.status_text = SharedString::from(
            "Open a Workspace document first (Ctrl+P) to yank a snippet (Alt+Shift+E)",
        );
        cx.notify();
    }


    pub(crate) fn save_ws_file_from_prompt(
        &mut self,
        close_after: bool,
        discuss: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(rel) = self.workspace.editing_file.clone() else {
            return;
        };
        let Some(root) = self.workspace.dir.clone() else {
            return;
        };
        let new_content = self.prompt.input.read(cx).value().to_string();
        self.workspace.edit_commit_error = None;
        if let Some(active_snip) = self.workspace.editing_snippet.clone() {
            match active_snip {
                ActiveSnippetEdit::Structured(target_path) => {
                    let Some(fmt) = StructuredFormat::from_path(std::path::Path::new(&rel)) else {
                        self.status_text = SharedString::from(format!(
                            "Cannot splice snippet into unsupported file {rel}"
                        ));
                        cx.notify();
                        return;
                    };
                    let base_doc = match read_workspace_file(&root, &rel) {
                        Ok((norm_rel, disk_raw)) => {
                            analyze_structured_doc(&norm_rel, &disk_raw, fmt)
                        }
                        Err(err) => {
                            self.status_text = SharedString::from(format!("Read failed: {err}"));
                            cx.notify();
                            return;
                        }
                    };
                    let saved_line_start = base_doc
                        .find_node_by_target(&target_path)
                        .map(|n| n.line_start);
                    let splice = ProposedStructuredSplice {
                        rel_path: base_doc.rel_path.clone(),
                        target: Some(target_path.clone()),
                        line_range: None,
                        replacement: new_content.clone(),
                    };
                    let spliced_full = match apply_structured_splice(&base_doc, &splice) {
                        Ok((full_text, _)) => full_text,
                        Err(err) => {
                            let msg = format!("{err}");
                            self.workspace.edit_commit_error = Some(msg.clone());
                            self.status_text = SharedString::from(format!(
                                "Snippet splice blocked: {msg} — use Smart Fix, Open Full File, or Revert above"
                            ));
                            cx.notify();
                            return;
                        }
                    };
                    match write_workspace_file_with_source(
                        &root,
                        &rel,
                        &spliced_full,
                        true,
                        BackupSource::ManualEdit,
                    ) {
                        Ok((norm_rel, diff)) => {
                            self.doc.title = SharedString::from(norm_rel.clone());
                            self.refresh_active_structured_from_doc(&norm_rel, &spliced_full);
                            self.doc.content = SharedString::from(spliced_full);
                            self.sync_doc_views(Some(window), cx);
                            // If an XML attribute/key was renamed (e.g. id="CUST-88" -> id="CUST-80"),
                            // resolve the updated path at the same line so focus & repeat `:w` saves keep working!
                            let next_target_path = self
                                .doc.active_structured
                                .as_ref()
                                .and_then(|d| {
                                    if d.find_node_by_target(&target_path).is_some() {
                                        Some(target_path.clone())
                                    } else {
                                        saved_line_start
                                            .and_then(|ln| d.innermost_node_at_line(ln))
                                            .and_then(|idx| d.nodes.get(idx))
                                            .map(|n| n.path.clone())
                                    }
                                })
                                .unwrap_or_else(|| target_path.clone());
                            self.focus_structured_post_save(
                                Some(&next_target_path),
                                saved_line_start,
                                cx,
                            );
                            self.refresh_workspace_files();
                            self.refresh_predictive_sources();
                            if close_after {
                                self.workspace.editing_file = None;
                                self.workspace.editing_snippet = None;
                                self.workspace.edit_original_content.clear();
                                let next_prompt = if discuss {
                                    format!("{norm_rel}::{next_target_path} ")
                                } else {
                                    std::mem::take(&mut self.workspace.edit_saved_draft)
                                };
                                self.workspace.edit_saved_draft.clear();
                                self.set_prompt_text_at_end(next_prompt, true, window, cx);
                                self.status_text = SharedString::from(format!(
                                    "Spliced {norm_rel} :: {next_target_path} (+{} / -{})",
                                    diff.added, diff.removed
                                ));
                            } else {
                                self.workspace.editing_snippet =
                                    Some(ActiveSnippetEdit::Structured(next_target_path.clone()));
                                self.workspace.edit_original_content = new_content;
                                self.status_text = SharedString::from(format!(
                                    "Saved snippet {norm_rel} :: {next_target_path} (+{} / -{}) — still editing",
                                    diff.added, diff.removed
                                ));
                            }
                        }
                        Err(err) => {
                            self.status_text = SharedString::from(format!("Save failed: {err}"));
                        }
                    }
                }
                ActiveSnippetEdit::LineRange {
                    start_line,
                    end_line,
                } => {
                    let (norm_rel, disk_raw) = match read_workspace_file(&root, &rel) {
                        Ok(pair) => pair,
                        Err(err) => {
                            self.status_text = SharedString::from(format!("Read failed: {err}"));
                            cx.notify();
                            return;
                        }
                    };
                    let spliced_full =
                        Self::splice_raw_line_range(&disk_raw, start_line, end_line, &new_content);
                    match write_workspace_file_with_source(
                        &root,
                        &norm_rel,
                        &spliced_full,
                        true,
                        BackupSource::ManualEdit,
                    ) {
                        Ok((written_rel, diff)) => {
                            self.mark_workspace_self_write(&written_rel);
                            self.workspace.disk_conflict_file = None;
                            self.doc.title = SharedString::from(written_rel.clone());
                            self.refresh_active_structured_from_doc(&written_rel, &spliced_full);
                            self.refresh_active_md_sections(&written_rel, &spliced_full);
                            self.doc.content = SharedString::from(spliced_full);
                            if is_table_path(std::path::Path::new(&written_rel))
                                && !is_binary_workspace_path(std::path::Path::new(&written_rel))
                            {
                                self.open_workspace_doc(&written_rel, Some(window), cx);
                            } else {
                                self.sync_doc_views(Some(window), cx);
                            }
                            self.focus_structured_post_save(None, Some(start_line), cx);
                            self.refresh_workspace_files();
                            self.refresh_pinned_context_cache();
                            self.trigger_workspace_index_sync(cx);
                            self.refresh_predictive_sources();
                            let new_line_count = new_content.lines().count().max(1);
                            let next_end = start_line + new_line_count - 1;
                            if close_after {
                                self.workspace.editing_file = None;
                                self.workspace.editing_snippet = None;
                                self.workspace.edit_original_content.clear();
                                let next_prompt = if discuss {
                                    format!("{written_rel} ")
                                } else {
                                    std::mem::take(&mut self.workspace.edit_saved_draft)
                                };
                                self.workspace.edit_saved_draft.clear();
                                self.set_prompt_text_at_end(next_prompt, true, window, cx);
                                self.status_text = SharedString::from(format!(
                                    "Spliced {written_rel} :: lines {start_line}-{next_end} (+{} / -{})",
                                    diff.added, diff.removed
                                ));
                            } else {
                                self.workspace.editing_snippet = Some(ActiveSnippetEdit::LineRange {
                                    start_line,
                                    end_line: next_end,
                                });
                                self.workspace.edit_original_content = new_content;
                                self.status_text = SharedString::from(format!(
                                    "Saved {written_rel} :: lines {start_line}-{next_end} (+{} / -{}) — still editing",
                                    diff.added, diff.removed
                                ));
                            }
                        }
                        Err(err) => {
                            self.status_text = SharedString::from(format!("Save failed: {err}"));
                        }
                    }
                }
                ActiveSnippetEdit::MarkdownNode {
                    path,
                    byte_start,
                    byte_end,
                } => {
                    let (norm_rel, disk_raw) = match read_workspace_file(&root, &rel) {
                        Ok(pair) => pair,
                        Err(err) => {
                            self.status_text = SharedString::from(format!("Read failed: {err}"));
                            cx.notify();
                            return;
                        }
                    };
                    let fresh_tree = parse_markdown_tree(&disk_raw);
                    let resolved_fresh = fresh_tree.resolve_with_prose_tail(&path);
                    let orig_line_start = resolved_fresh
                        .and_then(|(nid, _, _)| fresh_tree.get(nid).map(|n| n.line_start));
                    let (bs, be) = resolved_fresh
                        .and_then(|(nid, sr, wr)| {
                            fresh_tree
                                .slice_for_node_target(nid, sr, wr, &disk_raw)
                                .map(|(s, e, _)| (s, e))
                        })
                        .unwrap_or((byte_start, byte_end));
                    let (spliced_full, _) = match splice_markdown_node(
                        &disk_raw,
                        &norm_rel,
                        bs,
                        be,
                        &new_content,
                    ) {
                        Ok(res) => res,
                        Err(err) => {
                            let msg = format!("{err}");
                            self.workspace.edit_commit_error = Some(msg.clone());
                            self.status_text =
                                SharedString::from(format!("Markdown splice failed: {msg}"));
                            cx.notify();
                            return;
                        }
                    };
                    match write_workspace_file(&root, &norm_rel, &spliced_full, true) {
                        Ok((written_rel, diff)) => {
                            self.doc.title = SharedString::from(written_rel.clone());
                            self.doc.content = SharedString::from(spliced_full.clone());
                            self.refresh_active_md_sections(&written_rel, &spliced_full);
                            let next_path = if let Some((nid, sr, wr)) =
                                self.doc.active_md_tree.resolve_with_prose_tail(&path)
                            {
                                self.select_md_node(Some(nid), Some(window), cx);
                                if let Some((s1, _)) = sr {
                                    self.select_md_sent(Some(s1), Some(window), cx);
                                }
                                if let Some((w1, _)) = wr {
                                    self.select_md_word(Some(w1), Some(window), cx);
                                }
                                path.clone()
                            } else if let Some(ls) = orig_line_start
                                && let Some(n) = self
                                    .doc
                                    .active_md_tree
                                    .nodes
                                    .iter()
                                    .find(|n| n.line_start == ls)
                            {
                                let nid = n.id;
                                let np = n.path.clone();
                                self.select_md_node(Some(nid), Some(window), cx);
                                np
                            } else {
                                self.sync_doc_views(Some(window), cx);
                                path.clone()
                            };
                            self.refresh_workspace_files();
                            self.refresh_predictive_sources();
                            let next_be =
                                bs + new_content.trim_end_matches(['\r', '\n']).len();
                            if close_after {
                                self.workspace.editing_file = None;
                                self.workspace.editing_snippet = None;
                                self.workspace.edit_original_content.clear();
                                let next_prompt = if discuss {
                                    format!("{written_rel}::{next_path} ")
                                } else {
                                    std::mem::take(&mut self.workspace.edit_saved_draft)
                                };
                                self.workspace.edit_saved_draft.clear();
                                self.set_prompt_text_at_end(next_prompt, true, window, cx);
                                self.status_text = SharedString::from(format!(
                                    "Spliced {written_rel} :: {next_path} (+{} / -{})",
                                    diff.added, diff.removed
                                ));
                            } else {
                                self.workspace.editing_snippet =
                                    Some(ActiveSnippetEdit::MarkdownNode {
                                        path: next_path.clone(),
                                        byte_start: bs,
                                        byte_end: next_be,
                                    });
                                self.workspace.edit_original_content = new_content;
                                self.status_text = SharedString::from(format!(
                                    "Saved {written_rel} :: {next_path} (+{} / -{}) — still editing",
                                    diff.added, diff.removed
                                ));
                            }
                        }
                        Err(err) => {
                            self.status_text = SharedString::from(format!("Save failed: {err}"));
                        }
                    }
                }
                ActiveSnippetEdit::MarkdownProse {
                    section_slug,
                    para_range,
                    sent_range,
                    word_range,
                    byte_start,
                    byte_end,
                } => {
                    let (norm_rel, disk_raw) = match read_workspace_file(&root, &rel) {
                        Ok(pair) => pair,
                        Err(err) => {
                            self.status_text = SharedString::from(format!("Read failed: {err}"));
                            cx.notify();
                            return;
                        }
                    };
                    let fresh_sections = index_markdown_sections(&disk_raw);
                    let fresh_sec = section_slug.as_deref().and_then(|sq| {
                        find_markdown_section(&fresh_sections, sq).cloned()
                    });
                    let (bs, be) = extract_markdown_prose_slice(
                        &disk_raw,
                        fresh_sec.as_ref(),
                        para_range,
                        sent_range,
                        word_range,
                    )
                    .map(|(s, e, _)| (s, e))
                    .unwrap_or((byte_start, byte_end));
                    let (spliced_full, _) = match splice_markdown_prose_slice(
                        &disk_raw,
                        &norm_rel,
                        bs,
                        be,
                        &new_content,
                    ) {
                        Ok(res) => res,
                        Err(err) => {
                            let msg = format!("{err}");
                            self.workspace.edit_commit_error = Some(msg.clone());
                            self.status_text = SharedString::from(format!("Prose splice failed: {msg}"));
                            cx.notify();
                            return;
                        }
                    };
                    let edit_lbl = ActiveSnippetEdit::MarkdownProse {
                        section_slug: section_slug.clone(),
                        para_range,
                        sent_range,
                        word_range,
                        byte_start: bs,
                        byte_end: be,
                    }
                    .display_label(None);
                    match write_workspace_file(&root, &norm_rel, &spliced_full, true) {
                        Ok((written_rel, diff)) => {
                            self.doc.title = SharedString::from(written_rel.clone());
                            self.doc.content = SharedString::from(spliced_full.clone());
                            self.refresh_active_md_sections(&written_rel, &spliced_full);
                            self.sync_doc_views(Some(window), cx);
                            self.refresh_workspace_files();
                            self.refresh_predictive_sources();
                            let next_be = bs + new_content.trim_end_matches(['\r', '\n']).len();
                            if close_after {
                                self.workspace.editing_file = None;
                                self.workspace.editing_snippet = None;
                                self.workspace.edit_original_content.clear();
                                let next_prompt = if discuss {
                                    format!("{written_rel}::{edit_lbl} ")
                                } else {
                                    std::mem::take(&mut self.workspace.edit_saved_draft)
                                };
                                self.workspace.edit_saved_draft.clear();
                                self.set_prompt_text_at_end(next_prompt, true, window, cx);
                                self.status_text = SharedString::from(format!(
                                    "Spliced {written_rel} :: {edit_lbl} (+{} / -{})",
                                    diff.added, diff.removed
                                ));
                            } else {
                                self.workspace.editing_snippet = Some(ActiveSnippetEdit::MarkdownProse {
                                    section_slug,
                                    para_range,
                                    sent_range,
                                    word_range,
                                    byte_start: bs,
                                    byte_end: next_be,
                                });
                                self.workspace.edit_original_content = new_content;
                                self.status_text = SharedString::from(format!(
                                    "Saved prose {written_rel} :: {edit_lbl} (+{} / -{}) — still editing",
                                    diff.added, diff.removed
                                ));
                            }
                        }
                        Err(err) => {
                            self.status_text = SharedString::from(format!("Save failed: {err}"));
                        }
                    }
                }
                ActiveSnippetEdit::Table(target) => {
                    let cfg_override = self.doc.table_delim_configs.get(&rel).copied();
                    let base_wb = match resolve_workspace_path(&root, &rel, true)
                        .and_then(|(canon, norm_rel)| {
                            load_workbook_file(&canon, &norm_rel, cfg_override)
                        }) {
                        Ok(wb) => wb,
                        Err(err) => {
                            self.status_text = SharedString::from(format!("Workbook reload failed: {err}"));
                            cx.notify();
                            return;
                        }
                    };
                    let label = target.display_label(&base_wb);
                    let (updated_wb, diff) =
                        match apply_table_snippet(&base_wb, &target, &new_content) {
                            Ok(res) => res,
                            Err(err) => {
                                let msg = format!("{err}");
                                self.workspace.edit_commit_error = Some(msg.clone());
                                self.status_text = SharedString::from(format!(
                                    "Table snippet blocked: {msg} — use Smart Fix, Open Full File, or Revert above"
                                ));
                                cx.notify();
                                return;
                            }
                        };
                    match write_workbook_file_with_backup(&root, &rel, &updated_wb, true) {
                        Ok((written_rel, _bytes)) => {
                            let keep_sheet = target.sheet_idx();
                            let keep_row = target.focus_data_row(&updated_wb);
                            let keep_col = target.focus_col();
                            self.doc.active_table_sheet = keep_sheet;
                            self.doc.active_table_selected_row = keep_row;
                            if let Some(c) = keep_col {
                                self.doc.active_table_selected_col = Some(c);
                            }
                            if let TableSnippetTarget::Cell {
                                row_idx: Some(r),
                                col_idx,
                                ..
                            } = &target
                            {
                                self.doc.active_table_selected_cell = Some((*r, *col_idx));
                            }
                            if let Ok((canon, _)) = resolve_workspace_path(&root, &written_rel, true) {
                                self.apply_loaded_workbook(updated_wb, &canon, Some(window), cx);
                            }
                            self.scroll_table_row_col_into_view(keep_row, keep_col, false);
                            self.refresh_workspace_files();
                            self.refresh_predictive_sources();
                            if close_after {
                                self.workspace.editing_file = None;
                                self.workspace.editing_snippet = None;
                                self.workspace.edit_original_content.clear();
                                let next_prompt = if discuss {
                                    if self.doc.active_table_selected_cell.is_some() {
                                        self.workspace.dataspace_depth =
                                            self.workspace.dataspace_depth.max(3);
                                    } else if self.doc.active_table_selected_row.is_some()
                                        || self.doc.active_table_selected_col.is_some()
                                    {
                                        self.workspace.dataspace_depth =
                                            self.workspace.dataspace_depth.max(2);
                                    }
                                    let addr = self
                                        .focused_dataspace_address(true)
                                        .unwrap_or_else(|| written_rel.clone());
                                    format!("{addr} ")
                                } else {
                                    std::mem::take(&mut self.workspace.edit_saved_draft)
                                };
                                self.workspace.edit_saved_draft.clear();
                                self.set_prompt_text_at_end(next_prompt, true, window, cx);
                                self.status_text = SharedString::from(format!(
                                    "Committed {written_rel} :: {label} (+{} / -{})",
                                    diff.added, diff.removed
                                ));
                            } else {
                                self.workspace.edit_original_content = new_content;
                                self.status_text = SharedString::from(format!(
                                    "Saved table snippet {written_rel} :: {label} (+{} / -{}) — still editing",
                                    diff.added, diff.removed
                                ));
                            }
                        }
                        Err(err) => {
                            self.status_text = SharedString::from(format!("Workbook write failed: {err}"));
                        }
                    }
                }
            }
            cx.notify();
            return;
        }
        match write_workspace_file_with_source(
            &root,
            &rel,
            &new_content,
            true,
            BackupSource::ManualEdit,
        ) {
            Ok((norm_rel, diff)) => {
                self.mark_workspace_self_write(&norm_rel);
                self.workspace.disk_conflict_file = None;
                self.doc.title = SharedString::from(norm_rel.clone());
                self.refresh_active_structured_from_doc(&norm_rel, &new_content);
                self.refresh_active_md_sections(&norm_rel, &new_content);
                self.doc.content = SharedString::from(new_content);
                if is_table_path(std::path::Path::new(&norm_rel))
                    && !is_binary_workspace_path(std::path::Path::new(&norm_rel))
                {
                    self.open_workspace_doc(&norm_rel, Some(window), cx);
                } else {
                    self.sync_doc_views(Some(window), cx);
                }
                self.refresh_workspace_files();
                self.refresh_pinned_context_cache();
                self.trigger_workspace_index_sync(cx);
                self.refresh_predictive_sources();
                if close_after {
                    self.workspace.editing_file = None;
                    self.workspace.edit_original_content.clear();
                    let next_prompt = if discuss {
                        format!("{norm_rel} ")
                    } else {
                        std::mem::take(&mut self.workspace.edit_saved_draft)
                    };
                    self.workspace.edit_saved_draft.clear();
                    self.set_prompt_text_at_end(next_prompt, true, window, cx);
                    self.status_text = SharedString::from(format!(
                        "Committed {norm_rel} (+{} / -{})",
                        diff.added, diff.removed
                    ));
                } else {
                    self.workspace.edit_original_content = self.doc.content.to_string();
                    self.status_text = SharedString::from(format!(
                        "Saved {norm_rel} (+{} / -{}) — still editing",
                        diff.added, diff.removed
                    ));
                }
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Save failed: {err}"));
            }
        }
        cx.notify();
    }


    pub(crate) fn revert_ws_snippet_edit_in_prompt(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let orig = self.workspace.edit_original_content.clone();
        self.workspace.edit_commit_error = None;
        self.prompt.input.update(cx, |ed, cx| {
            ed.set_value(orig, window, cx);
            ed.focus(window, cx);
        });
        self.status_text = SharedString::from("Reverted snippet to original content");
        cx.notify();
    }

    pub(crate) fn promote_ws_snippet_edit_to_full_file(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(rel) = self.workspace.editing_file.clone() else {
            return;
        };
        self.workspace.editing_file = None;
        self.workspace.editing_snippet = None;
        self.workspace.edit_original_content.clear();
        self.workspace.edit_commit_error = None;
        self.start_edit_ws_file_in_prompt(Some(rel), window, cx);
    }

    pub(crate) fn ask_ai_to_fix_ws_snippet_edit(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(rel) = self.workspace.editing_file.clone() else {
            return;
        };
        let target_lbl = self
            .workspace
            .editing_snippet
            .as_ref()
            .map(|s| s.display_label(self.doc.active_table.as_ref()))
            .unwrap_or_default();
        let draft = self.prompt.input.read(cx).value().to_string();
        let err_detail = self
            .workspace
            .edit_commit_error
            .clone()
            .unwrap_or_else(|| "syntax/format error".to_string());
        self.workspace.editing_file = None;
        self.workspace.editing_snippet = None;
        self.workspace.edit_original_content.clear();
        self.workspace.edit_commit_error = None;
        self.workspace.edit_saved_draft.clear();

        let addr = if target_lbl.is_empty() {
            rel.clone()
        } else {
            format!("{rel}::{target_lbl}")
        };
        let prompt = format!(
            "{addr} apply my intended edit below and fix the syntax error ({err_detail}):\n```\n{}\n```",
            draft.trim_end()
        );
        self.prompt.input.update(cx, |ed, cx| {
            ed.set_value(prompt, window, cx);
            ed.focus(window, cx);
        });
        self.on_prompt_changed(cx);
        self.send_prompt(window, cx);
    }

    pub(crate) fn cancel_edit_ws_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rel) = self.workspace.editing_file.take() else {
            return;
        };
        let was_snippet = self.workspace.editing_snippet.take();
        let saved_table_focus = match was_snippet.as_ref() {
            Some(ActiveSnippetEdit::Table(target)) => {
                let row = self
                    .doc.active_table
                    .as_ref()
                    .and_then(|wb| target.focus_data_row(wb))
                    .or(self.doc.active_table_selected_row);
                let col = target.focus_col().or(self.doc.active_table_selected_col);
                let cell = match target {
                    TableSnippetTarget::Cell {
                        row_idx: Some(r),
                        col_idx,
                        ..
                    } => Some((*r, *col_idx)),
                    _ => self.doc.active_table_selected_cell,
                };
                Some((target.sheet_idx(), row, col, cell))
            }
            _ => None,
        };
        self.workspace.edit_original_content.clear();
        self.workspace.edit_commit_error = None;
        let restored = std::mem::take(&mut self.workspace.edit_saved_draft);
        self.prompt.input.update(cx, |ed, cx| {
            ed.set_value(restored, window, cx);
        });
        // Reload original on-disk content back into Column 2
        self.open_workspace_doc(&rel, Some(window), cx);
        if let Some(snip) = was_snippet {
            let lbl = snip.display_label(self.doc.active_table.as_ref());
            match &snip {
                ActiveSnippetEdit::Structured(path) => {
                    self.focus_structured_post_save(Some(path), None, cx);
                }
                ActiveSnippetEdit::LineRange { start_line, .. } => {
                    self.focus_structured_post_save(None, Some(*start_line), cx);
                }
                ActiveSnippetEdit::Table(_) => {
                    if let Some((sh, row, col, cell)) = saved_table_focus {
                        self.doc.active_table_sheet = sh;
                        self.doc.active_table_selected_row = row;
                        self.doc.active_table_selected_col = col;
                        self.doc.active_table_selected_cell = cell;
                        self.scroll_table_row_col_into_view(row, col, false);
                    }
                }
                ActiveSnippetEdit::MarkdownNode { path, .. } => {
                    if let Some((nid, sr, wr)) =
                        self.doc.active_md_tree.resolve_with_prose_tail(path)
                    {
                        self.select_md_node(Some(nid), Some(window), cx);
                        if let Some((s1, _)) = sr {
                            self.select_md_sent(Some(s1), Some(window), cx);
                        }
                        if let Some((w1, _)) = wr {
                            self.select_md_word(Some(w1), Some(window), cx);
                        }
                    } else {
                        self.sync_doc_views(Some(window), cx);
                    }
                }
                ActiveSnippetEdit::MarkdownProse { .. } => {
                    self.sync_doc_views(Some(window), cx);
                }
            }
            self.status_text = SharedString::from(format!(
                "Discarded unsaved snippet edits to {rel} :: {lbl}"
            ));
        } else {
            self.status_text = SharedString::from(format!("Discarded unsaved edits to {rel}"));
        }
        cx.notify();
    }

    // -----------------------------------------------------------------------
    // Phase 14: Prompt-Area Interactive Table Editor (Option A/C) & Copy-Only Preview
    // -----------------------------------------------------------------------


    pub(crate) fn current_overlay_state(&self) -> OverlayState {
        if self.overlays.pending_delete_session.is_some()
            || self.overlays.pending_delete_turn.is_some()
            || self.overlays.pending_fork_turn.is_some()
            || self.overlays.pending_delete_provider.is_some()
            || self.overlays.pending_clear_history.is_some()
        {
            OverlayState::ConfirmDelete
        } else if self.overlays.global_online_confirm_open {
            OverlayState::SettingsModal
        } else if let Some(pk) = self.overlays.active_picker {
            OverlayState::Picker(pk)
        } else if self.ai_drawer.open {
            OverlayState::CommandPopup
        } else if self.lexicon.open {
            OverlayState::Lexicon
        } else if self.results.global_search_open {
            OverlayState::GlobalSearch
        } else if self.results.find_bar_open {
            OverlayState::FindBar
        } else if self.overlays.help_modal.is_some() || self.overlays.about_modal_open {
            OverlayState::HelpModal
        } else if self.comfy.modal_open
            || self.overlays.skills_modal_open
            || self.overlays.font_modal_open
            || self.workspace.panel_open
        {
            OverlayState::SettingsModal
        } else {
            OverlayState::None
        }
    }


    pub(crate) fn current_workbench_state(&self) -> PromptWorkbenchState {
        if self.layout.zen_mode {
            PromptWorkbenchState::ZenEditor
        } else if self.doc.active_table_editor.is_some() {
            PromptWorkbenchState::TableEditor
        } else if self.workspace.editing_file.is_some() {
            PromptWorkbenchState::MarkdownEditor
        } else {
            PromptWorkbenchState::Chat
        }
    }


    pub(crate) fn current_document_view_state(&self) -> DocumentViewState {
        if !self.layout.doc_col_open {
            DocumentViewState::Closed
        } else if !self.workspace.pending_approvals.is_empty() {
            DocumentViewState::ApprovalDiff
        } else {
            DocumentViewState::Preview
        }
    }


    pub(crate) fn active_editing_doc_rel(&self) -> Option<String> {
        self.doc.active_table_editor
            .as_ref()
            .map(|te| te.rel_path.clone())
            .or_else(|| self.workspace.editing_file.clone())
    }


    pub(crate) fn latest_stashed_draft_rel(&self) -> Option<String> {
        let active = self.active_editing_doc_rel();
        let mut keys: Vec<&String> = self
            .workspace.draft_stash
            .keys()
            .filter(|k| active.as_deref() != Some(k.as_str()))
            .collect();
        keys.sort();
        keys.into_iter().next().cloned()
    }


    /// Stashes the active Prompt Markdown/Snippet or Table Editor into `self.workspace.draft_stash` if dirty,
    /// cleanly clearing the Prompt editor slot without writing to disk or losing unsaved edits.
    pub(crate) fn stash_active_editor_if_dirty(&mut self, cx: &mut Context<Self>) -> Option<String> {
        match self.current_workbench_state() {
            PromptWorkbenchState::Chat => None,
            PromptWorkbenchState::TableEditor => {
                let te = self.doc.active_table_editor.clone()?;
                self.table_editor_commit_cell_input(cx);
                let dirty = self.table_editor_is_dirty(cx);
                let saved_h = te.saved_prompt_height;
                if dirty
                    && let Some(live_sheet) = self
                        .doc.active_table
                        .as_ref()
                        .and_then(|wb| wb.sheets.get(te.sheet_idx))
                        .cloned()
                {
                    let rel = te.rel_path.clone();
                    let sheet_idx = te.sheet_idx;
                    self.workspace.draft_stash.insert(
                        rel.clone(),
                        StashedDraft::Table {
                            sheet_idx,
                            live_sheet,
                            editor: te,
                        },
                    );
                    self.doc.active_table_editor = None;
                    self.layout.prompt_height = saved_h;
                    return Some(rel);
                }
                self.doc.active_table_editor = None;
                self.layout.prompt_height = saved_h;
                None
            }
            PromptWorkbenchState::MarkdownEditor | PromptWorkbenchState::ZenEditor => {
                let rel = self.workspace.editing_file.take()?;
                let cur_txt = self.prompt.input.read(cx).value().to_string();
                let orig = std::mem::take(&mut self.workspace.edit_original_content);
                let snip = self.workspace.editing_snippet.take();
                if cur_txt != orig {
                    self.workspace.draft_stash.insert(
                        rel.clone(),
                        StashedDraft::Text {
                            content: cur_txt,
                            original: orig,
                            snippet: snip,
                        },
                    );
                    return Some(rel);
                }
                None
            }
        }
    }


    /// Restores a previously stashed unsaved draft (Markdown/Snippet or Table Grid) for `rel`.
    pub(crate) fn restore_stashed_draft(
        &mut self,
        rel: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(stashed) = self.workspace.draft_stash.remove(rel) else {
            return false;
        };
        let _ = self.stash_active_editor_if_dirty(cx);
        match stashed {
            StashedDraft::Text {
                content,
                original,
                snippet,
            } => {
                self.open_workspace_doc(rel, Some(window), cx);
                self.workspace.editing_file = Some(rel.to_string());
                self.workspace.editing_snippet = snippet;
                self.workspace.edit_original_content = original;
                self.layout.doc_col_open = true;
                self.doc.title = SharedString::from(rel.to_string());
                if self.workspace.editing_snippet.is_none() {
                    self.doc.content = SharedString::from(content.clone());
                    self.sync_doc_views(Some(window), cx);
                }
                self.prompt.input.update(cx, |ed, cx| {
                    ed.set_value(content, window, cx);
                    ed.focus(window, cx);
                });
                self.status_text = SharedString::from(format!("Restored stashed draft: {rel}"));
                cx.notify();
                true
            }
            StashedDraft::Table {
                sheet_idx,
                live_sheet,
                editor,
            } => {
                self.open_workspace_doc(rel, Some(window), cx);
                if let Some(wb) = self.doc.active_table.as_mut()
                    && let Some(sh) = wb.sheets.get_mut(sheet_idx)
                {
                    *sh = live_sheet;
                }
                self.doc.active_table_sheet = sheet_idx;
                if self.layout.prompt_height < 280.0 {
                    self.layout.prompt_height = 280.0;
                }
                let active_row = editor.active_row;
                let active_col = editor.active_col;
                self.doc.active_table_editor = Some(editor);
                self.table_editor_select_cell(active_row, active_col, false, Some(window), cx);
                self.table_editor_sync_raw_preview(cx);
                self.status_text =
                    SharedString::from(format!("Restored stashed table grid: {rel}"));
                cx.notify();
                true
            }
        }
    }


    /// Switches both Document Column and Prompt Editor to `rel`, auto-stashing any dirty draft first.
    pub(crate) fn switch_to_edit_with_stash(
        &mut self,
        rel: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.active_editing_doc_rel().as_deref() == Some(rel) {
            return;
        }
        let stashed = self.stash_active_editor_if_dirty(cx);
        if self.restore_stashed_draft(rel, window, cx) {
            return;
        }
        self.open_workspace_doc(rel, Some(window), cx);
        self.start_edit_ws_file_in_prompt(Some(rel.to_string()), window, cx);
        if let Some(prev) = stashed {
            self.status_text = SharedString::from(format!(
                "Stashed {prev} ● — now editing {rel}"
            ));
            cx.notify();
        }
    }


    /// Snaps the Document Column back to the user's open Prompt editor file after resolving
    /// a cross-file ApprovalDiff (Region 3 orthogonal auto-snap-back!).
    pub(crate) fn snap_doc_col_back_to_editor(
        &mut self,
        return_rel: &str,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if let Some(te) = self.doc.active_table_editor.as_ref()
            && te.rel_path == return_rel
            && self
                .doc.active_table
                .as_ref()
                .is_some_and(|wb| wb.rel_path == return_rel)
        {
            self.workspace.active_doc = Some(return_rel.to_string());
            self.doc.title = SharedString::from(return_rel.to_string());
            self.table_editor_sync_raw_preview(cx);
            return;
        }
        if self.workspace.editing_file.as_deref() == Some(return_rel) {
            self.workspace.active_doc = Some(return_rel.to_string());
            self.doc.title = SharedString::from(return_rel.to_string());
            if self.workspace.editing_snippet.is_none() {
                let cur_txt = self.prompt.input.read(cx).value().to_string();
                self.doc.content = SharedString::from(cur_txt);
                self.sync_doc_views(window, cx);
            } else {
                self.open_workspace_doc(return_rel, window, cx);
            }
            return;
        }
        self.open_workspace_doc(return_rel, window, cx);
    }

    // -----------------------------------------------------------------------
    // Phase 15: Unified /go, /yank, /export <pdf|html|md> & 2D Dataspace Nav
    // -----------------------------------------------------------------------


    pub(crate) fn current_pending_ws_approval(&self) -> Option<&PendingWsApproval> {
        self.workspace.pending_approvals.get(self.workspace.pending_idx)
    }


    pub(crate) fn clear_pending_ws_approvals(&mut self) {
        self.workspace.pending_approvals.clear();
        self.workspace.pending_idx = 0;
        self.workspace.approval_prev_doc = None;
    }

    pub(crate) fn propose_prompt_draft_diff(
        &mut self,
        selection: Option<std::ops::Range<usize>>,
        original_full: String,
        revised_text: String,
        notes: Option<String>,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> WsWriteOutcome {
        let label = if selection.is_some() {
            "Prompt selection"
        } else {
            "Prompt draft"
        };
        let old_slice: &str = if let Some(ref r) = selection {
            let mut s = r.start.min(original_full.len());
            while s > 0 && !original_full.is_char_boundary(s) {
                s -= 1;
            }
            let mut e = r.end.min(original_full.len()).max(s);
            while e > s && !original_full.is_char_boundary(e) {
                e -= 1;
            }
            &original_full[s..e]
        } else {
            original_full.as_str()
        };
        let diff = unified_diff(old_slice, &revised_text, label);
        if old_slice == revised_text || (diff.added == 0 && diff.removed == 0) {
            self.status_text = SharedString::from(format!(
                "{label} already clean (no changes needed)"
            ));
            cx.notify();
            return WsWriteOutcome::NoChanges {
                rel_path: label.to_string(),
            };
        }

        if self.workspace.pending_approvals.is_empty() {
            self.workspace.approval_prev_doc = Some((
                self.doc.title.clone(),
                self.doc.content.clone(),
                self.layout.doc_col_open,
            ));
        }

        let clean_notes = notes
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty());
        let added = diff.added;
        let removed = diff.removed;
        let redline =
            PendingWsApproval::build_initial_redline(Some(label.to_string()), old_slice, &revised_text);
        let item = PendingWsApproval {
            target: ApprovalTarget::PromptDraft {
                selection,
                original_full,
            },
            rel_path: label.to_string(),
            new_content: revised_text,
            diff,
            notes: clean_notes,
            workbook_write: None,
            focus_target: None,
            focus_line: None,
            redline,
        };

        if let Some(existing) = self
            .workspace
            .pending_approvals
            .iter()
            .position(|p| p.is_prompt_draft())
        {
            self.workspace.pending_approvals[existing] = item;
            self.workspace.pending_idx = existing;
        } else {
            let idx = self.workspace.pending_approvals.len();
            self.workspace.pending_approvals.push(item);
            self.workspace.pending_idx = idx;
        }

        self.sync_pending_approval_diff_view(window, cx);
        self.status_text = SharedString::from(format!(
            "Review suggested revision to {label} (+{added} / -{removed}) — Alt+Y Approve • Alt+N Reject"
        ));
        cx.notify();
        WsWriteOutcome::QueuedForApproval {
            count: 1,
            primary_rel: label.to_string(),
            added,
            removed,
        }
    }

    fn restore_doc_after_prompt_approval(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let prev = self.workspace.approval_prev_doc.take();
        let prev_open = prev.as_ref().map(|(_, _, open)| *open);
        if let Some(active) = self.workspace.active_doc.clone() {
            if self
                .doc
                .active_table_editor
                .as_ref()
                .is_some_and(|te| te.rel_path == active)
            {
                self.doc.title = SharedString::from(active);
            } else if self.workspace.editing_file.as_deref() == Some(active.as_str()) {
                let cur_txt = self.prompt.input.read(cx).value().to_string();
                self.doc.title = SharedString::from(active);
                self.doc.content = SharedString::from(cur_txt);
                self.sync_doc_views(window, cx);
            } else {
                self.open_workspace_doc(&active, window, cx);
            }
        } else if let Some((prev_title, prev_content, _)) = prev {
            self.doc.title = prev_title;
            self.doc.content = prev_content;
            self.sync_doc_views(window, cx);
        }
        // Apply after `open_workspace_doc` (which unconditionally opens `doc_col_open = true`).
        if let Some(open) = prev_open {
            self.layout.doc_col_open = open;
        }
    }


    pub(crate) fn sync_pending_approval_diff_view(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let total = self.workspace.pending_approvals.len();
        if total == 0 {
            self.workspace.pending_idx = 0;
            return;
        }
        if self.workspace.pending_idx >= total {
            self.workspace.pending_idx = total - 1;
        }
        let pos = self.workspace.pending_idx + 1;
        let pending = self.workspace.pending_approvals[self.workspace.pending_idx].clone();
        let queue_tag = if total > 1 {
            format!(" ({pos} of {total})")
        } else {
            String::new()
        };
        let unified_body = if pending.diff.unified.trim().is_empty() {
            "(no line changes)".to_string()
        } else {
            pending.diff.unified.clone()
        };
        let diff_md = if pending.is_prompt_draft() {
            let notes_section = pending
                .notes
                .as_deref()
                .map(|n| format!("{n}\n\n"))
                .unwrap_or_default();
            format!(
                "### Proposed revision{queue_tag} to **{}** (+{} / -{})\n\n{notes_section}```diff\n{unified_body}\n```\n",
                pending.rel_path, pending.diff.added, pending.diff.removed
            )
        } else {
            format!(
                "### Proposed edit{queue_tag} to `{}` (+{} / -{})\n\n```diff\n{unified_body}\n```\n",
                pending.rel_path, pending.diff.added, pending.diff.removed
            )
        };
        self.layout.doc_col_open = true;
        if self.layout.zen_mode {
            self.layout.zen_preview_open = true;
        }
        self.workspace.panel_open = false;
        self.doc.title = SharedString::from(if pending.is_prompt_draft() {
            format!("Review{queue_tag}: {}", pending.rel_path)
        } else {
            format!("Diff{queue_tag}: {}", pending.rel_path)
        });
        self.doc.content = SharedString::from(diff_md);
        self.sync_doc_views(window, cx);
    }


    pub(crate) fn step_pending_ws_approval(
        &mut self,
        delta: isize,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let len = self.workspace.pending_approvals.len();
        if len <= 1 {
            return;
        }
        let next = ((self.workspace.pending_idx as isize + delta).rem_euclid(len as isize)) as usize;
        self.workspace.pending_idx = next;
        self.sync_pending_approval_diff_view(window, cx);
        if let Some(p) = self.current_pending_ws_approval() {
            self.status_text = SharedString::from(format!(
                "Review diff ({} of {len}): {} — Alt+Y Approve • Alt+Shift+Y Approve All • Alt+N Reject",
                self.workspace.pending_idx + 1,
                p.rel_path
            ));
        }
        cx.notify();
    }


    pub(crate) fn propose_or_apply_table_patches(
        &mut self,
        patches: Vec<ProposedTablePatch>,
        cx: &mut Context<Self>,
    ) -> Option<PendingValidatorRepair> {
        if patches.is_empty() {
            return None;
        }
        let Some(root) = self.workspace.dir.clone() else {
            return None;
        };

        let mut prepared: Vec<PendingWsApproval> = Vec::new();
        let mut last_err: Option<String> = None;
        let mut first_repair: Option<PendingValidatorRepair> = None;

        for patch in patches {
            let (target, norm_rel) = match resolve_workspace_path(&root, &patch.rel_path, false) {
                Ok(pair) => pair,
                Err(err) => {
                    last_err = Some(err.to_string());
                    continue;
                }
            };
            let Some(kind) = TableFileKind::from_path(&target) else {
                last_err = Some(format!("unsupported table file: {norm_rel}"));
                continue;
            };
            if !kind.is_writable() {
                last_err = Some(format!("{} is read-only", kind.label()));
                continue;
            }
            let base_wb = if let Some(active) = self.doc.active_table.as_ref()
                && active.rel_path == norm_rel
            {
                active.clone()
            } else if target.is_file() {
                let cfg_override = self.doc.table_delim_configs.get(&norm_rel).copied();
                match load_workbook_file(&target, &norm_rel, cfg_override) {
                    Ok(wb) => wb,
                    Err(err) => {
                        last_err = Some(err.to_string());
                        continue;
                    }
                }
            } else {
                LoadedWorkbook {
                    rel_path: norm_rel.clone(),
                    kind,
                    delimited: kind.is_delimited().then(|| DelimitedConfig {
                        delimiter: if kind == TableFileKind::Tsv { b'\t' } else { b',' },
                        ..DelimitedConfig::default()
                    }),
                    sheets: vec![jinrai_core::TableSheet::from_raw_rows(
                        patch.sheet.clone().unwrap_or_else(|| "Sheet1".to_string()),
                        Vec::new(),
                        true,
                    )],
                    total_bytes: 0,
                    parse_ms: 0.0,
                }
            };

            match apply_table_patch(&base_wb, &patch) {
                Ok((updated_wb, diff)) => {
                    prepared.push(PendingWsApproval {
                        target: ApprovalTarget::WorkspaceFile,
                        rel_path: norm_rel,
                        new_content: String::new(),
                        diff,
                        notes: None,
                        workbook_write: Some(updated_wb),
                        focus_target: None,
                        focus_line: None,
                        redline: None,
                    });
                }
                Err(err) => {
                    let err_str = err.to_string();
                    if first_repair.is_none() {
                        first_repair = Some(PendingValidatorRepair {
                            turn_id: String::new(),
                            rel_path: norm_rel,
                            target: patch.sheet.clone(),
                            kind: ValidatorRepairKind::TablePatch,
                            error_msg: err_str.clone(),
                            failed_block: format_table_patch_json(&patch),
                            user_prompt: None,
                            live_context: None,
                        });
                    }
                    last_err = Some(err_str);
                }
            }
        }

        if prepared.is_empty() {
            if let Some(err) = last_err {
                self.status_text = SharedString::from(format!("Table patch error: {err}"));
                cx.notify();
            }
            return first_repair;
        }

        match self.workspace.mode {
            WorkspaceMode::Yolo => {
                let mut written: Vec<String> = Vec::new();
                for item in prepared {
                    if let Some(wb) = item.workbook_write.as_ref()
                        && let Ok((rel, _)) = write_workbook_file_with_source(
                            &root,
                            &item.rel_path,
                            wb,
                            true,
                            BackupSource::AiYolo,
                        )
                    {
                        self.mark_workspace_self_write(&rel);
                        written.push(rel);
                    }
                }
                if let Some(first) = written.first() {
                    let prev_doc = self.workspace.active_doc.clone();
                    self.load_table_workspace_doc(first, true, None, cx);
                    if prev_doc.is_some() && prev_doc.as_deref() != Some(first.as_str()) {
                        self.workspace.discussed_doc_return = prev_doc;
                    }
                    self.refresh_workspace_files();
                    self.refresh_pinned_context_cache();
                    self.trigger_workspace_index_sync(cx);
                    self.persist_active_workspace();
                    self.refresh_predictive_sources();
                    self.status_text = SharedString::from(format!(
                        "YOLO updated table(s): {}",
                        written.join(", ")
                    ));
                }
            }
            WorkspaceMode::Approval => {
                let mut first_idx: Option<usize> = None;
                for item in prepared {
                    if let Some(existing) = self
                        .workspace.pending_approvals
                        .iter()
                        .position(|p| p.rel_path == item.rel_path)
                    {
                        self.workspace.pending_approvals[existing] = item;
                        if first_idx.is_none() {
                            first_idx = Some(existing);
                        }
                    } else {
                        let idx = self.workspace.pending_approvals.len();
                        self.workspace.pending_approvals.push(item);
                        if first_idx.is_none() {
                            first_idx = Some(idx);
                        }
                    }
                }
                self.workspace.pending_idx = first_idx.unwrap_or(0);
                self.sync_pending_approval_diff_view(None, cx);
                let total = self.workspace.pending_approvals.len();
                if let Some(cur) = self.current_pending_ws_approval() {
                    self.status_text = SharedString::from(if total == 1 {
                        format!(
                            "Review table diff for {} — Alt+Y Approve • Alt+N Reject",
                            cur.rel_path
                        )
                    } else {
                        format!(
                            "Review diffs ({} of {total}): {} — Alt+Y Approve • Alt+Shift+Y Approve All • Alt+N Reject",
                            self.workspace.pending_idx + 1,
                            cur.rel_path
                        )
                    });
                }
            }
        }
        cx.notify();
        first_repair
    }


    pub(crate) fn propose_or_apply_structured_splices(
        &mut self,
        splices: Vec<ProposedStructuredSplice>,
        cx: &mut Context<Self>,
    ) -> Option<PendingValidatorRepair> {
        if splices.is_empty() {
            return None;
        }
        let Some(root) = self.workspace.dir.clone() else {
            return None;
        };

        // Chain multiple splices targeting the same file in order so every targeted edit survives,
        // while tracking original on-disk content + target location for post-save auto-jump & no-op detection.
        struct WorkingSpliceDoc {
            rel_path: String,
            orig_raw: String,
            doc: LoadedStructuredDoc,
            focus_target: Option<String>,
            focus_line: Option<usize>,
        }
        let mut working_docs: Vec<WorkingSpliceDoc> = Vec::new();
        let mut md_text_writes: Vec<(ProposedFileWrite, Option<String>, Option<usize>)> = Vec::new();
        let mut last_err: Option<String> = None;
        let mut first_repair: Option<PendingValidatorRepair> = None;

        for splice in splices {
            let (target, norm_rel) = match resolve_workspace_path(&root, &splice.rel_path, true) {
                Ok(pair) => pair,
                Err(err) => {
                    last_err = Some(err.to_string());
                    continue;
                }
            };
            let Some(fmt) = StructuredFormat::from_path(&target) else {
                // Also support surgical `jinrai-splice` on Markdown & plain text files
                // (`target="section[summary]"` or `lines="5-12"`) instead of failing!
                if !is_binary_workspace_path(&target)
                    && let Ok(orig_raw) = std::fs::read_to_string(&target)
                {
                    let base_raw = md_text_writes
                        .iter()
                        .find(|(p, _, _)| p.rel_path == norm_rel)
                        .map(|(p, _, _)| p.new_content.clone())
                        .unwrap_or(orig_raw);
                    match apply_text_or_markdown_splice(&base_raw, &norm_rel, &splice) {
                        Ok((updated_text, focus_line)) => {
                            if let Some(existing) =
                                md_text_writes.iter_mut().find(|(p, _, _)| p.rel_path == norm_rel)
                            {
                                existing.0.new_content = updated_text;
                                existing.1 = splice.target.clone();
                                existing.2 = focus_line;
                            } else {
                                md_text_writes.push((
                                    ProposedFileWrite {
                                        rel_path: norm_rel,
                                        new_content: updated_text,
                                    },
                                    splice.target.clone(),
                                    focus_line,
                                ));
                            }
                        }
                        Err(err) => {
                            last_err = Some(err.to_string());
                        }
                    }
                    continue;
                }
                last_err = Some(format!("unsupported structured file: {norm_rel}"));
                continue;
            };
            let existing_pos = working_docs.iter().position(|w| w.rel_path == norm_rel);
            let base_doc = if let Some(pos) = existing_pos {
                working_docs[pos].doc.clone()
            } else if let Some(active) = self.doc.active_structured.as_ref()
                && active.rel_path == norm_rel
            {
                active.clone()
            } else {
                match std::fs::read_to_string(&target) {
                    Ok(raw) => analyze_structured_doc(&norm_rel, &raw, fmt),
                    Err(err) => {
                        last_err = Some(err.to_string());
                        continue;
                    }
                }
            };

            let focus_line = splice
                .target
                .as_deref()
                .and_then(|t| base_doc.find_node_by_target(t))
                .map(|n| n.line_start)
                .or_else(|| splice.line_range.map(|(a, _)| a));

            match apply_structured_splice(&base_doc, &splice) {
                Ok((updated_text, _diff)) => {
                    let next_doc = analyze_structured_doc(&norm_rel, &updated_text, fmt);
                    if let Some(pos) = existing_pos {
                        working_docs[pos].doc = next_doc;
                        if splice.target.is_some() {
                            working_docs[pos].focus_target = splice.target.clone();
                        }
                        if focus_line.is_some() {
                            working_docs[pos].focus_line = focus_line;
                        }
                    } else {
                        working_docs.push(WorkingSpliceDoc {
                            rel_path: norm_rel,
                            orig_raw: base_doc.raw,
                            doc: next_doc,
                            focus_target: splice.target.clone(),
                            focus_line,
                        });
                    }
                }
                Err(err) => {
                    let err_str = err.to_string();
                    if first_repair.is_none() {
                        first_repair = Some(PendingValidatorRepair {
                            turn_id: String::new(),
                            rel_path: norm_rel,
                            target: splice.target.clone(),
                            kind: ValidatorRepairKind::StructuredSplice,
                            error_msg: err_str.clone(),
                            failed_block: splice.replacement.clone(),
                            user_prompt: None,
                            live_context: None,
                        });
                    }
                    last_err = Some(err_str);
                }
            }
        }

        if working_docs.is_empty() && md_text_writes.is_empty() {
            if let Some(err) = last_err {
                self.status_text = SharedString::from(format!("Structured splice rejected: {err}"));
                cx.notify();
            }
            return first_repair;
        }

        // Guard against no-op splices (e.g. repeated request when value is already on disk):
        // never queue an empty (+0/-0) diff — jump straight to the node & confirm it's already up to date!
        let mut changed: Vec<(ProposedFileWrite, Option<String>, Option<usize>)> = md_text_writes;
        let mut first_noop: Option<(String, Option<String>, Option<usize>)> = None;
        for w in working_docs {
            if w.doc.raw == w.orig_raw {
                if first_noop.is_none() {
                    first_noop = Some((w.rel_path, w.focus_target, w.focus_line));
                }
            } else {
                changed.push((
                    ProposedFileWrite {
                        rel_path: w.rel_path,
                        new_content: w.doc.raw,
                    },
                    w.focus_target,
                    w.focus_line,
                ));
            }
        }

        if changed.is_empty() {
            if let Some((rel, tgt, line)) = first_noop {
                if self.workspace.active_doc.as_deref() == Some(rel.as_str()) {
                    self.focus_structured_post_save(tgt.as_deref(), line, cx);
                }
                let loc = match (tgt.as_deref(), line) {
                    (Some(t), Some(l)) => format!("{t} (L{l})"),
                    (Some(t), None) => t.to_string(),
                    (None, Some(l)) => format!("L{l}"),
                    (None, None) => rel,
                };
                self.status_text = SharedString::from(format!(
                    "Already up to date: {loc} (no changes needed)"
                ));
                cx.notify();
            }
            return first_repair;
        }

        self.propose_or_apply_ws_writes_with_focus(changed, cx);
        first_repair
    }


    pub(crate) fn propose_or_apply_ws_write(
        &mut self,
        proposal: ProposedFileWrite,
        cx: &mut Context<Self>,
    ) {
        self.propose_or_apply_ws_writes(vec![proposal], cx);
    }


    pub(crate) fn propose_or_apply_ws_writes(
        &mut self,
        proposals: Vec<ProposedFileWrite>,
        cx: &mut Context<Self>,
    ) {
        let _ = self.propose_or_apply_ws_writes_in_window(proposals, None, cx);
    }

    pub(crate) fn propose_or_apply_ws_writes_in_window(
        &mut self,
        proposals: Vec<ProposedFileWrite>,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> WsWriteOutcome {
        let wrapped = proposals
            .into_iter()
            .map(|p| (p, None, None))
            .collect();
        self.propose_or_apply_ws_writes_with_focus_in_window(wrapped, window, cx)
    }


    pub(crate) fn propose_or_apply_ws_writes_with_focus(
        &mut self,
        proposals: Vec<(ProposedFileWrite, Option<String>, Option<usize>)>,
        cx: &mut Context<Self>,
    ) {
        let _ = self.propose_or_apply_ws_writes_with_focus_in_window(proposals, None, cx);
    }


    pub(crate) fn propose_or_apply_ws_writes_with_focus_in_window(
        &mut self,
        proposals: Vec<(ProposedFileWrite, Option<String>, Option<usize>)>,
        mut window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> WsWriteOutcome {
        if proposals.is_empty() {
            return WsWriteOutcome::NoChanges {
                rel_path: String::new(),
            };
        }
        let Some(root) = self.workspace.dir.clone() else {
            return WsWriteOutcome::NoWorkspace;
        };

        let mut prepared: Vec<PendingWsApproval> = Vec::new();
        let mut blocked_err: Option<String> = None;
        let mut skipped_noop: Option<String> = None;
        for (proposal, focus_target, focus_line) in proposals {
            let p_path = std::path::Path::new(&proposal.rel_path);
            if is_readonly_doc_path(p_path) {
                blocked_err = Some(format!("{} is read-only", proposal.rel_path));
                continue;
            }
            if is_binary_workspace_path(p_path) {
                blocked_err = Some(format!(
                    "{} is a binary file and cannot be overwritten via plain-text jinrai-file (use jinrai-table for .xlsx)",
                    proposal.rel_path
                ));
                continue;
            }
            match resolve_workspace_path(&root, &proposal.rel_path, false) {
                Ok((target, norm_rel)) => {
                    let exists = target.is_file();
                    let editing_live = self.workspace.editing_file.as_deref()
                        == Some(norm_rel.as_str())
                        && self.workspace.editing_snippet.is_none();
                    let old_content = if editing_live {
                        self.prompt.input.read(cx).value().to_string()
                    } else if exists {
                        std::fs::read_to_string(&target).unwrap_or_default()
                    } else {
                        String::new()
                    };
                    let diff = unified_diff(&old_content, &proposal.new_content, &norm_rel);
                    if (exists || editing_live)
                        && (old_content == proposal.new_content
                            || (diff.added == 0 && diff.removed == 0))
                    {
                        if skipped_noop.is_none() {
                            skipped_noop = Some(norm_rel);
                        }
                        continue;
                    }
                    let redline = if !old_content.is_empty() {
                        PendingWsApproval::build_initial_redline(
                            Some(norm_rel.clone()),
                            &old_content,
                            &proposal.new_content,
                        )
                    } else {
                        None
                    };
                    prepared.push(PendingWsApproval {
                        target: ApprovalTarget::WorkspaceFile,
                        rel_path: norm_rel,
                        new_content: proposal.new_content,
                        diff,
                        notes: None,
                        workbook_write: None,
                        focus_target,
                        focus_line,
                        redline,
                    });
                }
                Err(err) => {
                    blocked_err = Some(err.to_string());
                }
            }
        }
        if prepared.is_empty() {
            if let Some(err) = blocked_err {
                self.status_text = SharedString::from(format!("Blocked workspace write: {err}"));
                cx.notify();
                return WsWriteOutcome::Blocked(err);
            } else if let Some(rel) = skipped_noop {
                self.status_text =
                    SharedString::from(format!("Already up to date: {rel} (no changes needed)"));
                cx.notify();
                return WsWriteOutcome::NoChanges { rel_path: rel };
            }
            return WsWriteOutcome::NoChanges {
                rel_path: String::new(),
            };
        }

        match self.workspace.mode {
            WorkspaceMode::Yolo => {
                let mut written: Vec<(String, DiffSummary, String, Option<String>, Option<usize>)> =
                    Vec::new();
                let mut last_err: Option<String> = None;
                for item in prepared {
                    match write_workspace_file_with_source(
                        &root,
                        &item.rel_path,
                        &item.new_content,
                        true,
                        BackupSource::AiYolo,
                    ) {
                        Ok((written_rel, d)) => {
                            self.mark_workspace_self_write(&written_rel);
                            if self.workspace.editing_file.as_deref() == Some(written_rel.as_str())
                                && self.workspace.editing_snippet.is_none()
                            {
                                self.workspace.edit_original_content = item.new_content.clone();
                                if let Some(win) = window.as_deref_mut() {
                                    let updated = item.new_content.clone();
                                    self.prompt.input.update(cx, |ed, cx| {
                                        ed.set_value(updated, win, cx);
                                    });
                                    self.on_prompt_changed(cx);
                                }
                            }
                            written.push((
                                written_rel,
                                d,
                                item.new_content,
                                item.focus_target,
                                item.focus_line,
                            ));
                        }
                        Err(err) => {
                            last_err = Some(err.to_string());
                        }
                    }
                }
                if let Some((first_rel, first_d, first_content, focus_tgt, focus_ln)) =
                    written.first()
                {
                    let prev_doc = self.workspace.active_doc.clone();
                    // Clear any non-text active viewer (table/PDF/HTML/Word/Deck) so Column 2
                    // actually displays the newly written text/structured doc instead of staying
                    // stuck rendering the previous table or binary document!
                    self.doc.active_table = None;
                    self.doc.active_table_error = None;
                    self.doc.pending_table_action = None;
                    self.doc.active_table_loading = false;
                    self.doc.active_pdf = None;
                    self.doc.active_pdf_loading = false;
                    self.doc.active_pdf_page_image = None;
                    self.doc.active_html = None;
                    self.doc.active_html_section = None;
                    self.doc.active_word = None;
                    self.doc.active_word_section = None;
                    self.doc.active_deck = None;
                    self.doc.active_deck_loading = false;
                    self.workspace.active_doc = Some(first_rel.clone());
                    if prev_doc.is_some() && prev_doc.as_deref() != Some(first_rel.as_str()) {
                        self.workspace.discussed_doc_return = prev_doc;
                    }
                    self.layout.doc_col_open = true;
                    self.doc.title = SharedString::from(first_rel.clone());
                    self.refresh_active_structured_from_doc(first_rel, first_content);
                    self.refresh_active_md_sections(first_rel, first_content);
                    self.doc.content = SharedString::from(first_content.clone());
                    self.sync_doc_views(window, cx);
                    self.refresh_workspace_files();
                    self.persist_active_workspace();
                    self.refresh_predictive_sources();
                    if focus_tgt.is_some() || focus_ln.is_some() {
                        self.focus_structured_post_save(focus_tgt.as_deref(), *focus_ln, cx);
                    }
                    if written.len() == 1 {
                        self.status_text = SharedString::from(format!(
                            "YOLO saved {first_rel} (+{} / -{})",
                            first_d.added, first_d.removed
                        ));
                    } else {
                        let names = written
                            .iter()
                            .map(|(r, _, _, _, _)| r.as_str())
                            .collect::<Vec<_>>()
                            .join(", ");
                        self.status_text = SharedString::from(format!(
                            "YOLO saved {} files: {names}",
                            written.len()
                        ));
                    }
                    let summary = written
                        .iter()
                        .map(|(r, d, _, _, _)| (r.clone(), d.added, d.removed))
                        .collect();
                    cx.notify();
                    return WsWriteOutcome::AppliedYolo { files: summary };
                } else if let Some(err) = last_err {
                    self.status_text = SharedString::from(format!("YOLO write failed: {err}"));
                    cx.notify();
                    return WsWriteOutcome::Blocked(err);
                }
                cx.notify();
                WsWriteOutcome::NoChanges {
                    rel_path: String::new(),
                }
            }
            WorkspaceMode::Approval => {
                // Record return-to-doc when reviewing a cross-file diff while editing File A in Prompt!
                if self.workspace.pending_approvals.is_empty() {
                    let editing_rel = self.active_editing_doc_rel();
                    let first_target = prepared.first().map(|p| p.rel_path.as_str());
                    if let Some(ed_rel) = editing_rel
                        && Some(ed_rel.as_str()) != first_target
                    {
                        self.workspace.approval_return_doc = Some(ed_rel);
                    } else {
                        self.workspace.approval_return_doc = None;
                    }
                }
                let count = prepared.len();
                let mut first_inserted_idx: Option<usize> = None;
                for item in prepared {
                    if let Some(existing_idx) = self
                        .workspace.pending_approvals
                        .iter()
                        .position(|p| p.rel_path == item.rel_path)
                    {
                        self.workspace.pending_approvals[existing_idx] = item;
                        if first_inserted_idx.is_none() {
                            first_inserted_idx = Some(existing_idx);
                        }
                    } else {
                        let idx = self.workspace.pending_approvals.len();
                        self.workspace.pending_approvals.push(item);
                        if first_inserted_idx.is_none() {
                            first_inserted_idx = Some(idx);
                        }
                    }
                }
                self.workspace.pending_idx = first_inserted_idx.unwrap_or(0);
                self.sync_pending_approval_diff_view(window, cx);
                let total = self.workspace.pending_approvals.len();
                let outcome = if let Some(cur) = self.current_pending_ws_approval() {
                    let out = WsWriteOutcome::QueuedForApproval {
                        count,
                        primary_rel: cur.rel_path.clone(),
                        added: cur.diff.added,
                        removed: cur.diff.removed,
                    };
                    if total == 1 {
                        self.status_text = SharedString::from(format!(
                            "Review diff for {} — Alt+Y Approve • Alt+N Reject",
                            cur.rel_path
                        ));
                    } else {
                        self.status_text = SharedString::from(format!(
                            "Review diffs ({} of {total}): {} — Alt+Y Approve • Alt+Shift+Y Approve All • Alt+N Reject",
                            self.workspace.pending_idx + 1,
                            cur.rel_path
                        ));
                    }
                    out
                } else {
                    WsWriteOutcome::NoChanges {
                        rel_path: String::new(),
                    }
                };
                cx.notify();
                outcome
            }
        }
    }


    /// Toggles a single cherry-pickable change (`Accepted` ↔ `Rejected`) on the active
    /// pending approval diff (for `/proofread` and text edits in Normal Mode).
    pub(crate) fn toggle_pending_approval_hunk(
        &mut self,
        change_id: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(pending) = self.workspace.pending_approvals.get_mut(self.workspace.pending_idx) else {
            return;
        };
        if let Some(ref mut rl) = pending.redline {
            for seg in &mut rl.segments {
                if let RedlineSegment::Change { id, decision, .. } = seg
                    && *id == change_id
                {
                    *decision = if *decision == RedlineDecision::Accepted {
                        RedlineDecision::Rejected
                    } else {
                        RedlineDecision::Accepted
                    };
                    break;
                }
            }
            cx.notify();
        }
    }

    pub(crate) fn set_pending_approval_hunk(
        &mut self,
        change_id: usize,
        accept: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(pending) = self.workspace.pending_approvals.get_mut(self.workspace.pending_idx) else {
            return;
        };
        if let Some(ref mut rl) = pending.redline {
            rl.set_decision(
                change_id,
                if accept {
                    RedlineDecision::Accepted
                } else {
                    RedlineDecision::Rejected
                },
            );
            cx.notify();
        }
    }

    pub(crate) fn set_all_pending_approval_hunks(&mut self, accept: bool, cx: &mut Context<Self>) {
        let Some(pending) = self.workspace.pending_approvals.get_mut(self.workspace.pending_idx) else {
            return;
        };
        if let Some(ref mut rl) = pending.redline {
            let dec = if accept {
                RedlineDecision::Accepted
            } else {
                RedlineDecision::Rejected
            };
            for seg in &mut rl.segments {
                if let RedlineSegment::Change { decision, .. } = seg {
                    *decision = dec;
                }
            }
            cx.notify();
        }
    }

    pub(crate) fn resolve_pending_ws_approval(
        &mut self,
        approve: bool,
        mut window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if self.workspace.pending_approvals.is_empty() {
            return;
        }
        let idx = self.workspace.pending_idx.min(self.workspace.pending_approvals.len() - 1);
        let req = self.workspace.pending_approvals.remove(idx);
        if self.workspace.pending_idx >= self.workspace.pending_approvals.len() && !self.workspace.pending_approvals.is_empty() {
            self.workspace.pending_idx = self.workspace.pending_approvals.len() - 1;
        }

        if !approve {
            if !self.workspace.pending_approvals.is_empty() {
                self.sync_pending_approval_diff_view(window, cx);
                self.status_text = SharedString::from(format!(
                    "Rejected {} — {} remaining in approval queue",
                    req.rel_path,
                    self.workspace.pending_approvals.len()
                ));
            } else if req.is_prompt_draft() {
                self.restore_doc_after_prompt_approval(window, cx);
                self.status_text = SharedString::from(format!(
                    "Rejected suggested revision to {}",
                    req.rel_path
                ));
            } else {
                self.workspace.approval_prev_doc = None;
                if let Some(ret_rel) = self.workspace.approval_return_doc.take() {
                    self.snap_doc_col_back_to_editor(&ret_rel, window, cx);
                    self.status_text = SharedString::from(format!(
                        "Rejected edit to {} — returned preview to {ret_rel}",
                        req.rel_path
                    ));
                } else {
                    if let Some(active) = self.workspace.active_doc.clone() {
                        if self.doc.active_table_editor.as_ref().is_some_and(|te| te.rel_path == active) {
                            self.doc.title = SharedString::from(active);
                        } else if self.workspace.editing_file.as_deref() == Some(active.as_str()) {
                            let cur_txt = self.prompt.input.read(cx).value().to_string();
                            self.doc.title = SharedString::from(active);
                            self.doc.content = SharedString::from(cur_txt);
                            self.sync_doc_views(window, cx);
                        } else {
                            self.open_workspace_doc(&active, window, cx);
                        }
                    }
                    self.status_text = SharedString::from(format!("Rejected edit to {}", req.rel_path));
                }
            }
            cx.notify();
            return;
        }

        let redline_summary = req.redline_counts();
        if let Some((0, total_changes)) = redline_summary
            && total_changes > 0
        {
            if !self.workspace.pending_approvals.is_empty() {
                self.sync_pending_approval_diff_view(window, cx);
            } else if req.is_prompt_draft() {
                self.restore_doc_after_prompt_approval(window, cx);
            }
            self.status_text = SharedString::from(format!(
                "No changes selected for {} — kept original text",
                req.rel_path
            ));
            cx.notify();
            return;
        }
        let final_content = req.effective_new_content();

        if let ApprovalTarget::PromptDraft {
            selection,
            original_full: _,
        } = &req.target
        {
            let cur_val = self.prompt.input.read(cx).value().to_string();
            let (next_prompt, cursor_pos) = if let Some(range) = selection {
                let mut start = range.start.min(cur_val.len());
                while start > 0 && !cur_val.is_char_boundary(start) {
                    start -= 1;
                }
                let mut end = range.end.min(cur_val.len()).max(start);
                while end > start && !cur_val.is_char_boundary(end) {
                    end -= 1;
                }
                let mut next = String::with_capacity(cur_val.len() + final_content.len());
                next.push_str(&cur_val[..start]);
                next.push_str(&final_content);
                let pos = next.len();
                next.push_str(&cur_val[end..]);
                (next, pos)
            } else {
                let next = final_content.clone();
                let pos = next.len();
                (next, pos)
            };
            if let Some(win) = window.as_deref_mut() {
                self.prompt.input.update(cx, |ed, cx| {
                    ed.set_value(next_prompt.clone(), win, cx);
                    let pos = cursor_pos.min(next_prompt.len());
                    ed.set_selections(vec![(pos..pos, false)], cx);
                    ed.focus(win, cx);
                });
            }
            self.on_prompt_changed(cx);
            let change_detail = match redline_summary {
                Some((sel, tot)) if sel < tot => format!("{sel} of {tot} changes"),
                _ => format!("+{} / -{}", req.diff.added, req.diff.removed),
            };
            if !self.workspace.pending_approvals.is_empty() {
                self.sync_pending_approval_diff_view(window, cx);
                self.status_text = SharedString::from(format!(
                    "Applied revision to {} ({change_detail}) — {} remaining",
                    req.rel_path,
                    self.workspace.pending_approvals.len()
                ));
            } else {
                self.restore_doc_after_prompt_approval(window, cx);
                self.status_text = SharedString::from(format!(
                    "Applied revision to {} ({change_detail})",
                    req.rel_path
                ));
            }
            cx.notify();
            return;
        }

        let Some(root) = self.workspace.dir.clone() else {
            return;
        };
        let write_result: Result<(String, DiffSummary), anyhow::Error> =
            if let Some(wb) = req.workbook_write.as_ref() {
                write_workbook_file_with_source(&root, &req.rel_path, wb, true, BackupSource::AiEdit)
                    .map(|(norm_rel, _)| (norm_rel, req.diff.clone()))
            } else {
                write_workspace_file_with_source(
                    &root,
                    &req.rel_path,
                    &final_content,
                    true,
                    BackupSource::AiEdit,
                )
            };
        match write_result {
            Ok((norm_rel, d)) => {
                self.mark_workspace_self_write(&norm_rel);
                if self.workspace.disk_conflict_file.as_deref() == Some(norm_rel.as_str()) {
                    self.workspace.disk_conflict_file = None;
                }
                self.workspace.active_doc = Some(norm_rel.clone());
                if self.workspace.editing_file.as_deref() == Some(norm_rel.as_str())
                    && let Some(win) = window.as_deref_mut()
                {
                    self.workspace.edit_original_content = final_content.clone();
                    self.prompt.input.update(cx, |ed, cx| {
                        ed.set_value(final_content.clone(), win, cx);
                    });
                    self.on_prompt_changed(cx);
                }
                self.refresh_workspace_files();
                self.refresh_pinned_context_cache();
                self.trigger_workspace_index_sync(cx);
                self.persist_active_workspace();
                self.refresh_predictive_sources();
                if !self.workspace.pending_approvals.is_empty() {
                    self.sync_pending_approval_diff_view(window, cx);
                    self.status_text = SharedString::from(format!(
                        "Approved & saved {norm_rel} (+{} / -{}) — {} remaining",
                        d.added,
                        d.removed,
                        self.workspace.pending_approvals.len()
                    ));
                } else if let Some(ret_rel) = self.workspace.approval_return_doc.take()
                    && ret_rel != norm_rel
                    && self.active_editing_doc_rel().as_deref() == Some(ret_rel.as_str())
                {
                    self.snap_doc_col_back_to_editor(&ret_rel, window, cx);
                    self.status_text = SharedString::from(format!(
                        "Approved & saved {norm_rel} (+{} / -{}) — returned preview to {ret_rel}",
                        d.added, d.removed
                    ));
                } else if is_table_path(std::path::Path::new(&norm_rel)) {
                    let prev_sheet = self
                        .doc.active_table
                        .as_ref()
                        .and_then(|wb| wb.active_sheet(self.doc.active_table_sheet))
                        .cloned();
                    self.load_table_workspace_doc(&norm_rel, true, window.as_deref_mut(), cx);
                    if let Some(te) = self.doc.active_table_editor.as_mut()
                        && te.rel_path == norm_rel
                    {
                        if let Some(prev) = prev_sheet {
                            te.undo_stack.push(prev);
                        }
                        if let Some(new_sh) = self
                            .doc.active_table
                            .as_ref()
                            .and_then(|wb| wb.active_sheet(te.sheet_idx))
                            .cloned()
                        {
                            te.original_sheet = new_sh;
                        }
                        self.table_editor_sync_cell_input(window, cx);
                    }
                    self.status_text = SharedString::from(format!(
                        "Approved & saved {norm_rel} (+{} / -{})",
                        d.added, d.removed
                    ));
                } else {
                    self.doc.active_table = None;
                    self.doc.active_table_error = None;
                    self.doc.pending_table_action = None;
                    self.doc.active_table_loading = false;
                    self.doc.active_pdf = None;
                    self.doc.active_pdf_loading = false;
                    self.doc.active_pdf_page_image = None;
                    self.doc.active_html = None;
                    self.doc.active_html_section = None;
                    self.doc.active_word = None;
                    self.doc.active_word_section = None;
                    self.doc.active_deck = None;
                    self.doc.active_deck_loading = false;
                    self.doc.title = SharedString::from(norm_rel.clone());
                    self.refresh_active_structured_from_doc(&norm_rel, &req.new_content);
                    self.refresh_active_md_sections(&norm_rel, &req.new_content);
                    self.doc.content = SharedString::from(req.new_content);
                    self.sync_doc_views(window, cx);
                    if req.focus_target.is_some() || req.focus_line.is_some() {
                        self.focus_structured_post_save(
                            req.focus_target.as_deref(),
                            req.focus_line,
                            cx,
                        );
                    }
                    let loc_hint = match (req.focus_target.as_deref(), req.focus_line) {
                        (Some(t), Some(l)) => format!(" • {t} (L{l})"),
                        (Some(t), None) => format!(" • {t}"),
                        (None, Some(l)) => format!(" • L{l}"),
                        (None, None) => String::new(),
                    };
                    self.status_text = SharedString::from(format!(
                        "Approved & saved {norm_rel} (+{} / -{}){loc_hint}",
                        d.added, d.removed
                    ));
                }
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Write failed: {err}"));
            }
        }
        cx.notify();
    }


    pub(crate) fn approve_all_pending_ws_approvals(
        &mut self,
        mut window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if self.workspace.pending_approvals.is_empty() {
            return;
        }
        let queued: Vec<PendingWsApproval> = std::mem::take(&mut self.workspace.pending_approvals);
        self.workspace.pending_idx = 0;
        let root_opt = self.workspace.dir.clone();

        let mut saved: Vec<(String, String, Option<String>, Option<usize>)> = Vec::new();
        let mut applied_prompts: Vec<String> = Vec::new();
        let mut errors: Vec<String> = Vec::new();
        for req in queued {
            if let Some((0, tot)) = req.redline_counts()
                && tot > 0
            {
                continue;
            }
            let final_content = req.effective_new_content();
            if let ApprovalTarget::PromptDraft { selection, .. } = &req.target {
                let cur_val = self.prompt.input.read(cx).value().to_string();
                let (next_prompt, cursor_pos) = if let Some(range) = selection {
                    let mut start = range.start.min(cur_val.len());
                    while start > 0 && !cur_val.is_char_boundary(start) {
                        start -= 1;
                    }
                    let mut end = range.end.min(cur_val.len()).max(start);
                    while end > start && !cur_val.is_char_boundary(end) {
                        end -= 1;
                    }
                    let mut next = String::with_capacity(cur_val.len() + final_content.len());
                    next.push_str(&cur_val[..start]);
                    next.push_str(&final_content);
                    let pos = next.len();
                    next.push_str(&cur_val[end..]);
                    (next, pos)
                } else {
                    let next = final_content.clone();
                    let pos = next.len();
                    (next, pos)
                };
                if let Some(win) = window.as_deref_mut() {
                    self.prompt.input.update(cx, |ed, cx| {
                        ed.set_value(next_prompt.clone(), win, cx);
                        let pos = cursor_pos.min(next_prompt.len());
                        ed.set_selections(vec![(pos..pos, false)], cx);
                    });
                }
                self.on_prompt_changed(cx);
                applied_prompts.push(req.rel_path);
                continue;
            }
            let Some(ref root) = root_opt else {
                errors.push(format!("{}: no workspace attached", req.rel_path));
                continue;
            };
            let res: Result<String, anyhow::Error> = if let Some(wb) = req.workbook_write.as_ref() {
                write_workbook_file_with_source(
                    root,
                    &req.rel_path,
                    wb,
                    true,
                    BackupSource::AiEdit,
                )
                .map(|(r, _)| r)
            } else {
                write_workspace_file_with_source(
                    root,
                    &req.rel_path,
                    &final_content,
                    true,
                    BackupSource::AiEdit,
                )
                .map(|(r, _)| r)
            };
            match res {
                Ok(norm_rel) => {
                    if self.workspace.editing_file.as_deref() == Some(norm_rel.as_str())
                        && let Some(win) = window.as_deref_mut()
                    {
                        self.workspace.edit_original_content = final_content.clone();
                        self.prompt.input.update(cx, |ed, cx| {
                            ed.set_value(final_content.clone(), win, cx);
                        });
                    }
                    saved.push((norm_rel, final_content, req.focus_target, req.focus_line));
                }
                Err(err) => {
                    errors.push(format!("{}: {err}", req.rel_path));
                }
            }
        }

        if saved.is_empty() && !applied_prompts.is_empty() {
            self.restore_doc_after_prompt_approval(window, cx);
            if errors.is_empty() {
                self.status_text = SharedString::from(format!(
                    "Applied revision to {}",
                    applied_prompts.join(", ")
                ));
            } else {
                self.status_text = SharedString::from(format!(
                    "Applied {}; {} failed ({})",
                    applied_prompts.join(", "),
                    errors.len(),
                    errors.join("; ")
                ));
            }
            cx.notify();
            return;
        }
        self.workspace.approval_prev_doc = None;

        if let Some(ret_rel) = self.workspace.approval_return_doc.take()
            && self.active_editing_doc_rel().as_deref() == Some(ret_rel.as_str())
        {
            self.snap_doc_col_back_to_editor(&ret_rel, window, cx);
        } else if let Some((last_rel, last_content, focus_tgt, focus_ln)) = saved.last() {
            if is_table_path(std::path::Path::new(last_rel)) {
                self.load_table_workspace_doc(last_rel, true, window, cx);
            } else {
                self.doc.active_table = None;
                self.doc.active_table_error = None;
                self.doc.pending_table_action = None;
                self.doc.active_table_loading = false;
                self.doc.active_pdf = None;
                self.doc.active_pdf_loading = false;
                self.doc.active_pdf_page_image = None;
                self.doc.active_html = None;
                self.doc.active_html_section = None;
                self.doc.active_word = None;
                self.doc.active_word_section = None;
                self.doc.active_deck = None;
                self.doc.active_deck_loading = false;
                self.workspace.active_doc = Some(last_rel.clone());
                self.doc.title = SharedString::from(last_rel.clone());
                self.refresh_active_structured_from_doc(last_rel, last_content);
                self.refresh_active_md_sections(last_rel, last_content);
                self.doc.content = SharedString::from(last_content.clone());
                self.sync_doc_views(window, cx);
                if focus_tgt.is_some() || focus_ln.is_some() {
                    self.focus_structured_post_save(focus_tgt.as_deref(), *focus_ln, cx);
                }
            }
        }
        self.refresh_workspace_files();
        self.refresh_pinned_context_cache();
        self.trigger_workspace_index_sync(cx);
        self.persist_active_workspace();
        self.refresh_predictive_sources();

        if errors.is_empty() {
            let names = saved
                .iter()
                .map(|(r, _, _, _)| r.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            self.status_text = SharedString::from(format!(
                "Approved & saved all {} file(s): {names}",
                saved.len()
            ));
        } else {
            self.status_text = SharedString::from(format!(
                "Saved {} file(s); {} failed ({})",
                saved.len(),
                errors.len(),
                errors.join("; ")
            ));
        }
        cx.notify();
    }


    pub(crate) fn enter_zen_mode_internal(
        &mut self,
        persist: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.layout.maximized_pane = None;
        self.workspace.panel_open = false;
        self.comfy.modal_open = false;
        self.overlays.skills_modal_open = false;
        self.overlays.font_modal_open = false;
        self.overlays.help_modal = None;
        self.results.global_search_open = false;
        self.results.find_bar_open = false;
        self.overlays.active_picker = None;
        self.prompt.history_popup_open = false;
        self.prompt.predictive_popup_open = false;
        self.prompt.slash_matches.clear();

        if self.layout.kobo_mode {
            self.layout.kobo_mode = false;
            if let Some(prev_bar) = self.kobo.pre_kobo_bar_mode.take() {
                self.layout.model_bar_mode = prev_bar;
            }
        }
        self.layout.zen_mode = true;
        if self.workspace.editing_file.is_none()
            && self.workspace.dir.is_some()
            && (self.workspace.active_doc.is_some() || !self.workspace.files.is_empty())
        {
            self.start_edit_ws_file_in_prompt(None, window, cx);
            self.layout.zen_auto_opened_doc = self.workspace.editing_file.is_some();
        } else {
            self.layout.zen_auto_opened_doc = false;
        }
        if persist {
            self.persist_session_workspace_layout_mode();
        }
        self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
        self.status_text = SharedString::from(
            "Shosai (書斎) Mode — Alt+I Smart Companion • Ctrl+S Save • Alt+D Reference/Preview • Ctrl+Alt+Z Exit",
        );
        cx.notify();
    }

    pub(crate) fn toggle_zen_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.layout.maximized_pane = None;
        if !self.layout.zen_mode {
            self.enter_zen_mode_internal(true, window, cx);
            return;
        } else {
            self.ai_drawer.open = false;
            self.overlays.active_picker = None;
            if self.workspace.zen_redline.is_some() {
                self.finish_zen_redline(window, cx);
            }
            if self.layout.zen_auto_opened_doc && self.workspace.editing_file.is_some() {
                self.save_ws_file_from_prompt(true, false, window, cx);
            }
            self.layout.zen_mode = false;
            self.layout.zen_auto_opened_doc = false;
            self.persist_session_workspace_layout_mode();
            self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
            self.status_text = SharedString::from("Exited Shosai Mode");
        }
        cx.notify();
    }

    /// Enters in-place word-level Editorial Redline review right inside Zen Mode's centered writing
    /// sheet (zero layout shift, no programmer diff pane). Returns the number of suggestions found
    /// (0 if `new_content` matches the live draft verbatim).
    pub(crate) fn enter_zen_redline(
        &mut self,
        rel_path: Option<String>,
        new_content: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> usize {
        let old_content = self.prompt.input.read(cx).value().to_string();
        let redline = EditorialRedline::build(rel_path, &old_content, new_content);
        let count = redline.change_count;
        if count == 0 {
            self.status_text = SharedString::from("Draft already clean (0 suggestions)");
            cx.notify();
            return 0;
        }
        let first_id = redline.pending_ids().into_iter().next().unwrap_or(0);
        self.workspace.zen_redline = Some(ZenRedlineState {
            redline,
            active_change: first_id,
            scroll: ScrollHandle::new(),
        });
        window.focus(&self.workspace.zen_redline_focus, cx);
        self.status_text = SharedString::from(format!(
            "Redline: {count} suggestion(s) — F8/↓ step • Enter/Alt+Y accept • Alt+N reject • Esc write"
        ));
        cx.notify();
        count
    }

    pub(crate) fn step_zen_redline(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(ref mut st) = self.workspace.zen_redline else {
            return;
        };
        let pending = st.redline.pending_ids();
        if pending.is_empty() {
            return;
        }
        let next_id = match pending.iter().position(|&id| id == st.active_change) {
            Some(pos) => {
                if forward {
                    pending[(pos + 1) % pending.len()]
                } else {
                    pending[(pos + pending.len() - 1) % pending.len()]
                }
            }
            None => pending[0],
        };
        st.active_change = next_id;
        cx.notify();
    }

    pub(crate) fn resolve_zen_redline_change(
        &mut self,
        change_id: usize,
        accept: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let should_finish = {
            let Some(ref mut st) = self.workspace.zen_redline else {
                return;
            };
            let decision = if accept {
                RedlineDecision::Accepted
            } else {
                RedlineDecision::Rejected
            };
            if !st.redline.set_decision(change_id, decision) {
                return;
            }
            let pending = st.redline.pending_ids();
            if pending.is_empty() {
                true
            } else {
                // Advance cleanly to the next pending change after `change_id` (wrapping around)
                st.active_change = pending
                    .iter()
                    .copied()
                    .find(|&id| id > change_id)
                    .unwrap_or(pending[0]);
                false
            }
        };
        if should_finish {
            self.finish_zen_redline(window, cx);
        } else {
            cx.notify();
        }
    }

    pub(crate) fn resolve_zen_redline_active(
        &mut self,
        accept: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(active_id) = self.workspace.zen_redline.as_ref().map(|s| s.active_change) else {
            return;
        };
        self.resolve_zen_redline_change(active_id, accept, window, cx);
    }

    pub(crate) fn accept_all_zen_redline(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ref mut st) = self.workspace.zen_redline {
            st.redline.accept_all_pending();
        }
        self.finish_zen_redline(window, cx);
    }

    /// Commits all `Accepted` redline changes into the live Zen editor buffer (never auto-saves
    /// to disk so the writer stays in full control of `Ctrl+S` / `Ctrl+Z`) and returns cursor focus
    /// straight to the live editor.
    pub(crate) fn finish_zen_redline(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(st) = self.workspace.zen_redline.take() else {
            return;
        };
        let accepted = st.redline.accepted_count();
        let total = st.redline.change_count;
        if accepted > 0 {
            let next_text = st.redline.materialize();
            self.prompt.input.update(cx, |ed, cx| {
                ed.set_value(next_text, window, cx);
                ed.focus(window, cx);
            });
            self.on_prompt_changed(cx);
            self.status_text = SharedString::from(format!(
                "Applied {accepted} of {total} suggestion(s) to draft — Ctrl+S to save"
            ));
        } else {
            self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
            self.status_text = SharedString::from("Returned to draft — no suggestions applied");
        }
        cx.notify();
    }


    pub(crate) fn save_active_doc_shortcut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.workspace.zen_redline.is_some() {
            self.finish_zen_redline(window, cx);
        }
        if self.doc.active_table_editor.is_some() {
            self.save_table_editor_to_disk(false, Some(window), cx);
        } else if self.workspace.editing_file.is_some() {
            self.save_ws_file_from_prompt(false, false, window, cx);
            if self.layout.zen_mode && self.layout.zen_preview_open {
                self.snapshot_zen_preview_from_editor(cx);
            }
        } else {
            self.status_text =
                SharedString::from("No Workspace file open in editor (press Alt+E to edit active doc)");
            cx.notify();
        }
    }

    // ─── Phase 19: Workspace FTS5 Index, Context Pin Tray & 1.5s Smart Disk Watcher ───

    pub(crate) fn persist_pinned_context(&mut self) {
        let _ = self
            .store
            .update_session_pinned_context(&self.active_session_id, &self.workspace.pinned_context);
        if let Some(s) = self
            .sessions
            .iter_mut()
            .find(|s| s.id == self.active_session_id)
        {
            s.pinned_context = self.workspace.pinned_context.clone();
        }
    }

    pub(crate) fn refresh_pinned_context_cache(&mut self) {
        let Some(root) = self.workspace.dir.as_deref() else {
            self.workspace.pinned_resolved.clear();
            return;
        };
        self.workspace.pinned_resolved = self
            .workspace
            .pinned_context
            .iter()
            .map(|p| resolve_workspace_pin(root, p))
            .collect();
    }

    /// Returns the canonical `WorkspacePin` corresponding to what the user is currently focused on
    /// in the Document Panel (e.g. `spec.md::Security`, `budget.xlsx::Summary`, or `notes.md`).
    pub(crate) fn current_focus_workspace_pin(&self) -> Option<WorkspacePin> {
        let active_rel = self.workspace.active_doc.as_deref()?;
        let (addr, _) = self.doc_breadcrumb_address();
        if let Some((_, node_part)) = addr.split_once("::") {
            let clean_node = node_part.trim();
            if !clean_node.is_empty() {
                return Some(WorkspacePin::new(
                    active_rel.to_string(),
                    Some(clean_node.to_string()),
                ));
            }
        }
        Some(WorkspacePin::new(active_rel.to_string(), None))
    }

    pub(crate) fn pin_workspace_target(&mut self, mut pin: WorkspacePin, cx: &mut Context<Self>) {
        if self.workspace.dir.is_none() {
            self.status_text = SharedString::from("Attach a Workspace folder (Alt+W) before pinning");
            cx.notify();
            return;
        }
        if let Some(resolved_rel) = self.resolve_workspace_rel_by_name(&pin.rel_path) {
            pin.rel_path = resolved_rel;
        }
        if self
            .workspace
            .pinned_context
            .iter()
            .any(|p| p.same_target(&pin))
        {
            self.status_text = SharedString::from(format!("Already pinned: {}", pin.canonical_address()));
            cx.notify();
            return;
        }
        if self.workspace.pinned_context.len() >= MAX_WORKSPACE_PINS {
            self.status_text = SharedString::from(format!(
                "Context Pin Tray full ({MAX_WORKSPACE_PINS}/{MAX_WORKSPACE_PINS}) — unpin an item first"
            ));
            cx.notify();
            return;
        }
        let addr = pin.canonical_address();
        self.workspace.pinned_context.push(pin);
        self.persist_pinned_context();
        self.refresh_pinned_context_cache();
        self.status_text = SharedString::from(format!("Pinned `{addr}` into Context Pin Tray"));
        cx.notify();
    }

    pub(crate) fn unpin_workspace_target(&mut self, pin: &WorkspacePin, cx: &mut Context<Self>) {
        let before = self.workspace.pinned_context.len();
        self.workspace
            .pinned_context
            .retain(|p| !p.same_target(pin));
        if self.workspace.pinned_context.len() != before {
            self.persist_pinned_context();
            self.refresh_pinned_context_cache();
            self.status_text = SharedString::from(format!("Unpinned `{}`", pin.canonical_address()));
            cx.notify();
        }
    }

    pub(crate) fn unpin_workspace_index(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx >= self.workspace.pinned_context.len() {
            return;
        }
        let removed = self.workspace.pinned_context.remove(idx);
        self.persist_pinned_context();
        self.refresh_pinned_context_cache();
        self.status_text = SharedString::from(format!("Unpinned `{}`", removed.canonical_address()));
        cx.notify();
    }

    pub(crate) fn toggle_workspace_pin(&mut self, mut pin: WorkspacePin, cx: &mut Context<Self>) {
        if let Some(resolved_rel) = self.resolve_workspace_rel_by_name(&pin.rel_path) {
            pin.rel_path = resolved_rel;
        }
        if self
            .workspace
            .pinned_context
            .iter()
            .any(|p| p.same_target(&pin))
        {
            self.unpin_workspace_target(&pin, cx);
        } else {
            self.pin_workspace_target(pin, cx);
        }
    }

    pub(crate) fn clear_workspace_pins(&mut self, cx: &mut Context<Self>) {
        if self.workspace.pinned_context.is_empty() {
            return;
        }
        self.workspace.pinned_context.clear();
        self.workspace.pinned_resolved.clear();
        self.persist_pinned_context();
        self.status_text = SharedString::from("Cleared all Context Pin Tray items");
        cx.notify();
    }

    pub(crate) fn handle_pin_slash_command(&mut self, arg: &str, cx: &mut Context<Self>) {
        let trimmed = arg.trim();
        if trimmed.eq_ignore_ascii_case("clear") || trimmed.eq_ignore_ascii_case("all") {
            self.clear_workspace_pins(cx);
            return;
        }
        let low = trimmed.to_ascii_lowercase();
        if let Some(prefix_len) = ["off", "remove", "rm"]
            .iter()
            .find(|p| {
                low.starts_with(**p)
                    && (trimmed.len() == p.len()
                        || trimmed[p.len()..].starts_with(char::is_whitespace))
            })
            .map(|p| p.len())
        {
            self.handle_unpin_slash_command(trimmed[prefix_len..].trim(), cx);
            return;
        }
        let target = if trimmed.is_empty() {
            match self.current_focus_workspace_pin() {
                Some(p) => p,
                None => {
                    self.status_text = SharedString::from(
                        "Open a Workspace doc or pass an address: /pin file.md::Section",
                    );
                    cx.notify();
                    return;
                }
            }
        } else {
            match WorkspacePin::parse(trimmed) {
                Some(p) => p,
                None => {
                    self.status_text = SharedString::from(
                        "Usage: /pin [file.md | file.md::node | off <target> | clear]",
                    );
                    cx.notify();
                    return;
                }
            }
        };
        self.pin_workspace_target(target, cx);
    }

    pub(crate) fn handle_unpin_slash_command(&mut self, arg: &str, cx: &mut Context<Self>) {
        let trimmed = arg.trim();
        if trimmed.eq_ignore_ascii_case("all") || trimmed.eq_ignore_ascii_case("clear") {
            self.clear_workspace_pins(cx);
            return;
        }
        if trimmed.is_empty() {
            if let Some(cur) = self.current_focus_workspace_pin()
                && self
                    .workspace
                    .pinned_context
                    .iter()
                    .any(|p| p.same_target(&cur))
            {
                self.unpin_workspace_target(&cur, cx);
                return;
            }
            if !self.workspace.pinned_context.is_empty() {
                let last = self.workspace.pinned_context.len() - 1;
                self.unpin_workspace_index(last, cx);
            } else {
                self.status_text = SharedString::from("Context Pin Tray is already empty");
                cx.notify();
            }
            return;
        }
        let low = trimmed.to_ascii_lowercase();
        if let Some(pos) = self.workspace.pinned_context.iter().position(|p| {
            p.canonical_address().eq_ignore_ascii_case(&low)
                || p.rel_path.eq_ignore_ascii_case(&low)
                || p.short_label().eq_ignore_ascii_case(&low)
                || p.canonical_address().to_ascii_lowercase().contains(&low)
        }) {
            self.unpin_workspace_index(pos, cx);
        } else {
            self.status_text = SharedString::from(format!("No pin matching `{trimmed}`"));
            cx.notify();
        }
    }

    pub(crate) fn trigger_workspace_index_sync(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.workspace.dir.clone() else {
            self.workspace.index_busy = false;
            return;
        };
        if cfg!(test) {
            let _ = self.store.sync_workspace_index(&root);
            self.workspace.file_stamps = scan_workspace_file_stamps(&root, 400);
            self.workspace.index_busy = false;
            return;
        }
        self.workspace.index_seq = self.workspace.index_seq.wrapping_add(1);
        let seq = self.workspace.index_seq;
        self.workspace.index_busy = true;
        let db_path = self.store.db_path().to_path_buf();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let res = rt
                .spawn_blocking(move || {
                    let bg_store = JinraiStore::open(&db_path)?;
                    let report = bg_store.sync_workspace_index(&root)?;
                    let stamps = scan_workspace_file_stamps(&root, 400);
                    Ok::<_, anyhow::Error>((report, stamps))
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                if app.workspace.index_seq != seq {
                    return;
                }
                app.workspace.index_busy = false;
                if let Ok(Ok((report, stamps))) = res {
                    app.workspace.file_stamps = stamps;
                    if report.reindexed > 0 || report.removed > 0 {
                        app.refresh_pinned_context_cache();
                        if app.results.global_search_open {
                            app.recompute_global_search(cx);
                            return;
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn mark_workspace_self_write(&mut self, rel_path: &str) {
        let norm = rel_path.trim().replace('\\', "/");
        if norm.is_empty() {
            return;
        }
        self.workspace
            .self_write_guards
            .insert(norm.clone(), Instant::now());
        if let Some(root) = self.workspace.dir.as_deref()
            && let Ok((abs, canonical_rel)) = resolve_workspace_path(root, &norm, true)
            && let Ok(meta) = std::fs::metadata(&abs)
        {
            let mtime_ns = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_nanos().min(i64::MAX as u128) as i64)
                .unwrap_or(0);
            self.workspace.file_stamps.insert(
                canonical_rel.clone(),
                FileStatStamp {
                    mtime_ns,
                    size_bytes: meta.len(),
                },
            );
            self.workspace
                .self_write_guards
                .insert(canonical_rel, Instant::now());
        }
    }

    /// Runs one lightweight stat check against `self.workspace.file_stamps` (Approach 2B).
    /// Suppresses Jinrai's own recent writes, refreshes the file list + FTS5 index + Pin Tray,
    /// silently reloads view-only open docs, and flags an inline conflict banner only when
    /// an actively edited or approval-queued file changed externally on disk.
    pub(crate) fn check_workspace_disk_changes(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> WorkspaceDiskDiff {
        let Some(root) = self.workspace.dir.clone() else {
            return WorkspaceDiskDiff::default();
        };
        let curr = scan_workspace_file_stamps(&root, 400);
        if self.workspace.file_stamps.is_empty() {
            self.workspace.file_stamps = curr;
            return WorkspaceDiskDiff::default();
        }
        let mut diff = diff_workspace_stamps(&self.workspace.file_stamps, &curr);
        self.workspace.file_stamps = curr;

        // Prune expired self-write guards (> 2.5s) and filter out Jinrai's own writes
        let now = Instant::now();
        self.workspace
            .self_write_guards
            .retain(|_, ts| now.duration_since(*ts) < Duration::from_millis(2500));
        diff.added
            .retain(|rel| !self.workspace.self_write_guards.contains_key(rel));
        diff.modified
            .retain(|rel| !self.workspace.self_write_guards.contains_key(rel));
        if diff.is_empty() {
            return diff;
        }

        self.refresh_workspace_files();
        self.refresh_pinned_context_cache();
        self.trigger_workspace_index_sync(cx);

        if let Some(active_rel) = self.workspace.active_doc.clone() {
            if diff.modified.iter().any(|r| r.eq_ignore_ascii_case(&active_rel)) {
                let has_unsaved_edit = self
                    .workspace
                    .editing_file
                    .as_deref()
                    .is_some_and(|e| e.eq_ignore_ascii_case(&active_rel))
                    || self
                        .doc
                        .active_table_editor
                        .as_ref()
                        .is_some_and(|te| te.rel_path.eq_ignore_ascii_case(&active_rel))
                    || self
                        .workspace
                        .pending_approvals
                        .iter()
                        .any(|p| p.rel_path.eq_ignore_ascii_case(&active_rel));
                if has_unsaved_edit {
                    self.workspace.disk_conflict_file = Some(active_rel.clone());
                    self.status_text = SharedString::from(format!(
                        "⚠ {active_rel} changed on disk — Reload from Disk or Keep My Edits"
                    ));
                } else {
                    self.workspace.disk_conflict_file = None;
                    self.restore_workspace_doc(&active_rel, window, cx);
                    self.status_text =
                        SharedString::from(format!("Reloaded {active_rel} from disk"));
                }
            } else if diff.removed.iter().any(|r| r.eq_ignore_ascii_case(&active_rel)) {
                self.status_text = SharedString::from(format!("⚠ {active_rel} was removed on disk"));
            }
        }
        cx.notify();
        diff
    }

    pub(crate) fn reload_disk_conflict_file(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(rel) = self.workspace.disk_conflict_file.take() else {
            return;
        };
        if self
            .workspace
            .editing_file
            .as_deref()
            .is_some_and(|e| e.eq_ignore_ascii_case(&rel))
        {
            self.cancel_edit_ws_file(window, cx);
        }
        if self
            .doc
            .active_table_editor
            .as_ref()
            .is_some_and(|te| te.rel_path.eq_ignore_ascii_case(&rel))
        {
            self.doc.active_table_editor = None;
        }
        self.workspace
            .pending_approvals
            .retain(|p| !p.rel_path.eq_ignore_ascii_case(&rel));
        if self.workspace.pending_idx >= self.workspace.pending_approvals.len() {
            self.workspace.pending_idx = 0;
        }
        self.restore_workspace_doc(&rel, Some(window), cx);
        self.refresh_pinned_context_cache();
        self.status_text = SharedString::from(format!("Reloaded {rel} from disk"));
        cx.notify();
    }

    pub(crate) fn keep_my_edits_for_disk_conflict(&mut self, cx: &mut Context<Self>) {
        if let Some(rel) = self.workspace.disk_conflict_file.take() {
            self.status_text =
                SharedString::from(format!("Keeping your in-memory edits for {rel}"));
            cx.notify();
        }
    }

    pub(crate) fn start_workspace_disk_watcher(&self, cx: &mut Context<Self>) {
        if cfg!(test) {
            return;
        }
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(1500))
                    .await;
                let alive = this
                    .update(cx, |app, cx| {
                        if app.workspace.dir.is_some() && !app.llm.busy {
                            app.check_workspace_disk_changes(None, cx);
                        }
                    })
                    .is_ok();
                if !alive {
                    break;
                }
            }
        })
        .detach();
    }

    pub(crate) fn open_doc_history(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.workspace.dir.clone() else {
            self.status_text = SharedString::from("Attach a Workspace (Alt+W) to view backup history");
            cx.notify();
            return;
        };
        let Some(rel) = self.workspace.active_doc.clone() else {
            self.status_text = SharedString::from("Open a workspace file first to view backup history");
            cx.notify();
            return;
        };
        let entries = list_file_backups(&root, &rel).unwrap_or_default();
        if entries.is_empty() {
            self.doc.history_open = false;
            self.doc.history_entries.clear();
            self.doc.history_diff_preview = None;
            self.status_text = SharedString::from(format!(
                "No .jinrai-backups/ snapshots yet for {rel}"
            ));
            cx.notify();
            return;
        }
        self.doc.history_rel_path = Some(rel.clone());
        self.doc.history_entries = entries;
        self.doc.history_selected = 0;
        self.doc.history_open = true;
        if !self.layout.zen_mode {
            self.layout.doc_col_open = true;
        }
        self.select_doc_history_snapshot(0, window, cx);
    }

    pub(crate) fn select_doc_history_snapshot(
        &mut self,
        idx: usize,
        _window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.workspace.dir.clone() else {
            return;
        };
        let Some(rel) = self.doc.history_rel_path.clone() else {
            return;
        };
        let Some(entry) = self.doc.history_entries.get(idx).cloned() else {
            return;
        };
        self.doc.history_selected = idx;
        match diff_file_against_backup(&root, &rel, &entry.path) {
            Ok(preview) => {
                let md = if preview.diff.unified.trim().is_empty() {
                    format!(
                        "**Identical to current `{rel}`** — snapshot `{}` (`{}`) matches disk.",
                        entry.timestamp_display,
                        entry.source.label()
                    )
                } else {
                    format!(
                        "```diff\n{}\n```",
                        preview.diff.unified.trim_end()
                    )
                };
                self.doc.history_diff_state.update(cx, |st, cx| {
                    st.set_text(&md, cx);
                });
                self.status_text = SharedString::from(format!(
                    "History: {rel} @ {} ({} • +{} / -{})",
                    entry.timestamp_display,
                    entry.source.label(),
                    preview.diff.added,
                    preview.diff.removed
                ));
                self.doc.history_diff_preview = Some(preview);
            }
            Err(err) => {
                self.doc.history_diff_preview = None;
                self.status_text = SharedString::from(format!("Cannot diff snapshot: {err}"));
            }
        }
        cx.notify();
    }

    pub(crate) fn restore_selected_doc_history(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.workspace.dir.clone() else {
            return;
        };
        let Some(rel) = self.doc.history_rel_path.clone() else {
            return;
        };
        let Some(entry) = self
            .doc
            .history_entries
            .get(self.doc.history_selected)
            .cloned()
        else {
            return;
        };
        match restore_file_from_backup(&root, &rel, &entry.path) {
            Ok(outcome) => {
                self.mark_workspace_self_write(&outcome.rel_path);
                self.doc.history_open = false;
                self.doc.history_diff_preview = None;
                self.open_workspace_doc(&outcome.rel_path, window, cx);
                self.refresh_workspace_files();
                self.refresh_pinned_context_cache();
                self.trigger_workspace_index_sync(cx);
                self.status_text = SharedString::from(format!(
                    "Restored {} from {} ({}) — previous state saved to .jinrai-backups/",
                    outcome.rel_path,
                    entry.timestamp_display,
                    entry.source.label()
                ));
                cx.notify();
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Restore failed: {err}"));
                cx.notify();
            }
        }
    }

    pub(crate) fn close_doc_history(&mut self, cx: &mut Context<Self>) {
        self.doc.history_open = false;
        self.doc.history_diff_preview = None;
        cx.notify();
    }

    pub(crate) fn undo_last_doc_edit(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(rel) = self.workspace.active_doc.clone() else {
            self.status_text =
                SharedString::from("Open a workspace file first to undo its last edit");
            cx.notify();
            return;
        };
        let _ = self.undo_doc_edit_for_rel(&rel, false, window, cx);
    }

    /// Restores `rel` to its most recent `.jinrai-backups/` snapshot (saving a `Pre-Restore`
    /// backup first so even a rollback is reversible). When `post_to_results` is `true`, appends
    /// a zero-token local confirmation turn into Results (used by natural-language rollback).
    pub(crate) fn undo_doc_edit_for_rel(
        &mut self,
        rel: &str,
        post_to_results: bool,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(root) = self.workspace.dir.clone() else {
            self.status_text = SharedString::from("Attach a Workspace (Alt+W) first");
            cx.notify();
            return false;
        };
        let entries = list_file_backups(&root, rel).unwrap_or_default();
        let Some(latest) = entries
            .iter()
            .find(|e| is_valid_backup_snapshot(&e.path, rel))
        else {
            let msg = format!(
                "No valid backup snapshots found for `{rel}` in `.jinrai-backups/` — nothing to roll back."
            );
            self.status_text = SharedString::from(msg.clone());
            if post_to_results {
                let sid = self.active_session_id.clone();
                if let Ok(turn) =
                    self.store
                        .append_turn(&sid, "assistant", &msg, "", "Jinrai (Local Backup)")
                {
                    self.turns.push(turn);
                    self.sync_results_views(None, cx);
                }
            }
            cx.notify();
            return false;
        };
        match restore_file_from_backup(&root, rel, &latest.path) {
            Ok(outcome) => {
                self.mark_workspace_self_write(&outcome.rel_path);
                self.doc.history_open = false;
                self.doc.history_diff_preview = None;
                self.open_workspace_doc(&outcome.rel_path, window, cx);
                self.refresh_workspace_files();
                self.refresh_pinned_context_cache();
                self.trigger_workspace_index_sync(cx);
                let status = format!(
                    "Undid last edit to {} (restored {} • {})",
                    outcome.rel_path,
                    latest.timestamp_display,
                    latest.source.label()
                );
                self.status_text = SharedString::from(status);
                if post_to_results {
                    let reply = format!(
                        "Rolled back `{}` to snapshot **{}** ({}) — previous state saved to `.jinrai-backups/` (`Pre-Restore`, 0 LLM tokens). Run `/history` to pick any older snapshot.",
                        outcome.rel_path,
                        latest.timestamp_display,
                        latest.source.label()
                    );
                    let sid = self.active_session_id.clone();
                    if let Ok(turn) = self.store.append_turn(
                        &sid,
                        "assistant",
                        &reply,
                        "",
                        "Jinrai (Local Backup)",
                    ) {
                        self.turns.push(turn);
                        self.sync_results_views(None, cx);
                    }
                }
                cx.notify();
                true
            }
            Err(err) => {
                let msg = format!("Undo edit failed for `{rel}`: {err}");
                self.status_text = SharedString::from(msg.clone());
                if post_to_results {
                    let sid = self.active_session_id.clone();
                    if let Ok(turn) =
                        self.store
                            .append_turn(&sid, "assistant", &msg, "", "Jinrai (Local Backup)")
                    {
                        self.turns.push(turn);
                        self.sync_results_views(None, cx);
                    }
                }
                cx.notify();
                false
            }
        }
    }

    /// Asks the active LLM to repair a syntax error in the currently open text/structured file
    /// (JSON/YAML/TOML/XML/CSV), injecting exact parser line/column diagnostics into context.
    pub(crate) fn ask_ai_to_fix_active_doc_syntax(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(rel) = self.workspace.active_doc.clone() else {
            return;
        };
        if is_binary_workspace_path(std::path::Path::new(&rel)) {
            self.status_text = SharedString::from(format!(
                "`{rel}` is a binary file — use Restore Last Backup instead of Smart Fix"
            ));
            cx.notify();
            return;
        }
        let prompt = if let Some(doc) = self.doc.active_structured.as_ref()
            && let StructuredValidation::Invalid { line, col, message } = &doc.validation
        {
            format!("Fix the syntax error in {rel} at L{line}:{col} ({message}).")
        } else if let Some(err) = self.doc.active_table_error.as_ref() {
            format!("Fix the formatting/syntax error in {rel} ({err}).")
        } else {
            format!("Fix any syntax error in {rel}.")
        };
        self.prompt.intent_override = IntentOverride::Edit;
        self.set_prompt_text_at_end(prompt, false, window, cx);
        self.send_prompt(window, cx);
    }

}
