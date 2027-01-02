use crate::*;

impl JinraiApp {
    /// Pre-generates resized disk thumbnails off the UI thread so full-res ComfyUI PNGs never hitch GPUI.
    pub(crate) fn prewarm_session_thumbnails(&self, markdown: &str, cx: &mut Context<Self>) {
        if cfg!(test) {
            return;
        }
        let Some(cache_dir) = self.thumbs_dir.clone() else {
            return;
        };
        let thumb_px = self.config.comfyui.thumb_px;
        let missing: Vec<PathBuf> = extract_local_file_paths(markdown)
            .into_iter()
            .filter(|p| p.is_file() && lookup_cached_thumbnail(p, &cache_dir, thumb_px).is_none())
            .collect();
        if missing.is_empty() {
            return;
        }
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let generated = rt
                .spawn_blocking(move || {
                    let mut count = 0usize;
                    for src in missing {
                        if ensure_thumbnail(&src, &cache_dir, thumb_px).is_ok() {
                            count += 1;
                        }
                    }
                    count
                })
                .await
                .unwrap_or(0);
            if generated > 0 {
                invalidate_markdown_image_cache();
                let _ = this.update(cx, |_app, cx| {
                    cx.notify();
                });
            }
        })
        .detach();
    }


    pub(crate) fn active_comfy_auth_header(&self) -> Option<(String, String)> {
        let prof = self.config.providers.active_comfy(&self.comfy.edit_id);
        let tok = self.llm.secrets.resolve_comfy_profile_token(&prof.id);
        prof.build_auth_header(tok.as_deref())
    }


    pub(crate) fn sync_active_comfy_into_legacy(&mut self) {
        let prof = self.config.providers.active_comfy(&self.comfy.edit_id);
        self.config.comfyui.url = prof.url;
        self.config.comfyui.auth_mode = prof.auth_mode;
        self.config.comfyui.auth_username = prof.auth_username;
        self.config.comfyui.auth_header_name = prof.auth_header_name;
    }


    pub(crate) fn load_comfy_profile_into_editor(
        &mut self,
        comfy_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(prof) = self.config.providers.find_comfy_by_id(comfy_id).cloned() else {
            return;
        };
        self.comfy.edit_id = prof.id.clone();
        self.config.providers.default_comfy_id = prof.id.clone();
        self.sync_active_comfy_into_legacy();
        self.comfy.conn_status = SharedString::default();
        self.comfy.auth_revealed = false;
        let raw_tok = self.llm.secrets.raw_comfy_token(&prof.id);
        let user_or_hdr = match prof.auth_mode {
            ComfyAuthMode::Header => prof.auth_header_name.clone(),
            _ => prof.auth_username.clone(),
        };
        self.comfy.name_input.update(cx, |inp, cx| {
            inp.set_value(prof.name.clone(), window, cx);
        });
        self.comfy.url_input.update(cx, |inp, cx| {
            inp.set_value(prof.url.clone(), window, cx);
        });
        self.comfy.auth_user_input.update(cx, |inp, cx| {
            inp.set_value(user_or_hdr, window, cx);
        });
        self.comfy.auth_token_input.update(cx, |inp, cx| {
            inp.set_masked(true, window, cx);
            inp.set_value(raw_tok, window, cx);
        });
        self.persist_config();
        cx.notify();
    }


    pub(crate) fn save_current_comfy_profile_edit(&mut self, cx: &mut Context<Self>) {
        let name = self.comfy.name_input.read(cx).value().trim().to_string();
        let url = self
            .comfy.url_input
            .read(cx)
            .value()
            .trim()
            .trim_end_matches('/')
            .to_string();
        let auth_user_or_hdr = self.comfy.auth_user_input.read(cx).value().trim().to_string();
        let token = self.comfy.auth_token_input.read(cx).value().trim().to_string();
        let edit_id = self.comfy.edit_id.clone();
        if let Some(prof) = self.config.providers.find_comfy_by_id_mut(&edit_id) {
            if !name.is_empty() {
                prof.name = name;
            }
            if !url.is_empty() {
                prof.url = url;
            }
            match prof.auth_mode {
                ComfyAuthMode::Basic => prof.auth_username = auth_user_or_hdr,
                ComfyAuthMode::Header => {
                    if !auth_user_or_hdr.is_empty() {
                        prof.auth_header_name = auth_user_or_hdr;
                    }
                }
                _ => {}
            }
        }
        self.llm.secrets.set_comfy_token(&edit_id, &token);
        self.sync_active_comfy_into_legacy();
    }


    pub(crate) fn add_comfy_preset(
        &mut self,
        mut preset: ComfyProviderConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.save_current_comfy_profile_edit(cx);
        let base_id = preset.id.clone();
        let mut idx = 2usize;
        while self.config.providers.find_comfy_by_id(&preset.id).is_some() {
            preset.id = format!("{base_id}-{idx}");
            preset.name = format!(
                "{} #{idx}",
                preset.name.split(" #").next().unwrap_or(&preset.name)
            );
            idx += 1;
        }
        let new_id = preset.id.clone();
        self.config.providers.comfy.push(preset);
        self.persist_config();
        self.load_comfy_profile_into_editor(&new_id, window, cx);
        self.status_text = SharedString::from(format!("Added ComfyUI server '{new_id}'"));
        cx.notify();
    }


    pub(crate) fn request_delete_edited_comfy_profile(&mut self, cx: &mut Context<Self>) {
        if self.config.providers.comfy.len() <= 1 {
            let msg = SharedString::from("Keep at least one ComfyUI server configured");
            self.comfy.conn_status = msg.clone();
            self.status_text = msg;
            cx.notify();
            return;
        }
        let prof = self.config.providers.active_comfy(&self.comfy.edit_id);
        self.overlays.active_picker = None;
        self.overlays.pending_delete_provider =
            Some((ProvidersModalTab::ComfyUi, prof.id, prof.name));
        cx.notify();
    }

    pub(crate) fn delete_edited_comfy_profile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.config.providers.comfy.len() <= 1 {
            let msg = SharedString::from("Keep at least one ComfyUI server configured");
            self.comfy.conn_status = msg.clone();
            self.status_text = msg;
            cx.notify();
            return;
        }
        let del_id = self.comfy.edit_id.clone();
        self.config.providers.comfy.retain(|p| p.id != del_id);
        self.llm.secrets.comfy.remove(&del_id);
        self.config.providers.normalize_comfy(&self.config.comfyui);
        let next_id = self.config.providers.default_comfy_id.clone();
        self.persist_config();
        self.persist_secrets();
        self.load_comfy_profile_into_editor(&next_id, window, cx);
        self.status_text = SharedString::from(format!("Removed ComfyUI server '{del_id}'"));
        cx.notify();
    }

    pub(crate) fn move_edited_comfy_provider(&mut self, delta: isize, cx: &mut Context<Self>) {
        self.save_current_comfy_profile_edit(cx);
        let id = self.comfy.edit_id.clone();
        if self.config.providers.move_comfy_provider(&id, delta) {
            self.persist_config();
            let dir_lbl = if delta < 0 { "up" } else { "down" };
            let name = self
                .config
                .providers
                .find_comfy_by_id(&id)
                .map(|p| p.name.as_str())
                .unwrap_or(id.as_str());
            self.status_text = SharedString::from(format!("Moved ComfyUI server '{name}' {dir_lbl}"));
            cx.notify();
        }
    }

    pub(crate) fn set_edited_comfy_as_default(&mut self, cx: &mut Context<Self>) {
        self.save_current_comfy_profile_edit(cx);
        let id = self.comfy.edit_id.clone();
        if self.config.providers.set_default_comfy_provider(&id) {
            self.persist_config();
            let name = self
                .config
                .providers
                .find_comfy_by_id(&id)
                .map(|p| p.name.as_str())
                .unwrap_or(id.as_str());
            self.status_text = SharedString::from(format!(
                "Default ComfyUI server set to '{name}'"
            ));
            cx.notify();
        }
    }

    pub(crate) fn apply_host_to_edited_comfy_url(
        &mut self,
        new_host: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cur = self.comfy.url_input.read(cx).value().to_string();
        let next = replace_url_host_preserving_port_path(&cur, new_host);
        self.comfy.url_input.update(cx, |inp, cx| {
            inp.set_value(next.clone(), window, cx);
            inp.focus(window, cx);
        });
        if !new_host.ends_with('.') {
            self.save_current_comfy_profile_edit(cx);
        }
        cx.notify();
    }


    pub(crate) fn retry_comfy_turn_at_1mp(
        &mut self,
        user_turn_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self
            .turns
            .iter()
            .find(|t| t.id == user_turn_id && t.role == "user")
            .cloned()
        else {
            self.status_text = SharedString::from("Entry not found in this session");
            cx.notify();
            return;
        };
        let overrides = RenderOverrides {
            megapixels: Some(1.0),
            batch_count: Some(1),
            ..RenderOverrides::default()
        };
        let prompt_for_comfy = if let Some((spec, arg)) = parse_slash_command(&target.content) {
            match spec.cmd {
                "/create-image" => parse_comfy_multiline_command(
                    &target.content,
                    "/create-image",
                    &self.comfy.workflows,
                )
                .map(|p| p.body)
                .unwrap_or(arg),
                "/render" => extract_latest_prompt_card(&self.turns).unwrap_or(arg),
                _ => extract_latest_prompt_card(&self.turns)
                    .unwrap_or_else(|| target.content.clone()),
            }
        } else {
            extract_latest_prompt_card(&self.turns).unwrap_or_else(|| target.content.clone())
        };
        if prompt_for_comfy.trim().is_empty() {
            self.retry_failed_turn_by_id(user_turn_id, window, cx);
            return;
        }
        self.render_in_comfy(prompt_for_comfy, overrides, Some(target.id), cx);
    }


    pub(crate) fn reload_comfy_workflows(&mut self, cx: &mut Context<Self>) {
        if let Some(dir) = self.comfy.workflows_dir.as_deref() {
            self.comfy.workflows = list_comfy_workflows(dir);
            let create_wfs = workflows_for_role(&self.comfy.workflows, WorkflowRole::Create);
            if self
                .comfy
                .active_workflow
                .as_deref()
                .map(|cur| {
                    if create_wfs.is_empty() {
                        !self.comfy.workflows.iter().any(|w| w.stem == cur)
                    } else {
                        !create_wfs.iter().any(|w| w.stem == cur)
                    }
                })
                .unwrap_or(true)
            {
                self.comfy.active_workflow = resolve_comfy_workflow_for_role(
                    &self.comfy.workflows,
                    WorkflowRole::Create,
                    None,
                )
                .or_else(|| resolve_comfy_workflow(&self.comfy.workflows, ""))
                .map(|w| w.stem);
            }
            let edit_wfs = workflows_for_role(&self.comfy.workflows, WorkflowRole::Edit);
            if self
                .comfy
                .active_edit_workflow
                .as_deref()
                .map(|cur| !edit_wfs.iter().any(|w| w.stem == cur))
                .unwrap_or(true)
            {
                self.comfy.active_edit_workflow = resolve_comfy_workflow_for_role(
                    &self.comfy.workflows,
                    WorkflowRole::Edit,
                    self.config.comfyui.default_edit_workflow.as_deref(),
                )
                .map(|w| w.stem);
            }
            let pose_wfs = workflows_for_role(&self.comfy.workflows, WorkflowRole::Pose);
            if self
                .comfy
                .active_pose_workflow
                .as_deref()
                .map(|cur| !pose_wfs.iter().any(|w| w.stem == cur))
                .unwrap_or(true)
            {
                self.comfy.active_pose_workflow = resolve_comfy_workflow_for_role(
                    &self.comfy.workflows,
                    WorkflowRole::Pose,
                    self.config.comfyui.default_pose_workflow.as_deref(),
                )
                .map(|w| w.stem);
            }
            let inp_wfs = workflows_for_masked_inpaint(&self.comfy.workflows);
            if self
                .comfy
                .active_inpaint_workflow
                .as_deref()
                .map(|cur| !inp_wfs.iter().any(|w| w.stem == cur))
                .unwrap_or(true)
            {
                let pref = self.config.comfyui.default_inpaint_workflow.as_deref();
                self.comfy.active_inpaint_workflow = pref
                    .and_then(|req| {
                        inp_wfs
                            .iter()
                            .find(|w| w.stem.eq_ignore_ascii_case(req))
                            .map(|w| w.stem.clone())
                    })
                    .or_else(|| {
                        resolve_comfy_workflow_for_role(&inp_wfs, WorkflowRole::Inpaint, pref)
                            .map(|w| w.stem)
                    })
                    .or_else(|| inp_wfs.first().map(|w| w.stem.clone()));
            }
            let out_wfs = workflows_for_outpaint(&self.comfy.workflows);
            if self
                .comfy
                .active_outpaint_workflow
                .as_deref()
                .map(|cur| !out_wfs.iter().any(|w| w.stem == cur))
                .unwrap_or(true)
            {
                self.comfy.active_outpaint_workflow = resolve_comfy_workflow_for_role(
                    &out_wfs,
                    WorkflowRole::Inpaint,
                    self.config
                        .comfyui
                        .default_outpaint_workflow
                        .as_deref()
                        .or(self.config.comfyui.default_inpaint_workflow.as_deref()),
                )
                .map(|w| w.stem);
            }
            let erase_wfs = workflows_for_erase(&self.comfy.workflows);
            if self
                .comfy
                .active_erase_workflow
                .as_deref()
                .map(|cur| !erase_wfs.iter().any(|w| w.stem == cur))
                .unwrap_or(true)
            {
                self.comfy.active_erase_workflow = resolve_comfy_erase_workflow(
                    &self.comfy.workflows,
                    self.config.comfyui.default_erase_workflow.as_deref(),
                )
                .map(|w| w.stem);
            }
            let cut_wfs = workflows_for_role(&self.comfy.workflows, WorkflowRole::Cutout);
            if self
                .comfy
                .active_cutout_workflow
                .as_deref()
                .map(|cur| !cut_wfs.iter().any(|w| w.stem == cur))
                .unwrap_or(true)
            {
                self.comfy.active_cutout_workflow = resolve_comfy_workflow_for_role(
                    &self.comfy.workflows,
                    WorkflowRole::Cutout,
                    self.config.comfyui.default_cutout_workflow.as_deref(),
                )
                .map(|w| w.stem);
            }
            let up_wfs = workflows_for_role(&self.comfy.workflows, WorkflowRole::Upscale);
            if self
                .comfy
                .active_upscale_workflow
                .as_deref()
                .map(|cur| !up_wfs.iter().any(|w| w.stem == cur))
                .unwrap_or(true)
            {
                self.comfy.active_upscale_workflow = resolve_comfy_workflow_for_role(
                    &self.comfy.workflows,
                    WorkflowRole::Upscale,
                    self.config.comfyui.default_upscale_workflow.as_deref(),
                )
                .map(|w| w.stem);
            }
            self.comfy.params_dirty = true;
        }
        cx.notify();
    }

    pub(crate) fn active_comfy_edit_workflow_summary(&self) -> Option<ComfyWorkflowSummary> {
        let req = self
            .comfy
            .active_edit_workflow
            .as_deref()
            .or(self.config.comfyui.default_edit_workflow.as_deref());
        resolve_comfy_workflow_for_role(&self.comfy.workflows, WorkflowRole::Edit, req)
    }

    pub(crate) fn active_comfy_pose_workflow_summary(&self) -> Option<ComfyWorkflowSummary> {
        let req = self
            .comfy
            .active_pose_workflow
            .as_deref()
            .or(self.config.comfyui.default_pose_workflow.as_deref());
        resolve_comfy_workflow_for_role(&self.comfy.workflows, WorkflowRole::Pose, req)
    }

    pub(crate) fn active_comfy_inpaint_workflow_summary(&self) -> Option<ComfyWorkflowSummary> {
        let masked_wfs = workflows_for_masked_inpaint(&self.comfy.workflows);
        let req = self
            .comfy
            .active_inpaint_workflow
            .as_deref()
            .or(self.config.comfyui.default_inpaint_workflow.as_deref());
        req.and_then(|r| {
            masked_wfs
                .iter()
                .find(|w| w.stem.eq_ignore_ascii_case(r))
                .cloned()
        })
        .or_else(|| resolve_comfy_workflow_for_role(&masked_wfs, WorkflowRole::Inpaint, req))
        .or_else(|| masked_wfs.into_iter().next())
    }

    pub(crate) fn active_comfy_outpaint_workflow_summary(&self) -> Option<ComfyWorkflowSummary> {
        let out_wfs = workflows_for_outpaint(&self.comfy.workflows);
        let req = self
            .comfy
            .active_outpaint_workflow
            .as_deref()
            .or(self.config.comfyui.default_outpaint_workflow.as_deref())
            .or(self.config.comfyui.default_inpaint_workflow.as_deref());
        resolve_comfy_workflow_for_role(&out_wfs, WorkflowRole::Inpaint, req)
    }

    pub(crate) fn active_comfy_erase_workflow_summary(&self) -> Option<ComfyWorkflowSummary> {
        let req = self
            .comfy
            .active_erase_workflow
            .as_deref()
            .or(self.config.comfyui.default_erase_workflow.as_deref());
        resolve_comfy_erase_workflow(&self.comfy.workflows, req)
    }

    pub(crate) fn active_comfy_cutout_workflow_summary(&self) -> Option<ComfyWorkflowSummary> {
        let req = self
            .comfy
            .active_cutout_workflow
            .as_deref()
            .or(self.config.comfyui.default_cutout_workflow.as_deref());
        resolve_comfy_workflow_for_role(&self.comfy.workflows, WorkflowRole::Cutout, req)
    }

    pub(crate) fn active_comfy_upscale_workflow_summary(&self) -> Option<ComfyWorkflowSummary> {
        let req = self
            .comfy
            .active_upscale_workflow
            .as_deref()
            .or(self.config.comfyui.default_upscale_workflow.as_deref());
        resolve_comfy_workflow_for_role(&self.comfy.workflows, WorkflowRole::Upscale, req)
    }

    pub(crate) fn active_comfy_edit_workflow_stem(&self) -> Option<String> {
        self.active_comfy_edit_workflow_summary()
            .map(|w| w.stem)
            .or_else(|| self.comfy.active_edit_workflow.clone())
    }

    pub(crate) fn active_comfy_pose_workflow_stem(&self) -> Option<String> {
        self.active_comfy_pose_workflow_summary()
            .map(|w| w.stem)
            .or_else(|| self.comfy.active_pose_workflow.clone())
    }

    pub(crate) fn active_comfy_inpaint_workflow_stem(&self) -> Option<String> {
        self.active_comfy_inpaint_workflow_summary()
            .map(|w| w.stem)
            .or_else(|| self.comfy.active_inpaint_workflow.clone())
    }

    pub(crate) fn active_comfy_outpaint_workflow_stem(&self) -> Option<String> {
        self.active_comfy_outpaint_workflow_summary()
            .map(|w| w.stem)
            .or_else(|| self.comfy.active_outpaint_workflow.clone())
    }

    pub(crate) fn active_comfy_erase_workflow_stem(&self) -> Option<String> {
        self.active_comfy_erase_workflow_summary()
            .map(|w| w.stem)
            .or_else(|| self.comfy.active_erase_workflow.clone())
    }

    pub(crate) fn active_comfy_cutout_workflow_stem(&self) -> Option<String> {
        self.active_comfy_cutout_workflow_summary()
            .map(|w| w.stem)
            .or_else(|| self.comfy.active_cutout_workflow.clone())
    }

    pub(crate) fn active_comfy_upscale_workflow_stem(&self) -> Option<String> {
        self.active_comfy_upscale_workflow_summary()
            .map(|w| w.stem)
            .or_else(|| self.comfy.active_upscale_workflow.clone())
    }

    /// Returns the workflow currently represented by the ComfyUI configuration controls
    /// (respecting the active Providers modal tab when open, or the `Alt+X` bar mode).
    pub(crate) fn active_bar_workflow_summary(&self) -> Option<ComfyWorkflowSummary> {
        if self.comfy.modal_open {
            return match self.llm.providers_modal_tab {
                ProvidersModalTab::ComfyEdit => self.active_comfy_edit_workflow_summary(),
                ProvidersModalTab::ComfyPose => self.active_comfy_pose_workflow_summary(),
                ProvidersModalTab::ComfyInpaint => self.active_comfy_inpaint_workflow_summary(),
                ProvidersModalTab::ComfyCutout => self.active_comfy_cutout_workflow_summary(),
                ProvidersModalTab::ComfyUpscale => self.active_comfy_upscale_workflow_summary(),
                _ => self.active_comfy_workflow_summary(),
            };
        }
        if self.layout.kobo_mode {
            if self.kobo.tool == KoboTool::Erase {
                return self.active_comfy_erase_workflow_summary();
            }
            if self.kobo.tool == KoboTool::Outpaint {
                return self.active_comfy_outpaint_workflow_summary();
            }
        }
        match self.layout.model_bar_mode {
            ModelBarMode::ComfyEdit => self.active_comfy_edit_workflow_summary(),
            ModelBarMode::ComfyPose => self.active_comfy_pose_workflow_summary(),
            ModelBarMode::ComfyInpaint => self.active_comfy_inpaint_workflow_summary(),
            ModelBarMode::ComfyCutout => self.active_comfy_cutout_workflow_summary(),
            ModelBarMode::ComfyUpscale => self.active_comfy_upscale_workflow_summary(),
            ModelBarMode::Llm | ModelBarMode::Comfy => self.active_comfy_workflow_summary(),
        }
    }

    pub(crate) fn active_bar_workflow_stem(&self) -> Option<String> {
        if self.comfy.modal_open {
            return match self.llm.providers_modal_tab {
                ProvidersModalTab::ComfyEdit => self.active_comfy_edit_workflow_stem(),
                ProvidersModalTab::ComfyPose => self.active_comfy_pose_workflow_stem(),
                ProvidersModalTab::ComfyInpaint => self.active_comfy_inpaint_workflow_stem(),
                ProvidersModalTab::ComfyCutout => self.active_comfy_cutout_workflow_stem(),
                ProvidersModalTab::ComfyUpscale => self.active_comfy_upscale_workflow_stem(),
                _ => self.active_comfy_workflow_stem(),
            };
        }
        if self.layout.kobo_mode {
            if self.kobo.tool == KoboTool::Erase {
                return self.active_comfy_erase_workflow_stem();
            }
            if self.kobo.tool == KoboTool::Outpaint {
                return self.active_comfy_outpaint_workflow_stem();
            }
        }
        match self.layout.model_bar_mode {
            ModelBarMode::ComfyEdit => self.active_comfy_edit_workflow_stem(),
            ModelBarMode::ComfyPose => self.active_comfy_pose_workflow_stem(),
            ModelBarMode::ComfyInpaint => self.active_comfy_inpaint_workflow_stem(),
            ModelBarMode::ComfyCutout => self.active_comfy_cutout_workflow_stem(),
            ModelBarMode::ComfyUpscale => self.active_comfy_upscale_workflow_stem(),
            ModelBarMode::Llm | ModelBarMode::Comfy => self.active_comfy_workflow_stem(),
        }
    }


    pub(crate) fn active_comfy_workflow_stem(&self) -> Option<String> {
        self.active_comfy_workflow_summary()
            .map(|w| w.stem)
            .or_else(|| {
                self.comfy
                    .active_workflow
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
            })
    }

    pub(crate) fn persist_active_comfy_workflow_profile(&mut self) {
        if let Some(stem) = self.active_bar_workflow_stem() {
            self.config.comfyui.save_workflow_profile(&stem);
        }
        self.persist_config();
    }

    pub(crate) fn apply_active_comfy_workflow_profile(&mut self) {
        if let Some(stem) = self.active_bar_workflow_stem() {
            self.config.comfyui.apply_workflow_profile(&stem);
        }
        self.comfy.params_dirty = true;
    }

    pub(crate) fn reset_comfy_edit_res(&mut self, cx: &mut Context<Self>) {
        self.config.comfyui.edit_resolution = None;
        if let Some(stem) = self.active_comfy_edit_workflow_stem() {
            let mut prof = self.config.comfyui.profile_for(&stem);
            prof.edit_resolution = None;
            self.config.comfyui.set_profile_for(&stem, prof);
        }
        self.persist_config();
        self.status_text = SharedString::from(format!("Edit resolution: workflow default ({AUTO_SYMBOL})"));
        cx.notify();
    }

    pub(crate) fn reset_comfy_upscale_scale(&mut self, cx: &mut Context<Self>) {
        self.config.comfyui.scale_factor = None;
        if let Some(stem) = self.active_comfy_upscale_workflow_stem() {
            let mut prof = self.config.comfyui.profile_for(&stem);
            prof.scale_factor = None;
            self.config.comfyui.set_profile_for(&stem, prof);
        }
        self.persist_config();
        self.status_text = SharedString::from(format!("Upscale factor: workflow default ({AUTO_SYMBOL})"));
        cx.notify();
    }

    pub(crate) fn set_edit_comfy_workflow(&mut self, workflow_req: &str, cx: &mut Context<Self>) {
        let Some(found) = resolve_comfy_workflow_for_role(
            &self.comfy.workflows,
            WorkflowRole::Edit,
            Some(workflow_req),
        ) else {
            self.status_text = SharedString::from(format!(
                "Image Edit workflow '{}' not found",
                workflow_req
            ));
            cx.notify();
            return;
        };
        self.comfy.active_edit_workflow = Some(found.stem.clone());
        self.config.comfyui.default_edit_workflow = Some(found.stem.clone());
        self.kobo.workflow_override = None;
        if self.layout.model_bar_mode == ModelBarMode::ComfyEdit
            || (self.comfy.modal_open && self.llm.providers_modal_tab == ProvidersModalTab::ComfyEdit)
        {
            self.config.comfyui.apply_workflow_profile(&found.stem);
            self.comfy.params_dirty = true;
        }
        self.persist_config();
        self.status_text = SharedString::from(format!(
            "Image Edit workflow: {} ({})",
            found.stem,
            found.info.summary_line()
        ));
        cx.notify();
    }

    pub(crate) fn set_pose_comfy_workflow(&mut self, workflow_req: &str, cx: &mut Context<Self>) {
        let Some(found) = resolve_comfy_workflow_for_role(
            &self.comfy.workflows,
            WorkflowRole::Pose,
            Some(workflow_req),
        ) else {
            self.status_text = SharedString::from(format!(
                "Image Pose workflow '{}' not found",
                workflow_req
            ));
            cx.notify();
            return;
        };
        self.comfy.active_pose_workflow = Some(found.stem.clone());
        self.config.comfyui.default_pose_workflow = Some(found.stem.clone());
        self.kobo.workflow_override = None;
        if self.layout.model_bar_mode == ModelBarMode::ComfyPose
            || (self.comfy.modal_open
                && self.llm.providers_modal_tab == ProvidersModalTab::ComfyPose)
        {
            self.config.comfyui.apply_workflow_profile(&found.stem);
            self.comfy.params_dirty = true;
        }
        self.persist_config();
        self.status_text = SharedString::from(format!(
            "Image Pose workflow: {} ({})",
            found.stem,
            found.info.summary_line()
        ));
        cx.notify();
    }

    pub(crate) fn set_inpaint_comfy_workflow(&mut self, workflow_req: &str, cx: &mut Context<Self>) {
        let masked_wfs = workflows_for_masked_inpaint(&self.comfy.workflows);
        let Some(found) = masked_wfs
            .iter()
            .find(|w| w.stem.eq_ignore_ascii_case(workflow_req))
            .cloned()
            .or_else(|| {
                resolve_comfy_workflow_for_role(
                    &masked_wfs,
                    WorkflowRole::Inpaint,
                    Some(workflow_req),
                )
            })
        else {
            self.status_text = SharedString::from(format!(
                "Image Inpaint workflow '{}' not found",
                workflow_req
            ));
            cx.notify();
            return;
        };
        self.comfy.active_inpaint_workflow = Some(found.stem.clone());
        self.config.comfyui.default_inpaint_workflow = Some(found.stem.clone());
        self.kobo.workflow_override = None;
        if (self.layout.model_bar_mode == ModelBarMode::ComfyInpaint
            && !(self.layout.kobo_mode
                && matches!(self.kobo.tool, KoboTool::Outpaint | KoboTool::Erase)))
            || (self.comfy.modal_open
                && self.llm.providers_modal_tab == ProvidersModalTab::ComfyInpaint)
        {
            self.config.comfyui.apply_workflow_profile(&found.stem);
            self.comfy.params_dirty = true;
        }
        self.persist_config();
        self.status_text = SharedString::from(format!(
            "Image Inpaint workflow: {} ({})",
            found.stem,
            found.info.summary_line()
        ));
        cx.notify();
    }

    pub(crate) fn set_outpaint_comfy_workflow(&mut self, workflow_req: &str, cx: &mut Context<Self>) {
        let out_wfs = workflows_for_outpaint(&self.comfy.workflows);
        let Some(found) = resolve_comfy_workflow_for_role(
            &out_wfs,
            WorkflowRole::Inpaint,
            Some(workflow_req),
        ) else {
            self.status_text = SharedString::from(format!(
                "Image Outpaint workflow '{}' not found",
                workflow_req
            ));
            cx.notify();
            return;
        };
        self.comfy.active_outpaint_workflow = Some(found.stem.clone());
        self.config.comfyui.default_outpaint_workflow = Some(found.stem.clone());
        self.kobo.workflow_override = None;
        if self.layout.kobo_mode && self.kobo.tool == KoboTool::Outpaint {
            self.config.comfyui.apply_workflow_profile(&found.stem);
            self.comfy.params_dirty = true;
        }
        self.persist_config();
        self.status_text = SharedString::from(format!(
            "Image Outpaint workflow: {} ({})",
            found.stem,
            found.info.summary_line()
        ));
        cx.notify();
    }

    pub(crate) fn set_erase_comfy_workflow(&mut self, workflow_req: &str, cx: &mut Context<Self>) {
        let erase_wfs = workflows_for_erase(&self.comfy.workflows);
        let Some(found) = resolve_comfy_erase_workflow(&erase_wfs, Some(workflow_req)) else {
            self.status_text = SharedString::from(format!(
                "Erase Object workflow '{}' not found",
                workflow_req
            ));
            cx.notify();
            return;
        };
        self.comfy.active_erase_workflow = Some(found.stem.clone());
        self.config.comfyui.default_erase_workflow = Some(found.stem.clone());
        self.kobo.workflow_override = None;
        if self.layout.kobo_mode && self.kobo.tool == KoboTool::Erase {
            self.config.comfyui.apply_workflow_profile(&found.stem);
            self.comfy.params_dirty = true;
        }
        self.persist_config();
        self.status_text = SharedString::from(format!(
            "Erase Object workflow: {} ({})",
            found.stem,
            found.info.summary_line()
        ));
        cx.notify();
    }

    pub(crate) fn set_cutout_comfy_workflow(&mut self, workflow_req: &str, cx: &mut Context<Self>) {
        let Some(found) = resolve_comfy_workflow_for_role(
            &self.comfy.workflows,
            WorkflowRole::Cutout,
            Some(workflow_req),
        ) else {
            self.status_text = SharedString::from(format!(
                "Image Cutout workflow '{}' not found",
                workflow_req
            ));
            cx.notify();
            return;
        };
        self.comfy.active_cutout_workflow = Some(found.stem.clone());
        self.config.comfyui.default_cutout_workflow = Some(found.stem.clone());
        self.kobo.workflow_override = None;
        self.persist_config();
        self.status_text = SharedString::from(format!(
            "Image Cutout workflow: {} ({})",
            found.stem,
            found.info.summary_line()
        ));
        cx.notify();
    }

    pub(crate) fn set_upscale_comfy_workflow(&mut self, workflow_req: &str, cx: &mut Context<Self>) {
        let Some(found) = resolve_comfy_workflow_for_role(
            &self.comfy.workflows,
            WorkflowRole::Upscale,
            Some(workflow_req),
        ) else {
            self.status_text = SharedString::from(format!(
                "Image Upscale workflow '{}' not found",
                workflow_req
            ));
            cx.notify();
            return;
        };
        self.comfy.active_upscale_workflow = Some(found.stem.clone());
        self.config.comfyui.default_upscale_workflow = Some(found.stem.clone());
        self.kobo.workflow_override = None;
        if self.layout.model_bar_mode == ModelBarMode::ComfyUpscale
            || (self.comfy.modal_open
                && self.llm.providers_modal_tab == ProvidersModalTab::ComfyUpscale)
        {
            self.config.comfyui.apply_workflow_profile(&found.stem);
            self.comfy.params_dirty = true;
        }
        self.persist_config();
        self.status_text = SharedString::from(format!(
            "Image Upscale workflow: {} ({})",
            found.stem,
            found.info.summary_line()
        ));
        cx.notify();
    }

    pub(crate) fn reset_comfy_aspect(&mut self, cx: &mut Context<Self>) {
        self.config.comfyui.aspect_ratio = None;
        self.persist_active_comfy_workflow_profile();
        self.status_text = SharedString::from(format!("Aspect ratio: workflow default ({AUTO_SYMBOL})"));
        cx.notify();
    }

    pub(crate) fn reset_comfy_mp(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.config.comfyui.megapixels = None;
        self.sync_comfy_param_selects(window, cx);
        self.comfy.params_dirty = false;
        self.persist_active_comfy_workflow_profile();
        self.status_text = SharedString::from(format!("Megapixels: workflow default ({AUTO_SYMBOL})"));
        cx.notify();
    }

    pub(crate) fn reset_comfy_batch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.config.comfyui.batch_count = 1;
        self.sync_comfy_param_selects(window, cx);
        self.comfy.params_dirty = false;
        self.persist_active_comfy_workflow_profile();
        self.status_text = SharedString::from("Batch count: ×1");
        cx.notify();
    }

    pub(crate) fn reset_comfy_steps(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.config.comfyui.steps = None;
        self.sync_comfy_param_selects(window, cx);
        self.comfy.params_dirty = false;
        self.persist_active_comfy_workflow_profile();
        self.status_text = SharedString::from(format!("Steps: workflow default ({AUTO_SYMBOL})"));
        cx.notify();
    }

    pub(crate) fn reset_comfy_cfg(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.config.comfyui.cfg = None;
        self.sync_comfy_param_selects(window, cx);
        self.comfy.params_dirty = false;
        self.persist_active_comfy_workflow_profile();
        self.status_text = SharedString::from(format!("CFG: workflow default ({AUTO_SYMBOL})"));
        cx.notify();
    }

    pub(crate) fn reset_comfy_sampler(&mut self, cx: &mut Context<Self>) {
        self.config.comfyui.sampler_name = None;
        self.persist_active_comfy_workflow_profile();
        self.status_text = SharedString::from(format!("Sampler: workflow default ({AUTO_SYMBOL})"));
        cx.notify();
    }

    pub(crate) fn reset_comfy_scheduler(&mut self, cx: &mut Context<Self>) {
        self.config.comfyui.scheduler = None;
        self.persist_active_comfy_workflow_profile();
        self.status_text = SharedString::from(format!("Scheduler: workflow default ({AUTO_SYMBOL})"));
        cx.notify();
    }

    pub(crate) fn set_session_comfy_workflow(&mut self, workflow_req: &str, cx: &mut Context<Self>) {
        let Some(found) = resolve_comfy_workflow(&self.comfy.workflows, workflow_req) else {
            let names: Vec<&str> = self.comfy.workflows.iter().map(|w| w.stem.as_str()).collect();
            self.status_text = SharedString::from(if names.is_empty() {
                format!(
                    "No ComfyUI workflows found in {}",
                    display_config_subpath("comfy-workflows")
                )
            } else {
                format!(
                    "Workflow '{}' not found. Available: {}",
                    workflow_req,
                    names.join(", ")
                )
            });
            cx.notify();
            return;
        };
        self.comfy.active_workflow = Some(found.stem.clone());
        self.config.comfyui.apply_workflow_profile(&found.stem);
        self.comfy.params_dirty = true;
        if let Some(s) = self
            .sessions
            .iter_mut()
            .find(|s| s.id == self.active_session_id)
        {
            s.comfy_workflow = Some(found.stem.clone());
            let _ = self
                .store
                .update_session_comfy_workflow(&s.id, Some(&found.stem));
        }
        self.persist_config();
        self.schedule_grammar_check(cx);
        self.status_text = SharedString::from(format!(
            "ComfyUI workflow: {} ({})",
            found.stem,
            found.info.summary_line()
        ));
        cx.notify();
    }


    pub(crate) fn save_comfy_settings(&mut self, close_modal: bool, cx: &mut Context<Self>) {
        let url = self.comfy.url_input.read(cx).value().trim().to_string();
        if !url.is_empty() {
            self.config.comfyui.url = url;
        }
        let out_dir = self.comfy.out_input.read(cx).value().trim().to_string();
        if !out_dir.is_empty() {
            self.config.comfyui.output_dir = out_dir;
        }
        if let Ok(mp_cap) = self.comfy.max_mp_input.read(cx).value().trim().parse::<f32>() {
            self.config.comfyui.max_mp = mp_cap.clamp(0.5, 16.0);
        }
        if let Some(chosen) = self.comfy.mp_select.read(cx).selected_value() {
            self.config.comfyui.megapixels = parse_comfy_mp_label(chosen.as_ref());
        }
        if let Some(chosen) = self.comfy.batch_select.read(cx).selected_value()
            && let Some(n) = parse_comfy_batch_label(chosen.as_ref())
        {
            self.config.comfyui.batch_count = n;
        }
        if let Some(chosen) = self.comfy.thumb_select.read(cx).selected_value()
            && let Ok(px_v) = chosen.as_ref().trim().parse::<u32>()
        {
            self.config.comfyui.thumb_px = px_v.clamp(120, 1200);
        }
        if let Some(chosen) = self.comfy.steps_select.read(cx).selected_value() {
            self.config.comfyui.steps = parse_comfy_steps_label(chosen.as_ref());
        }
        if let Some(chosen) = self.comfy.cfg_select.read(cx).selected_value() {
            self.config.comfyui.cfg = parse_comfy_cfg_label(chosen.as_ref());
        }
        if let Some(stem) = self.active_bar_workflow_stem() {
            self.config.comfyui.save_workflow_profile(&stem);
        }
        self.save_current_comfy_profile_edit(cx);
        if self.llm.providers_modal_tab == ProvidersModalTab::Llm {
            self.save_current_provider_edit(cx);
        }
        self.persist_config();
        self.persist_secrets();
        self.refresh_predictive_sources();
        if close_modal {
            self.cancel_provider_browser_auth(cx);
            self.stop_provider_discovery(cx);
            self.comfy.modal_open = false;
            // Restore the active top-bar workflow's profile into config.comfyui so leaving
            // Image Edit / Image Upscale tabs never leaves stale steps/cfg in Create scratchpad.
            self.apply_active_comfy_workflow_profile();
        }
        self.status_text = SharedString::from(format!(
            "Saved Providers & ComfyUI settings ({})",
            self.config.comfyui.url
        ));
        cx.notify();
    }


    pub(crate) fn import_comfy_workflow_paths(
        &mut self,
        paths: &[PathBuf],
        cx: &mut Context<Self>,
    ) -> usize {
        let Ok(wf_dir) = default_comfy_workflows_dir() else {
            self.status_text = SharedString::from("Could not determine workflows folder");
            cx.notify();
            return 0;
        };
        if let Err(err) = std::fs::create_dir_all(&wf_dir) {
            self.status_text = SharedString::from(format!(
                "Could not create workflows folder: {err}"
            ));
            cx.notify();
            return 0;
        }
        let mut imported: Vec<String> = Vec::new();
        for src in paths {
            let is_json = src
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("json"));
            if !is_json || !src.is_file() {
                continue;
            }
            if let Some(fname) = src.file_name() {
                let dst = wf_dir.join(fname);
                if std::fs::copy(src, &dst).is_ok()
                    && let Some(stem) = dst.file_stem().and_then(|s| s.to_str())
                {
                    imported.push(stem.to_string());
                }
            }
        }
        if imported.is_empty() {
            self.status_text = SharedString::from(
                "Drop or select one or more ComfyUI API workflow .json files to import",
            );
        } else {
            self.reload_comfy_workflows(cx);
            if let Some(first) = imported.first() {
                self.comfy.active_workflow = Some(first.clone());
                let _ = self.store.update_session_comfy_workflow(
                    &self.active_session_id,
                    Some(first.as_str()),
                );
            }
            self.status_text = SharedString::from(format!(
                "Imported {} workflow{} into {}",
                imported.len(),
                if imported.len() == 1 { "" } else { "s" },
                wf_dir.display()
            ));
        }
        cx.notify();
        imported.len()
    }

    pub(crate) fn import_comfy_workflow_json(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(SharedString::from("Import ComfyUI Workflow JSON")),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let _ = this.update_in(cx, |app, _, cx| {
                app.import_comfy_workflow_paths(&paths, cx);
            });
        })
        .detach();
    }

    pub(crate) fn browse_comfy_output_dir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(SharedString::from("Select ComfyUI Output Folder")),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(chosen) = paths.into_iter().next() else {
                return;
            };
            let chosen_str = chosen.to_string_lossy().to_string();
            let _ = this.update_in(cx, |app, window, cx| {
                app.comfy.out_input.update(cx, |inp, cx| {
                    inp.set_value(chosen_str.clone(), window, cx);
                });
                app.config.comfyui.output_dir = chosen_str;
                app.persist_config();
                app.refresh_predictive_sources();
                app.status_text = SharedString::from("Updated ComfyUI output folder");
                cx.notify();
            });
        })
        .detach();
    }


    /// Rebuilds the 4 ComfyUI bar dropdowns (`MP`, `Batch`, `Steps`, `CFG`) so
    /// index 0 shows `<workflow default> ✦` (e.g. `1.0MP ✦`, `4st ✦`, `cfg 1.0 ✦`).
    pub(crate) fn sync_comfy_param_selects(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wf = self.active_bar_workflow_summary();

        let mut mp_items: Vec<SharedString> = vec![comfy_default_mp_label(wf.as_ref())];
        mp_items.extend(COMFY_MP_PRESETS.iter().map(|s| format_comfy_mp_item(s)));
        let mp_idx = self
            .config
            .comfyui
            .megapixels
            .and_then(|v| {
                mp_items
                    .iter()
                    .enumerate()
                    .skip(1)
                    .find(|(_, s)| parse_comfy_mp_label(s).is_some_and(|p| (p - v).abs() < 0.02))
                    .map(|(i, _)| i)
            })
            .unwrap_or(0);
        self.comfy.mp_select.update(cx, |sel, cx| {
            sel.set_items(SearchableVec::new(mp_items), window, cx);
            sel.set_selected_index(Some(IndexPath::new(mp_idx)), window, cx);
        });

        let batch_items: Vec<SharedString> = [1u8, 2, 3, 4]
            .iter()
            .map(|&n| format_comfy_batch_item(n))
            .collect();
        let batch_idx = (self.config.comfyui.batch_count.clamp(1, 4) - 1) as usize;
        self.comfy.batch_select.update(cx, |sel, cx| {
            sel.set_items(SearchableVec::new(batch_items), window, cx);
            sel.set_selected_index(Some(IndexPath::new(batch_idx)), window, cx);
        });

        let mut steps_items: Vec<SharedString> = vec![comfy_default_steps_label(wf.as_ref())];
        steps_items.extend(COMFY_STEPS_PRESETS.iter().map(|s| format_comfy_steps_item(s)));
        let steps_idx = self
            .config
            .comfyui
            .steps
            .and_then(|v| {
                steps_items
                    .iter()
                    .enumerate()
                    .skip(1)
                    .find(|(_, s)| parse_comfy_steps_label(s) == Some(v))
                    .map(|(i, _)| i)
            })
            .unwrap_or(0);
        self.comfy.steps_select.update(cx, |sel, cx| {
            sel.set_items(SearchableVec::new(steps_items), window, cx);
            sel.set_selected_index(Some(IndexPath::new(steps_idx)), window, cx);
        });

        let mut cfg_items: Vec<SharedString> = vec![comfy_default_cfg_label(wf.as_ref())];
        cfg_items.extend(COMFY_CFG_PRESETS.iter().map(|s| format_comfy_cfg_item(s)));
        let cfg_idx = self
            .config
            .comfyui
            .cfg
            .and_then(|v| {
                cfg_items
                    .iter()
                    .enumerate()
                    .skip(1)
                    .find(|(_, s)| parse_comfy_cfg_label(s).is_some_and(|p| (p - v).abs() < 0.05))
                    .map(|(i, _)| i)
            })
            .unwrap_or(0);
        self.comfy.cfg_select.update(cx, |sel, cx| {
            sel.set_items(SearchableVec::new(cfg_items), window, cx);
            sel.set_selected_index(Some(IndexPath::new(cfg_idx)), window, cx);
        });
    }


    pub(crate) fn test_comfy_connection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_current_comfy_profile_edit(cx);
        self.persist_config();
        self.persist_secrets();
        let target = self.config.comfyui.url.clone();
        self.comfy.conn_status = SharedString::from("Testing connection…");
        cx.notify();

        let auth_hdr = self.active_comfy_auth_header();
        let comfy_timeout = self
            .config
            .providers
            .active_comfy(&self.comfy.edit_id)
            .timeout_secs;
        let global_online = self.config.providers.global_online;
        let rt = self.rt.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = rt
                .spawn(async move {
                    let client = ComfyClient::with_auth_and_timeout(
                        target,
                        auth_hdr,
                        global_online,
                        comfy_timeout,
                    )?;
                    client.fetch_server_info().await
                })
                .await;
            let _ = this.update_in(cx, |app, window, cx| {
                match res {
                    Ok(Ok(info)) => {
                        app.comfy.conn_status = SharedString::from(format!(
                            "Connected • {}",
                            info.gpu_summary
                        ));
                        app.comfy.server_info = info;
                        app.sync_comfy_param_selects(window, cx);
                    }
                    Ok(Err(err)) => {
                        app.comfy.conn_status = SharedString::from(format!("Failed: {err}"));
                    }
                    Err(join_err) => {
                        app.comfy.conn_status = SharedString::from(format!("Error: {join_err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }


    pub(crate) fn active_comfy_workflow_summary(&self) -> Option<ComfyWorkflowSummary> {
        let req = self.comfy.active_workflow.as_deref().unwrap_or("");
        resolve_comfy_workflow(&self.comfy.workflows, req)
    }

    pub(crate) fn build_live_comfy_draw_context(&self) -> ComfyDrawContext {
        let active = self
            .active_comfy_workflow_summary()
            .map(|wf| wf.stem)
            .or_else(|| self.comfy.active_workflow.clone());
        let available = workflows_for_role(&self.comfy.workflows, WorkflowRole::Create)
            .into_iter()
            .map(|wf| wf.stem)
            .collect();
        ComfyDrawContext {
            active_workflow: active,
            available_workflows: available,
            default_aspect_ratio: self.config.comfyui.aspect_ratio.clone(),
            default_megapixels: self.config.comfyui.megapixels,
            max_mp: self.config.comfyui.max_mp,
            default_batch_count: self
                .config
                .comfyui
                .batch_count
                .clamp(1, MAX_AUTO_RENDER_IMAGES as u8),
            default_steps: self.config.comfyui.steps,
            default_cfg: self.config.comfyui.cfg,
            valid_aspect_ratios: self.comfy.server_info.aspect_ratios.clone(),
        }
    }

    /// Strict, subject-agnostic LLM system guidance for ComfyUI Pose (`{SUBJECT}`) workflows.
    /// Placed after general image skills (`qwen-image` / `moss`) so the LLM never re-describes
    /// the photographed subject's locked identity (which the workflow extracts automatically),
    /// while freely describing requested outfit changes, custom paint jobs/finishes, pose, and scene.
    pub(crate) const POSE_PROMPT_SYSTEM_GUIDANCE: &'static str = "\n\nPOSE MODE ACTIVE (Subject-Preserving ComfyUI Workflow with `{SUBJECT}`):\n\
The ComfyUI Pose workflow inspects the input reference image(s) directly and automatically substitutes the subject's structural identity (person, animal, motorcycle/vehicle, product, or object) wherever `{SUBJECT}` appears.\n\
- ALWAYS include the exact literal placeholder `{SUBJECT}` where the subject belongs (never substitute a generic description in its place).\n\
- DO NOT describe the inherent physical identity traits of `{SUBJECT}` from the reference photo (do NOT re-describe face shape, facial features, hair color/style, eye color, skin tone, body build, species/markings, or original factory chassis).\n\
- DO write a rich, complete, production-ready prompt! Carry forward EVERY relevant visual detail from the user's request and any prior image description in this conversation:\n\
  1. Full pose & body mechanics: exact posture, weight distribution, torso angle, limb & hand placement, head tilt, gaze direction, and facial expression/mood.\n\
  2. Complete wardrobe, styling & props: every garment, fabric texture, color, footwear, accessories, or custom paint/finish/livery requested or described.\n\
  3. Full environment & background: location, surfaces, foreground/midground/background elements, weather, and atmospheric depth.\n\
  4. Photography & lighting: exact camera framing (full-body / medium / low-angle), lens look & depth of field, light direction, softness/contrast, color palette, and shadows.\n\
- Never omit scene, wardrobe, pose, or lighting details that were already established in the conversation—only omit `{SUBJECT}`'s locked identity traits.";

    pub(crate) fn is_pose_prompt_context_active(&self, prompt: &str) -> bool {
        if !self.comfy.posing_source_images.is_empty()
            || self.layout.model_bar_mode == ModelBarMode::ComfyPose
            || prompt_has_pose_subject(prompt)
        {
            return true;
        }
        if self.comfy.active_image.is_some() || !self.prompt.vision_images.is_empty() {
            let low = prompt.to_ascii_lowercase();
            if low.contains("/pose-image") || low.contains("re-pose") || low.contains("repose") {
                return true;
            }
            if low.split(|c: char| !c.is_ascii_alphanumeric()).any(|tok| {
                matches!(tok, "pose" | "posed" | "posing" | "repose" | "reposed")
            }) {
                return true;
            }
        }
        false
    }

    pub(crate) fn build_live_draw_system_prompt(&self) -> String {
        let mut sys = build_draw_system_prompt_with_context(&self.build_live_comfy_draw_context());
        if !self.comfy.posing_source_images.is_empty()
            || self.layout.model_bar_mode == ModelBarMode::ComfyPose
        {
            sys.push_str(Self::POSE_PROMPT_SYSTEM_GUIDANCE);
        }
        sys
    }

    fn kobo_job_orig_source(job: &QueuedComfyJob) -> Option<&std::path::Path> {
        match job {
            QueuedComfyJob::EditImage { source_path, .. } => Some(source_path.as_path()),
            QueuedComfyJob::PoseImage { source_paths, .. } => {
                source_paths.first().map(|p| p.as_path())
            }
            QueuedComfyJob::InpaintImage {
                orig_source_path, ..
            } => Some(orig_source_path.as_path()),
            QueuedComfyJob::CutoutImage {
                orig_source_path, ..
            } => Some(orig_source_path.as_path()),
            QueuedComfyJob::UpscaleImage { source_path, .. } => Some(source_path.as_path()),
            _ => None,
        }
    }

    pub(crate) fn begin_kobo_direct_job(&mut self, orig_source: &std::path::Path) {
        if self.kobo.active_replay_node_id.is_some() {
            // Replay jobs are driven by `replay_queue`; don't pollute FIFO lane-chaining state.
            return;
        }
        if let Some(op) = self.kobo.staged_milestone_op.take() {
            self.kobo.pending_milestone_op = Some(op);
        }
        if self.layout.kobo_mode {
            let src_str = orig_source.to_string_lossy().to_string();
            let tl = self
                .kobo
                .timeline
                .get_or_insert_with(|| KoboTimeline::new_origin(src_str.clone()));
            let anchor_node = if tl
                .active_node()
                .is_some_and(|n| n.output_path == src_str)
            {
                tl.active_node_id.clone()
            } else if let Some(existing) = tl.find_node_by_path(&src_str) {
                existing.id.clone()
            } else {
                tl.active_node_id.clone()
            };
            self.kobo.active_chain_anchor = Some((tl.root_id.clone(), anchor_node));
            self.kobo.last_chain_output = None;
        }
    }

    pub(crate) fn rebase_queued_kobo_entry(&mut self, entry: &mut QueuedComfyEntry) {
        let Some(meta) = entry.kobo_chain.take() else {
            return;
        };
        self.kobo.pending_milestone_op = meta.milestone_op.clone();
        if !meta.chain_after_prev {
            self.kobo.last_chain_output = None;
            return;
        }
        let Some((out_tl, next_src)) = self.kobo.last_chain_output.clone() else {
            return;
        };
        if out_tl != meta.timeline_id || !next_src.is_file() {
            return;
        }
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        match &mut entry.job {
            QueuedComfyJob::EditImage { source_path, .. } => {
                *source_path = next_src;
            }
            QueuedComfyJob::PoseImage { source_paths, .. } => {
                if !source_paths.is_empty() {
                    source_paths[0] = next_src;
                }
            }
            QueuedComfyJob::UpscaleImage { source_path, .. } => {
                *source_path = next_src;
            }
            QueuedComfyJob::CutoutImage {
                source_path,
                orig_source_path,
                placement,
                cleanup_temp_files,
                ..
            } => {
                for old in cleanup_temp_files.drain(..) {
                    let _ = std::fs::remove_file(old);
                }
                if let Some(MilestoneOp::Cutout {
                    region: Some(rect),
                    full_frame,
                    ..
                }) = meta.milestone_op.as_ref()
                    && let Some((nw, nh)) = jinrai_core::thumbs::read_image_dimensions(&next_src)
                {
                    let clamped = CropRectPx {
                        x: rect.x.min(nw.saturating_sub(1)),
                        y: rect.y.min(nh.saturating_sub(1)),
                        width: rect
                            .width
                            .min(nw.saturating_sub(rect.x.min(nw.saturating_sub(1))))
                            .max(1),
                        height: rect
                            .height
                            .min(nh.saturating_sub(rect.y.min(nh.saturating_sub(1))))
                            .max(1),
                    };
                    let tmp_crop = std::env::temp_dir()
                        .join(format!("jinrai-kobo-cutout-chain-{nonce}.png"));
                    if let Ok((cw, ch)) = crop_image_to_png(&next_src, clamped, &tmp_crop) {
                        *source_path = tmp_crop.clone();
                        *orig_source_path = next_src;
                        *placement = Some(CutoutPlacementPlan {
                            orig_w: nw,
                            orig_h: nh,
                            crop_x: clamped.x,
                            crop_y: clamped.y,
                            crop_w: cw,
                            crop_h: ch,
                            mode: if *full_frame {
                                CutoutOutputMode::FullFrame
                            } else {
                                CutoutOutputMode::Trimmed
                            },
                        });
                        *cleanup_temp_files = vec![tmp_crop];
                    }
                } else {
                    *source_path = next_src.clone();
                    *orig_source_path = next_src;
                    *placement = None;
                }
            }
            QueuedComfyJob::InpaintImage {
                source_path,
                mask_path,
                is_outpaint,
                orig_source_path,
                stitch_plan,
                cleanup_temp_files,
                ..
            } => {
                if *is_outpaint
                    && let Some(MilestoneOp::Outpaint { pad, .. }) = meta.milestone_op.as_ref()
                {
                    let new_canvas = std::env::temp_dir()
                        .join(format!("jinrai-kobo-outpaint-chain-img-{nonce}.png"));
                    let new_mask = std::env::temp_dir()
                        .join(format!("jinrai-kobo-outpaint-chain-mask-{nonce}.png"));
                    if let Ok((_, _, new_plan)) = build_outpaint_canvas_and_mask_with_plan(
                        &next_src,
                        *pad,
                        12,
                        &new_canvas,
                        &new_mask,
                    ) {
                        for old in cleanup_temp_files.drain(..) {
                            let _ = std::fs::remove_file(old);
                        }
                        *source_path = new_canvas.clone();
                        *mask_path = new_mask.clone();
                        *orig_source_path = next_src;
                        *stitch_plan = Some(new_plan);
                        *cleanup_temp_files = vec![new_canvas, new_mask];
                    }
                } else if !*is_outpaint
                    && let Some(MilestoneOp::Inpaint {
                        strokes, invert, ..
                    }) = meta.milestone_op.as_ref()
                {
                    let new_img = std::env::temp_dir()
                        .join(format!("jinrai-kobo-inpaint-chain-crop-{nonce}.png"));
                    let new_mask = std::env::temp_dir()
                        .join(format!("jinrai-kobo-inpaint-chain-mask-{nonce}.png"));
                    let new_full = std::env::temp_dir()
                        .join(format!("jinrai-kobo-inpaint-chain-full-{nonce}.png"));
                    if let Ok((_, _, new_plan)) = prepare_inpaint_crop_and_mask(
                        &next_src,
                        strokes,
                        *invert,
                        &new_img,
                        &new_mask,
                        &new_full,
                    ) {
                        for old in cleanup_temp_files.drain(..) {
                            let _ = std::fs::remove_file(old);
                        }
                        *source_path = new_img.clone();
                        *mask_path = new_mask.clone();
                        *orig_source_path = next_src;
                        *stitch_plan = Some(new_plan);
                        *cleanup_temp_files = vec![new_img, new_mask, new_full];
                    }
                }
            }
            _ => {}
        }
    }

    /// Queues one or more parsed ```prompt cards sequentially in ComfyUI (auto-capped at
    /// `MAX_AUTO_RENDER_IMAGES`). Each card respects its own structured directives
    /// (`workflow`, `aspect_ratio`, `megapixels`, `count`, `seed`, `steps`, `cfg`, `negative`)
    /// with explicit user overrides taking priority. Pressing Stop (`Esc`) cancels immediately
    /// while preserving any cards that already finished rendering.
    pub(crate) fn push_comfy_queue_job(&mut self, job: QueuedComfyJob) -> u64 {
        let id = self.comfy.next_queue_id.max(1);
        self.comfy.next_queue_id = id.saturating_add(1);
        let created_at = format!("Q{id}");
        let staged_op = self.kobo.staged_milestone_op.take();
        let kobo_chain = if let Some(src_p) = Self::kobo_job_orig_source(&job)
            && (self.layout.kobo_mode || staged_op.is_some())
        {
            let src_str = src_p.to_string_lossy().to_string();
            let tl = self
                .kobo
                .timeline
                .get_or_insert_with(|| KoboTimeline::new_origin(src_str.clone()));
            let cur_node = if tl
                .active_node()
                .is_some_and(|n| n.output_path == src_str)
            {
                tl.active_node_id.clone()
            } else if let Some(existing) = tl.find_node_by_path(&src_str) {
                existing.id.clone()
            } else {
                tl.active_node_id.clone()
            };
            let tl_id = tl.root_id.clone();
            let matches_active_lane = self
                .kobo
                .active_chain_anchor
                .as_ref()
                .is_some_and(|(anc_tl, anc_node)| anc_tl == &tl_id && anc_node == &cur_node);
            if !matches_active_lane {
                self.kobo.active_chain_anchor = Some((tl_id.clone(), cur_node));
            }
            Some(KoboQueueChainMeta {
                timeline_id: tl_id,
                chain_after_prev: matches_active_lane,
                milestone_op: staged_op,
            })
        } else {
            None
        };
        self.comfy.queue.push_back(QueuedComfyEntry {
            id,
            created_at,
            job,
            kobo_chain,
        });
        id
    }

    pub(crate) fn drop_queued_comfy_job(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(pos) = self.comfy.queue.iter().position(|e| e.id == id) else {
            return;
        };
        let removed = self.comfy.queue.remove(pos);
        if let Some(entry) = removed {
            let lbl = entry.prompt_preview(40);
            self.status_text = SharedString::from(format!("Dropped queued render: {lbl}"));
        }
        self.sync_results_views(None, cx);
        cx.notify();
    }

    pub(crate) fn bump_queued_comfy_job_next(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(pos) = self.comfy.queue.iter().position(|e| e.id == id) else {
            return;
        };
        if pos == 0 {
            return;
        }
        if let Some(entry) = self.comfy.queue.remove(pos) {
            let lbl = entry.prompt_preview(40);
            self.comfy.queue.push_front(entry);
            self.status_text = SharedString::from(format!("Moved to #1 Up Next: {lbl}"));
            self.sync_results_views(None, cx);
            cx.notify();
        }
    }

    pub(crate) fn toggle_comfy_queue_paused(&mut self, cx: &mut Context<Self>) {
        self.comfy.queue_paused = !self.comfy.queue_paused;
        if self.comfy.queue_paused {
            self.status_text = SharedString::from(
                "ComfyUI queue paused — active render finishes, queued jobs will wait",
            );
        } else {
            self.status_text = SharedString::from("ComfyUI queue resumed");
            self.drain_comfy_queue(cx);
        }
        self.sync_results_views(None, cx);
        cx.notify();
    }

    pub(crate) fn skip_current_comfy_render(&mut self, cx: &mut Context<Self>) {
        if let Some(flag) = &self.comfy.cancel_flag {
            self.comfy.skip_current_only = true;
            flag.store(true, Ordering::Relaxed);
            self.status_text = SharedString::from(if self.comfy.queue.is_empty() {
                "Skipping active ComfyUI render…"
            } else {
                "Skipping active render — advancing to next queued job…"
            });
            self.sync_results_views(None, cx);
            cx.notify();
        }
    }

    pub(crate) fn yank_queued_comfy_job(
        &mut self,
        id: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(entry) = self.comfy.queue.iter().find(|e| e.id == id).cloned() else {
            return;
        };
        let prompt = entry.raw_prompt();
        if !prompt.trim().is_empty() {
            self.pull_text_into_prompt(prompt, "Yanked queued render prompt into Prompt", window, cx);
        }
    }

    pub(crate) fn clear_comfy_queue(&mut self, cx: &mut Context<Self>) {
        let cleared = self.comfy.queue.len();
        if cleared == 0 {
            return;
        }
        self.comfy.queue.clear();
        self.comfy.queue_paused = false;
        self.status_text = SharedString::from(format!(
            "Cleared {cleared} queued ComfyUI {}",
            if cleared == 1 { "render" } else { "renders" }
        ));
        self.sync_results_views(None, cx);
        cx.notify();
    }

    pub(crate) fn stop_comfy_generation(&mut self, cx: &mut Context<Self>) -> bool {
        self.kobo.replay_queue.clear();
        self.kobo.active_replay_node_id = None;
        self.kobo.pending_milestone_op = None;
        self.kobo.next_dispatch_seed = None;
        let had_queue = !self.comfy.queue.is_empty();
        self.comfy.queue.clear();
        self.comfy.queue_paused = false;
        self.comfy.skip_current_only = false;
        if let Some(flag) = &self.comfy.cancel_flag {
            flag.store(true, Ordering::Relaxed);
            self.status_text = SharedString::from(if had_queue {
                "Stopping ComfyUI render & clearing queue…"
            } else {
                "Stopping ComfyUI render…"
            });
            self.sync_results_views(None, cx);
            cx.notify();
            return true;
        }
        if had_queue {
            self.status_text = SharedString::from("Cleared ComfyUI render queue");
            self.sync_results_views(None, cx);
            cx.notify();
            return true;
        }
        false
    }

    fn drain_comfy_queue(&mut self, cx: &mut Context<Self>) {
        if self.comfy.busy || self.comfy.queue_paused {
            return;
        }
        // If a Kōbō Replay step exited via error or cancellation without reaching
        // `notify_kobo_stage_result_with_milestone`, clear stuck replay state immediately so
        // subsequent normal renders never overwrite an old milestone!
        if self.kobo.active_replay_node_id.is_some() {
            self.kobo.active_replay_node_id = None;
            self.kobo.replay_queue.clear();
            self.kobo.next_dispatch_seed = None;
            self.kobo.pending_milestone_op = None;
        }
        let Some(mut entry) = self.comfy.queue.pop_front() else {
            self.kobo.active_chain_anchor = None;
            self.kobo.last_chain_output = None;
            return;
        };
        self.rebase_queued_kobo_entry(&mut entry);
        match entry.job {
            QueuedComfyJob::Single {
                session_id,
                session_name,
                prompt_text,
                overrides,
                in_place_user_turn_id,
                active_workflow,
                session_negative,
            } => {
                self.start_single_comfy_render(
                    session_id,
                    session_name,
                    prompt_text,
                    overrides,
                    in_place_user_turn_id,
                    active_workflow,
                    session_negative,
                    cx,
                );
            }
            QueuedComfyJob::PromptCards {
                session_id,
                session_name,
                cards,
                explicit_overrides,
                in_place_user_turn_id,
                active_workflow,
                session_negative,
            } => {
                self.start_prompt_cards_comfy_render(
                    session_id,
                    session_name,
                    cards,
                    explicit_overrides,
                    in_place_user_turn_id,
                    active_workflow,
                    session_negative,
                    cx,
                );
            }
            QueuedComfyJob::Matrix {
                session_id,
                session_name,
                spec,
                prompt_text,
                active_workflow,
                session_negative,
            } => {
                self.start_deck_matrix_comfy_render(
                    session_id,
                    session_name,
                    spec,
                    prompt_text,
                    active_workflow,
                    session_negative,
                    None,
                    cx,
                );
            }
            QueuedComfyJob::MoodStrip {
                session_id,
                session_name,
                frames,
                active_workflow,
                session_negative,
            } => {
                self.start_mood_strip_comfy_render(
                    session_id,
                    session_name,
                    frames,
                    active_workflow,
                    session_negative,
                    cx,
                );
            }
            QueuedComfyJob::EditImage {
                session_id,
                session_name,
                source_path,
                extra_source_paths,
                prompt_text,
                workflow,
                edit_resolution,
                batch_count,
                session_negative,
            } => {
                self.start_edit_image_comfy_render(
                    session_id,
                    session_name,
                    source_path,
                    extra_source_paths,
                    prompt_text,
                    workflow,
                    edit_resolution,
                    batch_count,
                    session_negative,
                    cx,
                );
            }
            QueuedComfyJob::PoseImage {
                session_id,
                session_name,
                source_paths,
                prompt_text,
                overrides,
                session_negative,
            } => {
                self.start_pose_image_comfy_render(
                    session_id,
                    session_name,
                    source_paths,
                    prompt_text,
                    overrides,
                    session_negative,
                    cx,
                );
            }
            QueuedComfyJob::InpaintImage {
                session_id,
                session_name,
                source_path,
                mask_path,
                prompt_text,
                workflow,
                is_outpaint,
                orig_source_path,
                stitch_plan,
                cleanup_temp_files,
                session_negative,
            } => {
                self.start_inpaint_image_comfy_render(
                    session_id,
                    session_name,
                    source_path,
                    mask_path,
                    prompt_text,
                    workflow,
                    is_outpaint,
                    orig_source_path,
                    stitch_plan,
                    cleanup_temp_files,
                    session_negative,
                    cx,
                );
            }
            QueuedComfyJob::CutoutImage {
                session_id,
                session_name,
                source_path,
                orig_source_path,
                workflow,
                placement,
                cleanup_temp_files,
            } => {
                self.start_cutout_image_comfy_render(
                    session_id,
                    session_name,
                    source_path,
                    orig_source_path,
                    workflow,
                    placement,
                    cleanup_temp_files,
                    cx,
                );
            }
            QueuedComfyJob::UpscaleImage {
                session_id,
                session_name,
                source_path,
                workflow,
                scale_factor,
            } => {
                self.start_upscale_image_comfy_render(
                    session_id,
                    session_name,
                    source_path,
                    workflow,
                    scale_factor,
                    cx,
                );
            }
        }
    }

    /// Enters Image Edit mode for `path` (Option 1 chained editing): attaches the source image
    /// strip above Prompt without switching the top config bar, and focuses Prompt so the user
    /// can type an edit instruction and press `Alt+Enter`.
    pub(crate) fn start_edit_image_from_path(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.overlays.image_context_menu = None;
        self.overlays.image_lightbox = None;
        if self.layout.kobo_mode {
            self.comfy.editing_source_image = Some(path.clone());
            self.comfy.editing_extra_images.clear();
            self.open_kobo_studio(path, KoboTool::Edit, None, None, None, window, cx);
            return;
        }
        let fname = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("image")
            .to_string();
        if self.layout.pre_staged_bar_mode.is_none()
            && !matches!(
                self.layout.model_bar_mode,
                ModelBarMode::ComfyEdit | ModelBarMode::ComfyPose
            )
        {
            self.layout.pre_staged_bar_mode = Some(self.layout.model_bar_mode);
        }
        self.comfy.editing_source_image = Some(path.clone());
        self.comfy.editing_extra_images.clear();
        self.comfy.posing_source_images.clear();
        self.comfy.pose_override_workflow = None;
        self.comfy.pose_override_ar = None;
        self.set_active_comfy_image(Some(path), cx);
        self.prompt.intent_override = IntentOverride::Auto;
        if !self.comfy.diffusion_enabled {
            self.comfy.diffusion_enabled = true;
            self.persist_session_toggles();
        }
        self.set_config_bar_mode(ModelBarMode::ComfyEdit, Some(window), cx);
        let wf_lbl = self
            .comfy
            .edit_override_workflow
            .clone()
            .or_else(|| self.active_comfy_edit_workflow_stem())
            .unwrap_or_else(|| "no edit workflow".to_string());
        self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
        self.sync_prompt_placeholder(window, cx);
        self.status_text = SharedString::from(sc_hint(&format!(
            "Editing {fname} ({wf_lbl}) — type your edit & press Ctrl+Enter (Esc exits)"
        )));
        cx.notify();
    }

    pub(crate) fn clear_prompt_transient_ui(&mut self) {
        self.prompt.active_signature_help = None;
        self.prompt.slash_matches.clear();
        self.prompt.predictive_popup_open = false;
        self.prompt.predictive_items.clear();
        self.prompt.history_popup_open = false;
        self.prompt.history_cursor = None;
        self.prompt.ghost_suggestion = None;
        self.prompt.grammar_issues.clear();
        self.prompt.grammar_hover = None;
    }

    /// Dispatches an Image Edit instruction directly to ComfyUI (zero LLM), clearing Prompt
    /// and all transient slash/syntax/predictive overlays cleanly.
    pub(crate) fn dispatch_edit_image_from_prompt(
        &mut self,
        edit_src: PathBuf,
        instruction: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let instruction = instruction.trim().to_string();
        if instruction.is_empty() {
            return;
        }
        self.prompt.input.update(cx, |inp, cx| {
            inp.set_value("", window, cx);
        });
        self.clear_prompt_transient_ui();
        let session_id = self.active_session_id.clone();
        let _ = self.store.push_prompt_history(&session_id, &instruction);
        self.prompt.history.push(instruction.clone());
        let fname = edit_src
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("image");
        if let Ok(turn) = self.store.append_turn(
            &session_id,
            "user",
            &format!("/edit-image {fname}: {instruction}"),
            "",
            "",
        ) {
            self.turns.push(turn);
            self.sync_results_views(Some(window), cx);
        }
        let wf_ov = self.comfy.edit_override_workflow.take();
        let res_ov = self.comfy.edit_override_res.take();
        let extra_imgs = std::mem::take(&mut self.comfy.editing_extra_images);
        if self.comfy.editing_source_image.take().is_some() {
            self.restore_bar_mode_after_staged_clear(Some(window), cx);
            self.sync_prompt_placeholder(window, cx);
        }
        self.edit_images_in_comfy(edit_src, extra_imgs, instruction, wf_ov, res_ov, None, cx);
    }

    /// Returns all currently staged Edit reference images (`1..=4`: primary + optional extras).
    pub(crate) fn all_staged_edit_images(&self) -> Vec<PathBuf> {
        let mut out = Vec::new();
        if let Some(ref primary) = self.comfy.editing_source_image {
            out.push(primary.clone());
        }
        for p in &self.comfy.editing_extra_images {
            if !out.contains(p) && out.len() < 4 {
                out.push(p.clone());
            }
        }
        out
    }

    /// Appends an additional reference image (up to 4 total: `<image1>`..`<image4>`) into Image Edit.
    pub(crate) fn add_edit_source_image(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.overlays.image_context_menu = None;
        if self.comfy.editing_source_image.is_none() {
            self.start_edit_image_from_path(path, window, cx);
            return;
        }
        let all = self.all_staged_edit_images();
        if all.contains(&path) {
            self.status_text = SharedString::from("Image is already staged in Image Edit");
            cx.notify();
            return;
        }
        if all.len() >= 4 {
            self.status_text = SharedString::from(
                "Image Edit supports up to 4 reference images (<image1>–<image4>)",
            );
            cx.notify();
            return;
        }
        let fname = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("image")
            .to_string();
        self.comfy.editing_extra_images.push(path);
        let total = self.all_staged_edit_images().len();
        self.status_text = SharedString::from(format!(
            "Added {fname} to Image Edit ({total}/4 — reference as <image{total}>)"
        ));
        self.sync_prompt_placeholder(window, cx);
        cx.notify();
    }

    /// Removes a reference image by 0-based index from staged Multi-Image Edit.
    pub(crate) fn remove_edit_source_image(
        &mut self,
        idx: usize,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if idx == 0 {
            if !self.comfy.editing_extra_images.is_empty() {
                let promoted = self.comfy.editing_extra_images.remove(0);
                self.comfy.editing_source_image = Some(promoted.clone());
                self.set_active_comfy_image(Some(promoted), cx);
                self.status_text = SharedString::from(format!(
                    "Removed <image1> — {} image(s) left in Image Edit",
                    self.all_staged_edit_images().len()
                ));
                if let Some(win) = window {
                    self.sync_prompt_placeholder(win, cx);
                }
                cx.notify();
            } else {
                self.clear_edit_image_source(window, cx);
            }
            return;
        }
        let extra_idx = idx - 1;
        if extra_idx < self.comfy.editing_extra_images.len() {
            self.comfy.editing_extra_images.remove(extra_idx);
            self.status_text = SharedString::from(format!(
                "Removed <image{}> from Image Edit ({}/4)",
                idx + 1,
                self.all_staged_edit_images().len()
            ));
            if let Some(win) = window {
                self.sync_prompt_placeholder(win, cx);
            }
            cx.notify();
        }
    }

    pub(crate) fn clear_edit_image_source(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let had = self.comfy.editing_source_image.take().is_some()
            || !self.comfy.editing_extra_images.is_empty();
        self.comfy.editing_extra_images.clear();
        if had {
            self.comfy.edit_override_workflow = None;
            self.comfy.edit_override_res = None;
            if let Some(win) = window {
                self.restore_bar_mode_after_staged_clear(Some(win), cx);
                self.sync_prompt_placeholder(win, cx);
            } else {
                self.restore_bar_mode_after_staged_clear(None, cx);
            }
            self.status_text = SharedString::from("Cleared Image Edit source");
            cx.notify();
        }
    }

    fn ensure_comfy_network_allowed(&self) -> Result<(), String> {
        let url = self.config.comfyui.url.trim();
        if !is_local_or_lan_url(url) && !self.config.providers.global_online {
            return Err(format!(
                "ComfyUI server '{url}' is external — enable Global Online (top-left) to connect"
            ));
        }
        Ok(())
    }

    pub(crate) fn edit_image_in_comfy(
        &mut self,
        source_path: PathBuf,
        instruction: String,
        workflow_override: Option<String>,
        edit_res_override: Option<u32>,
        batch_override: Option<u8>,
        cx: &mut Context<Self>,
    ) {
        self.edit_images_in_comfy(
            source_path,
            Vec::new(),
            instruction,
            workflow_override,
            edit_res_override,
            batch_override,
            cx,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn edit_images_in_comfy(
        &mut self,
        source_path: PathBuf,
        extra_source_paths: Vec<PathBuf>,
        instruction: String,
        workflow_override: Option<String>,
        edit_res_override: Option<u32>,
        batch_override: Option<u8>,
        cx: &mut Context<Self>,
    ) {
        let instruction = instruction.trim().to_string();
        if instruction.is_empty() {
            self.status_text = SharedString::from("Type an edit instruction for Image Edit");
            cx.notify();
            return;
        }
        let session_id = self.active_session_id.clone();
        let session_name = self.active_session_name();
        let wf_req = workflow_override
            .or_else(|| {
                self.comfy
                    .editing_source_image
                    .as_ref()
                    .and_then(|_| self.comfy.edit_override_workflow.clone())
            })
            .or_else(|| self.active_comfy_edit_workflow_stem());
        let edit_res_override = edit_res_override.or_else(|| {
            self.comfy
                .editing_source_image
                .as_ref()
                .and_then(|_| self.comfy.edit_override_res)
        });
        let batch_count = batch_override
            .or_else(|| wf_req.as_deref().and_then(|s| self.config.comfyui.profile_for(s).batch_count))
            .unwrap_or(1)
            .clamp(1, 4);
        let session_negative = self.comfy.active_negative.clone();
        if self.comfy.busy || self.comfy.queue_paused {
            let qid = self.push_comfy_queue_job(QueuedComfyJob::EditImage {
                session_id,
                session_name,
                source_path,
                extra_source_paths,
                prompt_text: instruction,
                workflow: wf_req,
                edit_resolution: edit_res_override,
                batch_count,
                session_negative,
            });
            self.status_text = SharedString::from(format!(
                "Queued Image Edit #{qid} ({} waiting)",
                self.comfy.queue.len()
            ));
            self.sync_results_views(None, cx);
            cx.notify();
            return;
        }
        self.begin_kobo_direct_job(&source_path);
        self.start_edit_image_comfy_render(
            session_id,
            session_name,
            source_path,
            extra_source_paths,
            instruction,
            wf_req,
            edit_res_override,
            batch_count,
            session_negative,
            cx,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn start_edit_image_comfy_render(
        &mut self,
        session_id: String,
        session_name: String,
        source_path: PathBuf,
        extra_source_paths: Vec<PathBuf>,
        prompt_text: String,
        workflow_req: Option<String>,
        edit_res_override: Option<u32>,
        batch_count: u8,
        session_negative: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let live_url = self.comfy.url_input.read(cx).value().trim().to_string();
        if !live_url.is_empty() && live_url != self.config.comfyui.url {
            self.config.comfyui.url = live_url;
            self.persist_config();
        }
        let report_edit_err = |this: &mut Self, err_msg: String, cx: &mut Context<Self>| {
            let is_active = this.active_session_id == session_id;
            if let Ok(turn) =
                this.store
                    .append_turn(&session_id, "error", &err_msg, "", "ComfyUI Edit")
                && is_active
            {
                this.turns.push(turn);
                this.sync_results_views(None, cx);
            }
            this.status_text = SharedString::from(err_msg);
            cx.notify();
            this.drain_comfy_queue(cx);
        };
        if let Err(msg) = self.ensure_comfy_network_allowed() {
            report_edit_err(self, msg, cx);
            return;
        }
        let Some(wf) = resolve_comfy_workflow_for_role(
            &self.comfy.workflows,
            WorkflowRole::Edit,
            workflow_req.as_deref(),
        ) else {
            report_edit_err(
                self,
                "No Image Edit workflow found — add a LoadImage + Prompt workflow (e.g. qwen-edit-quality.json) in Alt+G → Image Edit".to_string(),
                cx,
            );
            return;
        };
        let prof = self.config.comfyui.profile_for(&wf.stem);
        let neg = session_negative
            .or(prof.negative_prompt.clone())
            .or_else(|| wf.info.defaults.negative_prompt.clone());
        let comfy_url = self.config.comfyui.url.clone();
        self.kobo_prepare_warm_vram_for_workflow(&comfy_url, &wf.stem, cx);
        let warm_clean_cache = self.kobo_effective_clean_cache_flag(&comfy_url, &wf.stem);
        let pinned_seed = self.kobo.next_dispatch_seed.take().or_else(|| {
            (self.layout.kobo_mode && self.kobo.seed_locked)
                .then_some(self.kobo.locked_seed)
                .flatten()
        });
        let patch_opts = ComfyPatchOptions {
            prompt: prompt_text.clone(),
            negative_prompt: neg,
            seed: pinned_seed,
            megapixels: None,
            aspect_ratio: None,
            max_mp: self.config.comfyui.max_mp as f64,
            steps: prof.steps,
            cfg: prof.cfg.map(|v| v as f64),
            sampler_name: prof.sampler_name.clone(),
            scheduler: prof.scheduler.clone(),
            clean_cache: warm_clean_cache,
            valid_aspect_ratios: self.comfy.server_info.aspect_ratios.clone(),
            input_image_name: None, // populated after upload_image
            input_image_names: Vec::new(),
            mask_image_name: None,
            edit_resolution: edit_res_override.or(prof.edit_resolution),
            denoise: prof.denoise.map(|v| v as f64),
            scale_factor: None,
            inpaint_tight_mask: false,
        };
        let batch_count = batch_count.clamp(1, 4);
        if warm_clean_cache == Some(false) {
            self.kobo_mark_comfy_warm(comfy_url.clone(), wf.stem.clone(), cx);
        }
        let out_root = expand_tilde_path(&self.config.comfyui.output_dir);
        let thumb_px = self.config.comfyui.thumb_px;
        let auth_hdr = self.active_comfy_auth_header();
        let comfy_timeout = self
            .config
            .providers
            .active_comfy(&self.comfy.edit_id)
            .timeout_secs;
        let global_online = self.config.providers.global_online;

        let cancel = Arc::new(AtomicBool::new(false));
        self.comfy.cancel_flag = Some(cancel.clone());
        self.comfy.busy = true;
        self.comfy.started_at = Some(Instant::now());
        self.comfy.is_remote = !is_local_or_lan_url(&comfy_url);
        let init_prog = ComfyProgress {
            workflow: wf.stem.clone(),
            batch_index: 1,
            batch_total: batch_count,
            stage: "uploading image".to_string(),
            step: None,
            max_steps: None,
            elapsed_secs: 0,
        };
        self.status_text = SharedString::from(init_prog.format_status());
        self.comfy.progress = Some(init_prog);
        cx.notify();

        let (progress_tx, mut progress_rx) = mpsc::unbounded_channel::<ComfyProgress>();
        let wf_path = wf.path.clone();
        let wf_stem = wf.stem.clone();
        let mut all_src_bg = vec![source_path.clone()];
        for ep in extra_source_paths {
            if !all_src_bg.contains(&ep) && all_src_bg.len() < 4 {
                all_src_bg.push(ep);
            }
        }
        let rt = self.rt.clone();
        let cancel_check = cancel.clone();
        let handle = rt.spawn(async move {
            let client = ComfyClient::with_auth_and_timeout(
                comfy_url,
                auth_hdr,
                global_online,
                comfy_timeout,
            )?;
            let mut uploaded_names = Vec::with_capacity(all_src_bg.len());
            for p in &all_src_bg {
                uploaded_names.push(client.upload_image(p).await?);
            }
            let mut opts_with_img = patch_opts;
            if uploaded_names.len() > 1 {
                opts_with_img.input_image_names = uploaded_names;
            } else if let Some(first) = uploaded_names.into_iter().next() {
                opts_with_img.input_image_name = Some(first);
            }
            client
                .run_batch(
                    &wf_path,
                    &wf_stem,
                    &opts_with_img,
                    batch_count,
                    &out_root,
                    &session_name,
                    thumb_px,
                    &cancel,
                    |prog| {
                        let _ = progress_tx.send(prog);
                    },
                )
                .await
        });

        let wf_label = wf.stem.clone();
        let _ = source_path;
        cx.spawn(async move |this, cx| {
            while let Some(prog) = progress_rx.recv().await {
                if this
                    .update(cx, |app, cx| {
                        app.status_text = SharedString::from(prog.format_status());
                        app.comfy.progress = Some(prog);
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
            let res = handle.await;
            let was_cancelled = cancel_check.load(Ordering::Relaxed);
            let _ = this.update(cx, |app, cx| {
                app.comfy.busy = false;
                app.comfy.cancel_flag = None;
                app.comfy.progress = None;
                app.comfy.started_at = None;
                app.comfy.is_remote = false;
                let is_active = app.active_session_id == session_id;
                let model_tag = format!("ComfyUI Edit ({wf_label})");
                match res {
                    Ok(Ok(images)) if !images.is_empty() => {
                        let count = images.len();
                        if let Some(first_out) = images.first() {
                            if is_active {
                                app.set_active_comfy_image(Some(first_out.path.clone()), cx);
                                app.notify_kobo_stage_result_with_milestone(
                                    &source_path,
                                    first_out.path.clone(),
                                    Some(first_out.seed),
                                    MilestoneOp::Edit {
                                        prompt: prompt_text.clone(),
                                        workflow: Some(wf_label.clone()),
                                        seed: Some(first_out.seed),
                                        extra_refs: Vec::new(),
                                        negative_prompt: None,
                                    },
                                    cx,
                                );
                            } else {
                                let _ = app.store.update_session_active_comfy_image(
                                    &session_id,
                                    Some(&first_out.path.to_string_lossy()),
                                );
                            }
                        }
                        let md = format_rendered_images_markdown(&images, &prompt_text);
                        if let Ok(turn) = app.store.append_turn_with_kind(
                            &session_id,
                            "assistant",
                            &md,
                            "",
                            &model_tag,
                            TurnKind::ComfyRender,
                        ) && is_active
                        {
                            app.turns.push(turn);
                        }
                        if is_active {
                            app.refresh_predictive_sources();
                            app.sync_results_views(None, cx);
                            if app.results.autoscroll {
                                app.results.scroll.scroll_to_bottom();
                            }
                        }
                        if app.layout.collage_mode {
                            app.refresh_deck_items_async(cx);
                        }
                        app.status_text = SharedString::from(format!(
                            "Image Edit ({wf_label}): rendered {count} {} (source advanced for chained edits)",
                            if count == 1 { "image" } else { "images" }
                        ));
                    }
                    Ok(Ok(_)) => {
                        app.status_text = SharedString::from(if was_cancelled {
                            "Image Edit cancelled"
                        } else {
                            "Image Edit produced no output images"
                        });
                    }
                    Ok(Err(err)) => {
                        let msg = format!("Image Edit ({wf_label}) error: {err}");
                        if let Ok(turn) = app.store.append_turn(
                            &session_id,
                            "error",
                            &msg,
                            "",
                            &model_tag,
                        ) && is_active
                        {
                            app.turns.push(turn);
                            app.sync_results_views(None, cx);
                        }
                        app.status_text = SharedString::from(msg);
                    }
                    Err(join_err) => {
                        let msg = format!("Image Edit ({wf_label}) task failed: {join_err}");
                        if let Ok(turn) = app.store.append_turn(
                            &session_id,
                            "error",
                            &msg,
                            "",
                            &model_tag,
                        ) && is_active
                        {
                            app.turns.push(turn);
                            app.sync_results_views(None, cx);
                        }
                        app.status_text = SharedString::from(msg);
                    }
                }
                cx.notify();
                app.drain_comfy_queue(cx);
            });
        })
        .detach();
    }

    /// Enters Image Pose mode for one or more subject reference image(s), attaching the Pose
    /// strip above Prompt without switching the top config bar, and focuses Prompt so the user
    /// can write a pose scene prompt using `{SUBJECT}` (auto-prepended if omitted).
    pub(crate) fn start_pose_images_from_paths(
        &mut self,
        paths: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.overlays.image_context_menu = None;
        self.overlays.image_lightbox = None;
        let sess_name = self.active_session_name();
        let out_dir = self.config.comfyui.output_dir.clone();
        let persisted = match import_images_into_session_gallery(&out_dir, &sess_name, paths) {
            Ok(v) if !v.is_empty() => v,
            _ => {
                let valid: Vec<PathBuf> = paths
                    .iter()
                    .filter(|p| p.is_file() && is_supported_image_ext(p))
                    .cloned()
                    .collect();
                if valid.is_empty() {
                    self.status_text = SharedString::from(
                        "No supported images found for Pose (.png, .jpg, .jpeg, .webp)",
                    );
                    cx.notify();
                    return;
                }
                valid
            }
        };
        if self.layout.pre_staged_bar_mode.is_none()
            && !matches!(
                self.layout.model_bar_mode,
                ModelBarMode::ComfyEdit | ModelBarMode::ComfyPose
            )
        {
            self.layout.pre_staged_bar_mode = Some(self.layout.model_bar_mode);
        }
        self.comfy.editing_source_image = None;
        self.comfy.edit_override_workflow = None;
        self.comfy.edit_override_res = None;
        self.prompt.vision_images.clear();
        self.comfy.posing_source_images = persisted.into_iter().take(4).collect();
        if let Some(first) = self.comfy.posing_source_images.first().cloned() {
            if self.layout.kobo_mode {
                self.open_kobo_studio(first, KoboTool::Pose, None, None, None, window, cx);
                return;
            }
            self.set_active_comfy_image(Some(first), cx);
        }
        self.deck.selects_dirty = true;
        self.refresh_deck_items();
        self.refresh_predictive_sources();
        self.hydrate_visible_deck_items(cx);
        self.prompt.intent_override = IntentOverride::Auto;
        if !self.comfy.diffusion_enabled {
            self.comfy.diffusion_enabled = true;
            self.persist_session_toggles();
        }
        self.set_config_bar_mode(ModelBarMode::ComfyPose, Some(window), cx);
        let wf_lbl = self
            .comfy
            .pose_override_workflow
            .clone()
            .or_else(|| self.active_comfy_pose_workflow_stem())
            .unwrap_or_else(|| "no pose workflow".to_string());
        let cnt = self.comfy.posing_source_images.len();
        let first_name = self.comfy.posing_source_images[0]
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("image");
        self.prompt.input.update(cx, |ed, cx| ed.focus(window, cx));
        self.status_text = SharedString::from(sc_hint(&format!(
            "Pose mode ({wf_lbl}): {first_name}{} — write SUBJECT in ALL CAPS where the reference belongs (auto-prepended if omitted) & press Ctrl+Enter",
            if cnt > 1 { format!(" +{}", cnt - 1) } else { String::new() }
        )));
        self.sync_prompt_placeholder(window, cx);
        cx.notify();
    }

    /// Appends a single image (e.g. from Gallery/Results/Lightbox right-click menu) to the
    /// active Pose strip (up to 4 images, deduplicated).
    pub(crate) fn append_pose_image_from_path(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.overlays.image_context_menu = None;
        self.overlays.image_lightbox = None;
        if self.comfy.posing_source_images.contains(&path) {
            self.status_text = SharedString::from("Image is already staged in Pose");
            cx.notify();
            return;
        }
        if self.comfy.posing_source_images.len() >= 4 {
            self.status_text = SharedString::from("Pose supports up to 4 reference images");
            cx.notify();
            return;
        }
        let mut combined = self.comfy.posing_source_images.clone();
        combined.push(path);
        self.start_pose_images_from_paths(&combined, window, cx);
    }

    /// Appends additional subject/reference image(s) to the active Pose strip (up to 4).
    pub(crate) fn prompt_add_edit_reference_images(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(SharedString::from("Add Edit Reference Image(s) (up to 4)")),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let _ = this.update_in(cx, |app, window, cx| {
                for p in paths {
                    if app.all_staged_edit_images().len() >= 4 {
                        break;
                    }
                    app.add_edit_source_image(p, window, cx);
                }
            });
        })
        .detach();
    }

    pub(crate) fn prompt_add_pose_reference_images(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(SharedString::from("Add Pose Reference Image(s)")),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let _ = this.update_in(cx, |app, window, cx| {
                let mut combined = app.comfy.posing_source_images.clone();
                for p in paths {
                    if combined.len() >= 4 {
                        break;
                    }
                    if !combined.contains(&p) {
                        combined.push(p);
                    }
                }
                app.start_pose_images_from_paths(&combined, window, cx);
            });
        })
        .detach();
    }

    /// Opens an OS file picker to import an external image from disk directly into an Armed
    /// Command Bar `image:` parameter slot (e.g. `/edit-image`, `/render-image-edit`,
    /// `/draft-image-edit`, `/pose-image`, `/describe`, `/critique`).
    pub(crate) fn prompt_pick_external_image_for_armed_slot(
        &mut self,
        slot_idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(SharedString::from("Choose External Image from Disk")),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(src) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update_in(cx, |app, window, cx| {
                // Copy into session gallery so the command's image slot resolves reliably!
                app.import_images_to_gallery_paths(&[src.clone()], false, false, Some(window), cx);
                let fname = src
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("image.png")
                    .to_string();
                let resolved_name = app
                    .deck
                    .items
                    .iter()
                    .find(|it| !it.in_trash && it.filename == fname)
                    .or_else(|| app.deck.items.first())
                    .map(|it| it.filename.clone())
                    .unwrap_or(fname);
                if let Some(ref mut act) = app.prompt.armed_action
                    && let Some(param) = act.params.get_mut(slot_idx)
                {
                    param.value = Some(resolved_name.clone());
                    act.dropdown_open = false;
                }
                app.status_text =
                    SharedString::from(format!("Selected external image `{resolved_name}`"));
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn remove_pose_source_image(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx < self.comfy.posing_source_images.len() {
            self.comfy.posing_source_images.remove(idx);
            if self.comfy.posing_source_images.is_empty() {
                self.comfy.pose_override_workflow = None;
                self.comfy.pose_override_ar = None;
                self.restore_bar_mode_after_staged_clear(None, cx);
            }
            cx.notify();
        }
    }

    pub(crate) fn clear_pose_source_images(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if !self.comfy.posing_source_images.is_empty() {
            self.comfy.posing_source_images.clear();
            self.comfy.pose_override_workflow = None;
            self.comfy.pose_override_ar = None;
            if let Some(win) = window {
                self.restore_bar_mode_after_staged_clear(Some(win), cx);
                self.sync_prompt_placeholder(win, cx);
            } else {
                self.restore_bar_mode_after_staged_clear(None, cx);
            }
            self.status_text = SharedString::from("Cleared Image Pose subject(s)");
            cx.notify();
        }
    }

    pub(crate) fn resolve_target_pose_images(&self) -> Vec<PathBuf> {
        let staged: Vec<PathBuf> = self
            .comfy
            .posing_source_images
            .iter()
            .filter(|p| p.is_file())
            .cloned()
            .collect();
        if !staged.is_empty() {
            return staged;
        }
        if let Some(active) = self.resolve_target_active_image() {
            return vec![active];
        }
        Vec::new()
    }

    pub(crate) fn dispatch_pose_image_from_prompt(
        &mut self,
        source_paths: Vec<PathBuf>,
        prompt_text: String,
        overrides: RenderOverrides,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let prompt_text = prompt_text.trim().to_string();
        if prompt_text.is_empty() {
            return;
        }
        self.prompt.input.update(cx, |inp, cx| {
            inp.set_value("", window, cx);
        });
        self.clear_prompt_transient_ui();
        let session_id = self.active_session_id.clone();
        let _ = self.store.push_prompt_history(&session_id, &prompt_text);
        self.prompt.history.push(prompt_text.clone());
        let fname = source_paths
            .first()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("image");
        let extra = if source_paths.len() > 1 {
            format!(" +{}", source_paths.len() - 1)
        } else {
            String::new()
        };
        let (final_prompt, _) = ensure_pose_subject_placeholder(&prompt_text, "{SUBJECT}");
        if let Ok(turn) = self.store.append_turn(
            &session_id,
            "user",
            &format!("/pose-image ({fname}{extra})\n{final_prompt}"),
            "",
            "",
        ) {
            self.turns.push(turn);
            self.sync_results_views(Some(window), cx);
        }
        let mut overrides = overrides;
        if !self.comfy.posing_source_images.is_empty() {
            if overrides.workflow.is_none() {
                overrides.workflow = self.comfy.pose_override_workflow.take();
            } else {
                self.comfy.pose_override_workflow = None;
            }
            if overrides.aspect_ratio.is_none() {
                overrides.aspect_ratio = self.comfy.pose_override_ar.take();
            } else {
                self.comfy.pose_override_ar = None;
            }
            self.comfy.posing_source_images.clear();
            self.restore_bar_mode_after_staged_clear(Some(window), cx);
            self.sync_prompt_placeholder(window, cx);
        }
        self.pose_image_in_comfy(source_paths, final_prompt, overrides, cx);
    }

    pub(crate) fn pose_image_in_comfy(
        &mut self,
        source_paths: Vec<PathBuf>,
        prompt_text: String,
        mut overrides: RenderOverrides,
        cx: &mut Context<Self>,
    ) {
        let prompt_text = prompt_text.trim().to_string();
        if prompt_text.is_empty() {
            self.status_text = SharedString::from("Type a pose prompt for Image Pose");
            cx.notify();
            return;
        }
        let (prompt_text, _) = ensure_pose_subject_placeholder(&prompt_text, "{SUBJECT}");
        if source_paths.is_empty() {
            self.status_text = SharedString::from("Attach at least one subject image for Pose");
            cx.notify();
            return;
        }
        if !self.comfy.posing_source_images.is_empty() {
            if overrides.workflow.is_none() {
                overrides.workflow = self.comfy.pose_override_workflow.clone();
            }
            if overrides.aspect_ratio.is_none() {
                overrides.aspect_ratio = self.comfy.pose_override_ar.clone();
            }
        }
        let session_id = self.active_session_id.clone();
        let session_name = self.active_session_name();
        let session_negative = self.comfy.active_negative.clone();
        if self.comfy.busy || self.comfy.queue_paused {
            let qid = self.push_comfy_queue_job(QueuedComfyJob::PoseImage {
                session_id,
                session_name,
                source_paths,
                prompt_text,
                overrides,
                session_negative,
            });
            self.status_text = SharedString::from(format!(
                "Queued Image Pose #{qid} ({} waiting)",
                self.comfy.queue.len()
            ));
            self.sync_results_views(None, cx);
            cx.notify();
            return;
        }
        if let Some(first_pose) = source_paths.first() {
            self.begin_kobo_direct_job(first_pose);
        }
        self.start_pose_image_comfy_render(
            session_id,
            session_name,
            source_paths,
            prompt_text,
            overrides,
            session_negative,
            cx,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn start_pose_image_comfy_render(
        &mut self,
        session_id: String,
        session_name: String,
        source_paths: Vec<PathBuf>,
        prompt_text: String,
        overrides: RenderOverrides,
        session_negative: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let live_url = self.comfy.url_input.read(cx).value().trim().to_string();
        if !live_url.is_empty() && live_url != self.config.comfyui.url {
            self.config.comfyui.url = live_url;
            self.persist_config();
        }
        let report_pose_err = |this: &mut Self, err_msg: String, cx: &mut Context<Self>| {
            let is_active = this.active_session_id == session_id;
            if let Ok(turn) =
                this.store
                    .append_turn(&session_id, "error", &err_msg, "", "ComfyUI Pose")
                && is_active
            {
                this.turns.push(turn);
                this.sync_results_views(None, cx);
            }
            this.status_text = SharedString::from(err_msg);
            cx.notify();
            this.drain_comfy_queue(cx);
        };
        if let Err(msg) = self.ensure_comfy_network_allowed() {
            report_pose_err(self, msg, cx);
            return;
        }
        let wf_req = overrides
            .workflow
            .clone()
            .or_else(|| self.active_comfy_pose_workflow_stem());
        let Some(wf) = resolve_comfy_workflow_for_role(
            &self.comfy.workflows,
            WorkflowRole::Pose,
            wf_req.as_deref(),
        ) else {
            report_pose_err(
                self,
                "No Image Pose workflow found — add a Pose workflow (e.g. qwen-pose-turbo.json) in Alt+G → Image Pose".to_string(),
                cx,
            );
            return;
        };
        let ph = wf
            .info
            .subject_placeholder
            .as_deref()
            .unwrap_or("{SUBJECT}");
        let (final_prompt, was_auto_prepended) =
            ensure_pose_subject_placeholder(&prompt_text, ph);
        let prof = self.config.comfyui.profile_for(&wf.stem);
        let neg = overrides
            .negative_prompt
            .clone()
            .or(session_negative)
            .or(prof.negative_prompt.clone())
            .or_else(|| wf.info.defaults.negative_prompt.clone());
        let batch_count = overrides
            .batch_count
            .or(prof.batch_count)
            .unwrap_or(1)
            .clamp(1, 4);
        let comfy_url = self.config.comfyui.url.clone();
        self.kobo_prepare_warm_vram_for_workflow(&comfy_url, &wf.stem, cx);
        let warm_clean_cache = self.kobo_effective_clean_cache_flag(&comfy_url, &wf.stem);
        let eff_seed = overrides.seed.or_else(|| {
            (self.layout.kobo_mode && self.kobo.seed_locked)
                .then_some(self.kobo.locked_seed)
                .flatten()
        });
        let patch_opts = ComfyPatchOptions {
            prompt: final_prompt.clone(),
            negative_prompt: neg,
            seed: eff_seed,
            megapixels: overrides.megapixels.or(prof.megapixels.map(|v| v as f64)),
            aspect_ratio: overrides.aspect_ratio.clone().or(prof.aspect_ratio.clone()),
            max_mp: self.config.comfyui.max_mp as f64,
            steps: overrides.steps.or(prof.steps),
            cfg: overrides.cfg.or(prof.cfg.map(|v| v as f64)),
            sampler_name: overrides.sampler_name.clone().or(prof.sampler_name.clone()),
            scheduler: overrides.scheduler.clone().or(prof.scheduler.clone()),
            clean_cache: warm_clean_cache,
            valid_aspect_ratios: self.comfy.server_info.aspect_ratios.clone(),
            input_image_name: None,
            input_image_names: Vec::new(),
            mask_image_name: None,
            edit_resolution: None,
            denoise: None,
            scale_factor: None,
            inpaint_tight_mask: false,
        };
        if warm_clean_cache == Some(false) {
            self.kobo_mark_comfy_warm(comfy_url.clone(), wf.stem.clone(), cx);
        }
        let out_root = expand_tilde_path(&self.config.comfyui.output_dir);
        let thumb_px = self.config.comfyui.thumb_px;
        let auth_hdr = self.active_comfy_auth_header();
        let comfy_timeout = self
            .config
            .providers
            .active_comfy(&self.comfy.edit_id)
            .timeout_secs;
        let global_online = self.config.providers.global_online;

        let cancel = Arc::new(AtomicBool::new(false));
        self.comfy.cancel_flag = Some(cancel.clone());
        self.comfy.busy = true;
        self.comfy.started_at = Some(Instant::now());
        self.comfy.is_remote = !is_local_or_lan_url(&comfy_url);
        let init_stage = if was_auto_prepended {
            "uploading subject (auto-prepended {SUBJECT})".to_string()
        } else {
            "uploading subject image".to_string()
        };
        let init_prog = ComfyProgress {
            workflow: wf.stem.clone(),
            batch_index: 1,
            batch_total: batch_count,
            stage: init_stage,
            step: None,
            max_steps: None,
            elapsed_secs: 0,
        };
        self.status_text = SharedString::from(init_prog.format_status());
        self.comfy.progress = Some(init_prog);
        cx.notify();

        let (progress_tx, mut progress_rx) = mpsc::unbounded_channel::<ComfyProgress>();
        let wf_path = wf.path.clone();
        let wf_stem = wf.stem.clone();
        let rt = self.rt.clone();
        let cancel_check = cancel.clone();
        let source_paths_bg = source_paths.clone();
        let handle = rt.spawn(async move {
            let client = ComfyClient::with_auth_and_timeout(
                comfy_url,
                auth_hdr,
                global_online,
                comfy_timeout,
            )?;
            let mut uploaded_names = Vec::with_capacity(source_paths_bg.len());
            for src_p in &source_paths_bg {
                let up = client.upload_image(src_p).await?;
                uploaded_names.push(up);
            }
            let mut opts_with_imgs = patch_opts;
            opts_with_imgs.input_image_name = uploaded_names.first().cloned();
            opts_with_imgs.input_image_names = uploaded_names;
            client
                .run_batch(
                    &wf_path,
                    &wf_stem,
                    &opts_with_imgs,
                    batch_count,
                    &out_root,
                    &session_name,
                    thumb_px,
                    &cancel,
                    |prog| {
                        let _ = progress_tx.send(prog);
                    },
                )
                .await
        });

        let wf_label = wf.stem.clone();
        cx.spawn(async move |this, cx| {
            while let Some(prog) = progress_rx.recv().await {
                if this
                    .update(cx, |app, cx| {
                        app.status_text = SharedString::from(prog.format_status());
                        app.comfy.progress = Some(prog);
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
            let res = handle.await;
            let was_cancelled = cancel_check.load(Ordering::Relaxed);
            let _ = this.update(cx, |app, cx| {
                app.comfy.busy = false;
                app.comfy.cancel_flag = None;
                app.comfy.progress = None;
                app.comfy.started_at = None;
                app.comfy.is_remote = false;
                let is_active = app.active_session_id == session_id;
                let model_tag = format!("ComfyUI Pose ({wf_label})");
                match res {
                    Ok(Ok(images)) if !images.is_empty() => {
                        let count = images.len();
                        if let Some(first_out) = images.first() {
                            if is_active {
                                app.set_active_comfy_image(Some(first_out.path.clone()), cx);
                                if let Some(primary_pose_ref) = source_paths.first() {
                                    app.notify_kobo_stage_result_with_milestone(
                                        primary_pose_ref,
                                        first_out.path.clone(),
                                        Some(first_out.seed),
                                        MilestoneOp::Pose {
                                            prompt: final_prompt.clone(),
                                            workflow: Some(wf_label.clone()),
                                            seed: Some(first_out.seed),
                                            refs: source_paths
                                                .iter()
                                                .map(|p| p.to_string_lossy().to_string())
                                                .collect(),
                                            negative_prompt: None,
                                        },
                                        cx,
                                    );
                                }
                            } else {
                                let _ = app.store.update_session_active_comfy_image(
                                    &session_id,
                                    Some(&first_out.path.to_string_lossy()),
                                );
                            }
                        }
                        let md = format_rendered_images_markdown(&images, &final_prompt);
                        if let Ok(turn) = app.store.append_turn_with_kind(
                            &session_id,
                            "assistant",
                            &md,
                            "",
                            &model_tag,
                            TurnKind::ComfyRender,
                        ) && is_active
                        {
                            app.turns.push(turn);
                        }
                        if is_active {
                            app.refresh_predictive_sources();
                            app.sync_results_views(None, cx);
                            if app.results.autoscroll {
                                app.results.scroll.scroll_to_bottom();
                            }
                        }
                        if app.layout.collage_mode {
                            app.refresh_deck_items_async(cx);
                        }
                        let prep_note = if was_auto_prepended {
                            " • auto-prepended {SUBJECT}"
                        } else {
                            ""
                        };
                        app.status_text = SharedString::from(format!(
                            "Image Pose ({wf_label}): rendered {count} {} (subject pinned{prep_note})",
                            if count == 1 { "image" } else { "images" }
                        ));
                    }
                    Ok(Ok(_)) if was_cancelled => {
                        app.status_text = SharedString::from("Image Pose cancelled");
                    }
                    Ok(Ok(_)) => {
                        app.status_text = SharedString::from(format!(
                            "Image Pose ({wf_label}) returned no images"
                        ));
                    }
                    Ok(Err(err)) => {
                        let msg = format!("Image Pose ({wf_label}) failed: {err}");
                        if let Ok(turn) =
                            app.store
                                .append_turn(&session_id, "error", &msg, "", &model_tag)
                            && is_active
                        {
                            app.turns.push(turn);
                            app.sync_results_views(None, cx);
                        }
                        app.status_text = SharedString::from(msg);
                    }
                    Err(err) => {
                        app.status_text = SharedString::from(format!("Image Pose task failed: {err}"));
                    }
                }
                cx.notify();
                app.drain_comfy_queue(cx);
            });
        })
        .detach();
    }

    /// 1-click Image Upscale into the FIFO ComfyUI render queue (never touches Prompt draft).
    pub(crate) fn upscale_image_in_comfy(
        &mut self,
        source_path: PathBuf,
        workflow_override: Option<String>,
        scale_override: Option<f64>,
        cx: &mut Context<Self>,
    ) {
        self.overlays.image_context_menu = None;
        let session_id = self.active_session_id.clone();
        let session_name = self.active_session_name();
        let wf_req = workflow_override.or_else(|| self.active_comfy_upscale_workflow_stem());
        if self.comfy.busy || self.comfy.queue_paused {
            let qid = self.push_comfy_queue_job(QueuedComfyJob::UpscaleImage {
                session_id,
                session_name,
                source_path,
                workflow: wf_req,
                scale_factor: scale_override,
            });
            self.status_text = SharedString::from(format!(
                "Queued Image Upscale #{qid} ({} waiting)",
                self.comfy.queue.len()
            ));
            self.sync_results_views(None, cx);
            cx.notify();
            return;
        }
        self.begin_kobo_direct_job(&source_path);
        self.start_upscale_image_comfy_render(
            session_id,
            session_name,
            source_path,
            wf_req,
            scale_override,
            cx,
        );
    }

    fn start_upscale_image_comfy_render(
        &mut self,
        session_id: String,
        session_name: String,
        source_path: PathBuf,
        workflow_req: Option<String>,
        scale_override: Option<f64>,
        cx: &mut Context<Self>,
    ) {
        let live_url = self.comfy.url_input.read(cx).value().trim().to_string();
        if !live_url.is_empty() && live_url != self.config.comfyui.url {
            self.config.comfyui.url = live_url;
            self.persist_config();
        }
        let report_up_err = |this: &mut Self, err_msg: String, cx: &mut Context<Self>| {
            let is_active = this.active_session_id == session_id;
            if let Ok(turn) =
                this.store
                    .append_turn(&session_id, "error", &err_msg, "", "ComfyUI Upscale")
                && is_active
            {
                this.turns.push(turn);
                this.sync_results_views(None, cx);
            }
            this.status_text = SharedString::from(err_msg);
            cx.notify();
            this.drain_comfy_queue(cx);
        };
        if let Err(msg) = self.ensure_comfy_network_allowed() {
            report_up_err(self, msg, cx);
            return;
        }
        let Some(wf) = resolve_comfy_workflow_for_role(
            &self.comfy.workflows,
            WorkflowRole::Upscale,
            workflow_req.as_deref(),
        ) else {
            report_up_err(
                self,
                "No Image Upscale workflow found — add an Upscale workflow (e.g. seedvr2-upscale.json) in Alt+G → Image Upscale".to_string(),
                cx,
            );
            return;
        };
        let prof = self.config.comfyui.profile_for(&wf.stem);
        let scale_used = scale_override.or(prof.scale_factor.map(|v| v as f64));
        let comfy_url = self.config.comfyui.url.clone();
        self.kobo_prepare_warm_vram_for_workflow(&comfy_url, &wf.stem, cx);
        let warm_clean_cache = self.kobo_effective_clean_cache_flag(&comfy_url, &wf.stem);
        let patch_opts = ComfyPatchOptions {
            prompt: String::new(),
            negative_prompt: None,
            seed: None,
            megapixels: None,
            aspect_ratio: None,
            max_mp: self.config.comfyui.max_mp as f64,
            steps: prof.steps,
            cfg: prof.cfg.map(|v| v as f64),
            sampler_name: prof.sampler_name.clone(),
            scheduler: prof.scheduler.clone(),
            clean_cache: warm_clean_cache,
            valid_aspect_ratios: self.comfy.server_info.aspect_ratios.clone(),
            input_image_name: None,
            input_image_names: Vec::new(),
            mask_image_name: None,
            edit_resolution: None,
            denoise: None,
            scale_factor: scale_used,
            inpaint_tight_mask: false,
        };
        if warm_clean_cache == Some(false) {
            self.kobo_mark_comfy_warm(comfy_url.clone(), wf.stem.clone(), cx);
        }
        let out_root = expand_tilde_path(&self.config.comfyui.output_dir);
        let thumb_px = self.config.comfyui.thumb_px;
        let auth_hdr = self.active_comfy_auth_header();
        let comfy_timeout = self
            .config
            .providers
            .active_comfy(&self.comfy.edit_id)
            .timeout_secs;
        let global_online = self.config.providers.global_online;

        let cancel = Arc::new(AtomicBool::new(false));
        self.comfy.cancel_flag = Some(cancel.clone());
        self.comfy.busy = true;
        self.comfy.started_at = Some(Instant::now());
        self.comfy.is_remote = !is_local_or_lan_url(&comfy_url);
        let init_prog = ComfyProgress {
            workflow: wf.stem.clone(),
            batch_index: 1,
            batch_total: 1,
            stage: "uploading image".to_string(),
            step: None,
            max_steps: None,
            elapsed_secs: 0,
        };
        self.status_text = SharedString::from(init_prog.format_status());
        self.comfy.progress = Some(init_prog);
        cx.notify();

        let (progress_tx, mut progress_rx) = mpsc::unbounded_channel::<ComfyProgress>();
        let wf_path = wf.path.clone();
        let wf_stem = wf.stem.clone();
        let src_bg = source_path.clone();
        let rt = self.rt.clone();
        let cancel_check = cancel.clone();
        let handle = rt.spawn(async move {
            let client = ComfyClient::with_auth_and_timeout(
                comfy_url,
                auth_hdr,
                global_online,
                comfy_timeout,
            )?;
            let uploaded_name = client.upload_image(&src_bg).await?;
            let mut opts_with_img = patch_opts;
            opts_with_img.input_image_name = Some(uploaded_name);
            client
                .run_batch(
                    &wf_path,
                    &wf_stem,
                    &opts_with_img,
                    1,
                    &out_root,
                    &session_name,
                    thumb_px,
                    &cancel,
                    |prog| {
                        let _ = progress_tx.send(prog);
                    },
                )
                .await
        });

        let wf_label = wf.stem.clone();
        let src_name = source_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("image")
            .to_string();
        cx.spawn(async move |this, cx| {
            while let Some(prog) = progress_rx.recv().await {
                if this
                    .update(cx, |app, cx| {
                        app.status_text = SharedString::from(prog.format_status());
                        app.comfy.progress = Some(prog);
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
            let res = handle.await;
            let was_cancelled = cancel_check.load(Ordering::Relaxed);
            let _ = this.update(cx, |app, cx| {
                app.comfy.busy = false;
                app.comfy.cancel_flag = None;
                app.comfy.progress = None;
                app.comfy.started_at = None;
                app.comfy.is_remote = false;
                let is_active = app.active_session_id == session_id;
                let model_tag = format!("ComfyUI Upscale ({wf_label})");
                match res {
                    Ok(Ok(images)) if !images.is_empty() => {
                        if let Some(first_out) = images.first() {
                            if is_active {
                                app.set_active_comfy_image(Some(first_out.path.clone()), cx);
                                app.notify_kobo_stage_result_with_milestone(
                                    &source_path,
                                    first_out.path.clone(),
                                    None,
                                    MilestoneOp::Upscale {
                                        workflow: Some(wf_label.clone()),
                                        scale_factor: scale_used,
                                    },
                                    cx,
                                );
                            } else {
                                let _ = app.store.update_session_active_comfy_image(
                                    &session_id,
                                    Some(&first_out.path.to_string_lossy()),
                                );
                            }
                        }
                        let caption = format!("Upscaled {src_name}");
                        let md = format_rendered_images_markdown(&images, &caption);
                        if let Ok(turn) = app.store.append_turn_with_kind(
                            &session_id,
                            "assistant",
                            &md,
                            "",
                            &model_tag,
                            TurnKind::ComfyRender,
                        ) && is_active
                        {
                            app.turns.push(turn);
                        }
                        if is_active {
                            app.refresh_predictive_sources();
                            app.sync_results_views(None, cx);
                            if app.results.autoscroll {
                                app.results.scroll.scroll_to_bottom();
                            }
                        }
                        if app.layout.collage_mode {
                            app.refresh_deck_items_async(cx);
                        }
                        app.status_text = SharedString::from(format!(
                            "Image Upscale ({wf_label}): upscaled {src_name}"
                        ));
                    }
                    Ok(Ok(_)) => {
                        app.status_text = SharedString::from(if was_cancelled {
                            "Image Upscale cancelled"
                        } else {
                            "Image Upscale produced no output images"
                        });
                    }
                    Ok(Err(err)) => {
                        let msg = format!("Image Upscale ({wf_label}) error: {err}");
                        if let Ok(turn) = app.store.append_turn(
                            &session_id,
                            "error",
                            &msg,
                            "",
                            &model_tag,
                        ) && is_active
                        {
                            app.turns.push(turn);
                            app.sync_results_views(None, cx);
                        }
                        app.status_text = SharedString::from(msg);
                    }
                    Err(join_err) => {
                        let msg = format!("Image Upscale ({wf_label}) task failed: {join_err}");
                        if let Ok(turn) = app.store.append_turn(
                            &session_id,
                            "error",
                            &msg,
                            "",
                            &model_tag,
                        ) && is_active
                        {
                            app.turns.push(turn);
                            app.sync_results_views(None, cx);
                        }
                        app.status_text = SharedString::from(msg);
                    }
                }
                cx.notify();
                app.drain_comfy_queue(cx);
            });
        })
        .detach();
    }

    /// Installs any missing bundled sample ComfyUI workflow templates without overwriting user files.
    pub(crate) fn install_sample_comfy_workflows_action(&mut self, cx: &mut Context<Self>) {
        let dir_res = self
            .comfy
            .workflows_dir
            .clone()
            .ok_or_else(|| anyhow::anyhow!("missing dir"))
            .or_else(|_| default_comfy_workflows_dir());
        match dir_res.and_then(|d| {
            let n = install_sample_comfy_workflows(&d)?;
            Ok((d, n))
        }) {
            Ok((dir, n)) => {
                self.comfy.workflows_dir = Some(dir.clone());
                self.reload_comfy_workflows(cx);
                self.status_text = SharedString::from(if n > 0 {
                    format!(
                        "Installed {n} sample ComfyUI workflow template{} in {}",
                        if n == 1 { "" } else { "s" },
                        dir.display()
                    )
                } else {
                    "All bundled sample ComfyUI workflow templates are already installed".to_string()
                });
                cx.notify();
            }
            Err(e) => {
                self.status_text =
                    SharedString::from(format!("Failed to install sample workflows: {e}"));
                cx.notify();
            }
        }
    }

    /// Cached transparency detection for an image path (avoids disk IO inside `render()`).
    pub(crate) fn image_has_alpha_cached(&mut self, path: &std::path::Path) -> bool {
        if let Some(&cached) = self.deck.alpha_cache.get(path) {
            return cached;
        }
        let has = image_has_meaningful_alpha(path);
        self.deck.alpha_cache.insert(path.to_path_buf(), has);
        has
    }

    /// Queues or starts a ComfyUI Inpaint or Outpaint render (using `WorkflowRole::Inpaint`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn inpaint_image_in_comfy(
        &mut self,
        source_path: PathBuf,
        mask_path: PathBuf,
        prompt_text: String,
        workflow_override: Option<String>,
        is_outpaint: bool,
        orig_source_path: PathBuf,
        stitch_plan: Option<InpaintStitchPlan>,
        cleanup_temp_files: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let session_id = self.active_session_id.clone();
        let session_name = self.active_session_name();
        let prompt_trimmed = prompt_text.trim().to_string();
        // Always honor the user's explicit workflow selection first; route Outpaint strictly to
        // Outpaint workflows (`sdxl-fooocus-inpaint`) and Masked Inpaint to Masked Inpaint
        // (`qwen-edit-*` or `sdxl-fooocus-inpaint`).
        let wf_req = workflow_override
            .or_else(|| {
                if is_outpaint {
                    self.active_comfy_outpaint_workflow_stem()
                } else {
                    self.active_comfy_inpaint_workflow_stem()
                }
            })
            .or_else(|| {
                let pool = if is_outpaint {
                    workflows_for_outpaint(&self.comfy.workflows)
                } else {
                    workflows_for_masked_inpaint(&self.comfy.workflows)
                };
                resolve_comfy_workflow_for_role(&pool, WorkflowRole::Inpaint, None)
                    .or_else(|| pool.into_iter().next())
                    .map(|w| w.stem)
            });
        let wf_is_remove = wf_req.as_deref().is_some_and(|stem| {
            self.comfy
                .workflows
                .iter()
                .find(|w| w.stem.eq_ignore_ascii_case(stem))
                .is_some_and(jinrai_core::comfy::is_object_removal_workflow)
        });
        // Preserve dedicated removal workflow's anti-object negative prompt instead of overriding
        // with any unrelated chat-level negative prompt.
        let session_negative = if wf_is_remove {
            None
        } else {
            self.comfy.active_negative.clone()
        };
        let effective_prompt = if prompt_trimmed.is_empty() {
            if wf_is_remove {
                String::new()
            } else {
                "natural continuation matching surrounding lighting, colors, perspective, and photographic detail"
                    .to_string()
            }
        } else {
            prompt_trimmed
        };
        if self.comfy.busy || self.comfy.queue_paused {
            let qid = self.push_comfy_queue_job(QueuedComfyJob::InpaintImage {
                session_id,
                session_name,
                source_path,
                mask_path,
                prompt_text: effective_prompt,
                workflow: wf_req,
                is_outpaint,
                orig_source_path,
                stitch_plan,
                cleanup_temp_files,
                session_negative,
            });
            self.status_text = SharedString::from(format!(
                "Queued Image {} #{qid} ({} waiting)",
                if is_outpaint { "Outpaint" } else { "Inpaint" },
                self.comfy.queue.len()
            ));
            self.sync_results_views(None, cx);
            cx.notify();
            return;
        }
        self.begin_kobo_direct_job(&orig_source_path);
        self.start_inpaint_image_comfy_render(
            session_id,
            session_name,
            source_path,
            mask_path,
            effective_prompt,
            wf_req,
            is_outpaint,
            orig_source_path,
            stitch_plan,
            cleanup_temp_files,
            session_negative,
            cx,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn start_inpaint_image_comfy_render(
        &mut self,
        session_id: String,
        session_name: String,
        source_path: PathBuf,
        mask_path: PathBuf,
        prompt_text: String,
        workflow_req: Option<String>,
        is_outpaint: bool,
        orig_source_path: PathBuf,
        mut stitch_plan: Option<InpaintStitchPlan>,
        cleanup_temp_files: Vec<PathBuf>,
        session_negative: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let live_url = self.comfy.url_input.read(cx).value().trim().to_string();
        if !live_url.is_empty() && live_url != self.config.comfyui.url {
            self.config.comfyui.url = live_url;
            self.persist_config();
        }
        let op_name = if is_outpaint { "Outpaint" } else { "Inpaint" };
        let report_err = |this: &mut Self, err_msg: String, cx: &mut Context<Self>| {
            for tmp in &cleanup_temp_files {
                let _ = std::fs::remove_file(tmp);
            }
            let is_active = this.active_session_id == session_id;
            if let Ok(turn) = this.store.append_turn(
                &session_id,
                "error",
                &err_msg,
                "",
                &format!("ComfyUI {op_name}"),
            ) && is_active
            {
                this.turns.push(turn);
                this.sync_results_views(None, cx);
            }
            this.status_text = SharedString::from(err_msg);
            cx.notify();
            this.drain_comfy_queue(cx);
        };
        if let Err(msg) = self.ensure_comfy_network_allowed() {
            report_err(self, msg, cx);
            return;
        }
        let resolved_wf = if is_outpaint {
            let out_wfs = workflows_for_outpaint(&self.comfy.workflows);
            resolve_comfy_workflow_for_role(&out_wfs, WorkflowRole::Inpaint, workflow_req.as_deref())
        } else {
            let masked_wfs = workflows_for_masked_inpaint(&self.comfy.workflows);
            let erase_wfs = workflows_for_erase(&self.comfy.workflows);
            workflow_req
                .as_deref()
                .and_then(|req| {
                    masked_wfs
                        .iter()
                        .chain(erase_wfs.iter())
                        .find(|w| w.stem.eq_ignore_ascii_case(req))
                        .cloned()
                })
                .or_else(|| {
                    resolve_comfy_workflow_for_role(
                        &masked_wfs,
                        WorkflowRole::Inpaint,
                        workflow_req.as_deref(),
                    )
                })
                .or_else(|| masked_wfs.into_iter().next())
        };
        let Some(wf) = resolved_wf else {
            report_err(
                self,
                "No Image Inpaint workflow found — install sample templates or add an Inpaint workflow (e.g. sdxl-fooocus-inpaint.json or qwen-edit-quality.json) in Alt+G → Inpaint".to_string(),
                cx,
            );
            return;
        };
        let is_masked_qwen = !is_outpaint && wf.info.qwen_edit_encoder_id.is_some();
        let is_tight_sdxl_inpaint = !is_outpaint
            && wf.info.role == WorkflowRole::Inpaint
            && wf.info.qwen_edit_encoder_id.is_none()
            && !jinrai_core::comfy::is_object_removal_workflow(&wf);
        if is_masked_qwen
            && let Some(InpaintStitchPlan::Crop { harmonize_seam, .. }) = &mut stitch_plan
        {
            *harmonize_seam = true;
        }
        let op_name = if is_outpaint {
            "Outpaint"
        } else if jinrai_core::comfy::is_object_removal_workflow(&wf) {
            "Erase"
        } else {
            "Inpaint"
        };
        let prof = self.config.comfyui.profile_for(&wf.stem);
        let neg = if is_masked_qwen {
            None
        } else {
            session_negative
                .or(prof.negative_prompt.clone())
                .or_else(|| wf.info.defaults.negative_prompt.clone())
        };
        let comfy_url = self.config.comfyui.url.clone();
        self.kobo_prepare_warm_vram_for_workflow(&comfy_url, &wf.stem, cx);
        let warm_clean_cache = self.kobo_effective_clean_cache_flag(&comfy_url, &wf.stem);
        let pinned_seed = self.kobo.next_dispatch_seed.take().or_else(|| {
            (self.layout.kobo_mode && self.kobo.seed_locked)
                .then_some(self.kobo.locked_seed)
                .flatten()
        });
        // Match TextEncodeQwenImage21's reference conditioning resolution strictly to sqrt(W * H)
        // of the uploaded crop (TextEncodeQwenImage21 uses resolution as an area square-root target,
        // NOT long edge!) so non-square crops like 944x768 generate at exact 1:1 native scale.
        let masked_qwen_res = if is_masked_qwen {
            let crop_area_root = image::image_dimensions(&source_path)
                .map(|(w, h)| ((w as f64) * (h as f64)).sqrt())
                .unwrap_or(512.0);
            let snapped = (((crop_area_root / 16.0).round() as u32) * 16).clamp(512, 1408);
            Some(snapped)
        } else {
            prof.edit_resolution
        };
        let effective_denoise = if is_masked_qwen && wf.info.mask_image_id.is_some() {
            // Native empty-latent `qwen-inpaint-turbo` always samples at full denoise = 1.0
            None
        } else {
            prof.denoise.map(|v| v as f64)
        };
        let patch_opts = ComfyPatchOptions {
            prompt: prompt_text.clone(),
            negative_prompt: neg,
            seed: pinned_seed,
            megapixels: None,
            aspect_ratio: None,
            max_mp: self.config.comfyui.max_mp as f64,
            steps: prof.steps,
            cfg: prof.cfg.map(|v| v as f64),
            sampler_name: prof.sampler_name.clone(),
            scheduler: prof.scheduler.clone(),
            clean_cache: warm_clean_cache,
            valid_aspect_ratios: self.comfy.server_info.aspect_ratios.clone(),
            input_image_name: None,
            input_image_names: Vec::new(),
            mask_image_name: None,
            edit_resolution: masked_qwen_res,
            denoise: effective_denoise,
            scale_factor: None,
            inpaint_tight_mask: is_tight_sdxl_inpaint || is_masked_qwen,
        };
        let out_root = expand_tilde_path(&self.config.comfyui.output_dir);
        let thumb_px = self.config.comfyui.thumb_px;
        let auth_hdr = self.active_comfy_auth_header();
        let comfy_timeout = self
            .config
            .providers
            .active_comfy(&self.comfy.edit_id)
            .timeout_secs;
        let global_online = self.config.providers.global_online;

        let cancel = Arc::new(AtomicBool::new(false));
        self.comfy.cancel_flag = Some(cancel.clone());
        self.comfy.busy = true;
        self.comfy.started_at = Some(Instant::now());
        self.comfy.is_remote = !is_local_or_lan_url(&comfy_url);
        let init_prog = ComfyProgress {
            workflow: wf.stem.clone(),
            batch_index: 1,
            batch_total: 1,
            stage: "uploading image & mask".to_string(),
            step: None,
            max_steps: None,
            elapsed_secs: 0,
        };
        self.status_text = SharedString::from(init_prog.format_status());
        self.comfy.progress = Some(init_prog);
        cx.notify();

        let (progress_tx, mut progress_rx) = mpsc::unbounded_channel::<ComfyProgress>();
        let wf_path = wf.path.clone();
        let wf_stem = wf.stem.clone();
        let src_bg = source_path.clone();
        let mask_bg = mask_path.clone();
        let rt = self.rt.clone();
        let cancel_check = cancel.clone();
        let handle = rt.spawn(async move {
            let client = ComfyClient::with_auth_and_timeout(
                comfy_url,
                auth_hdr,
                global_online,
                comfy_timeout,
            )?;
            let uploaded_img = client.upload_image(&src_bg).await?;
            let uploaded_mask = client.upload_image(&mask_bg).await?;
            let mut opts_with_img = patch_opts;
            opts_with_img.input_image_name = Some(uploaded_img);
            opts_with_img.mask_image_name = Some(uploaded_mask);
            let mut images = client
                .run_batch(
                    &wf_path,
                    &wf_stem,
                    &opts_with_img,
                    1,
                    &out_root,
                    &session_name,
                    thumb_px,
                    &cancel,
                    |prog| {
                        let _ = progress_tx.send(prog);
                    },
                )
                .await?;
            if let Some(ref plan) = stitch_plan {
                let thumbs_dir = jinrai_core::thumbs::default_thumbs_cache_dir().ok();
                let clamped_thumb = thumb_px.clamp(128, 1024);
                for img in &mut images {
                    if let Ok((sw, sh)) = apply_inpaint_stitch_plan(plan, &img.path) {
                        img.width = sw;
                        img.height = sh;
                        if img.thumb_path != img.path {
                            let _ = std::fs::remove_file(&img.thumb_path);
                        }
                        if let Some(ref tdir) = thumbs_dir
                            && let Ok(new_thumb) =
                                jinrai_core::thumbs::ensure_thumbnail(&img.path, tdir, clamped_thumb)
                        {
                            img.thumb_path = new_thumb;
                        }
                    }
                }
            }
            Ok::<_, anyhow::Error>(images)
        });

        let wf_label = wf.stem.clone();
        let warm_url_done = self.config.comfyui.url.clone();
        let kept_warm = warm_clean_cache == Some(false);
        let seam_mask_src = if !is_outpaint && cleanup_temp_files.len() >= 3 {
            Some(cleanup_temp_files[2].clone())
        } else {
            Some(mask_path.clone())
        };
        cx.spawn(async move |this, cx| {
            while let Some(prog) = progress_rx.recv().await {
                if this
                    .update(cx, |app, cx| {
                        app.status_text = SharedString::from(prog.format_status());
                        app.comfy.progress = Some(prog);
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
            let res = handle.await;
            let was_cancelled = cancel_check.load(Ordering::Relaxed);
            // Persist a copy of the full-res Inpaint/Outpaint mask for Kōbō's <20ms local
            // Blend Seam harmonizer before deleting temporary upload files!
            let saved_seam_mask: Option<PathBuf> = if matches!(&res, Ok(Ok(imgs)) if !imgs.is_empty())
                && let Some(src_m) = seam_mask_src.as_ref()
                && src_m.is_file()
            {
                let seam_dir = std::env::temp_dir().join("jinrai-kobo-seam-masks");
                let _ = std::fs::create_dir_all(&seam_dir);
                // Keep seam-mask cache bounded to last 4 files.
                if let Ok(rd) = std::fs::read_dir(&seam_dir) {
                    let mut entries: Vec<_> = rd
                        .flatten()
                        .filter_map(|e| {
                            let mt = e.metadata().ok()?.modified().ok()?;
                            Some((e.path(), mt))
                        })
                        .collect();
                    entries.sort_by_key(|(_, mt)| *mt);
                    while entries.len() > 4 {
                        if let Some((old_p, _)) = entries.first() {
                            let _ = std::fs::remove_file(old_p);
                        }
                        entries.remove(0);
                    }
                }
                let nonce = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0);
                let dst_m = seam_dir.join(format!("seam-mask-{nonce}.png"));
                std::fs::copy(src_m, &dst_m).ok().map(|_| dst_m)
            } else {
                None
            };
            for tmp in &cleanup_temp_files {
                let _ = std::fs::remove_file(tmp);
            }
            let _ = this.update(cx, |app, cx| {
                app.comfy.busy = false;
                app.comfy.cancel_flag = None;
                app.comfy.progress = None;
                app.comfy.started_at = None;
                app.comfy.is_remote = false;
                let is_active = app.active_session_id == session_id;
                let model_tag = format!("ComfyUI {op_name} ({wf_label})");
                match res {
                    Ok(Ok(images)) if !images.is_empty() => {
                        if kept_warm {
                            app.kobo_mark_comfy_warm(warm_url_done.clone(), wf_label.clone(), cx);
                        }
                        if let Some(first_out) = images.first() {
                            if app.kobo.seed_locked && app.kobo.locked_seed.is_none() {
                                app.kobo.locked_seed = Some(first_out.seed);
                            }
                            if let Some(sm) = saved_seam_mask.clone() {
                                app.kobo.last_inpaint_seam_mask = Some((first_out.path.clone(), sm));
                            }
                            if is_active {
                                app.set_active_comfy_image(Some(first_out.path.clone()), cx);
                                let fallback_op = if is_outpaint {
                                    MilestoneOp::Outpaint {
                                        prompt: prompt_text.clone(),
                                        workflow: Some(wf_label.clone()),
                                        seed: Some(first_out.seed),
                                        pad: OutpaintPadding::default(),
                                        negative_prompt: None,
                                    }
                                } else {
                                    MilestoneOp::Inpaint {
                                        prompt: prompt_text.clone(),
                                        workflow: Some(wf_label.clone()),
                                        seed: Some(first_out.seed),
                                        strokes: Vec::new(),
                                        invert: false,
                                        negative_prompt: None,
                                    }
                                };
                                app.notify_kobo_stage_result_with_milestone(
                                    &orig_source_path,
                                    first_out.path.clone(),
                                    Some(first_out.seed),
                                    fallback_op,
                                    cx,
                                );
                            } else {
                                let _ = app.store.update_session_active_comfy_image(
                                    &session_id,
                                    Some(&first_out.path.to_string_lossy()),
                                );
                            }
                        }
                        let md = format_rendered_images_markdown(&images, &prompt_text);
                        if let Ok(turn) = app.store.append_turn_with_kind(
                            &session_id,
                            "assistant",
                            &md,
                            "",
                            &model_tag,
                            TurnKind::ComfyRender,
                        ) && is_active
                        {
                            app.turns.push(turn);
                        }
                        if is_active {
                            app.refresh_predictive_sources();
                            app.sync_results_views(None, cx);
                            if app.results.autoscroll {
                                app.results.scroll.scroll_to_bottom();
                            }
                        }
                        if app.layout.collage_mode {
                            app.refresh_deck_items_async(cx);
                        }
                        app.status_text = SharedString::from(format!(
                            "Kōbō {op_name} ({wf_label}) complete — hold Space or click Before/After to compare"
                        ));
                    }
                    Ok(Ok(_)) => {
                        app.status_text = SharedString::from(if was_cancelled {
                            format!("Image {op_name} cancelled")
                        } else {
                            format!("Image {op_name} produced no output images")
                        });
                    }
                    Ok(Err(err)) => {
                        clear_comfy_upload_cache();
                        let msg = format!("Image {op_name} ({wf_label}) error: {err}");
                        if let Ok(turn) = app.store.append_turn(
                            &session_id,
                            "error",
                            &msg,
                            "",
                            &model_tag,
                        ) && is_active
                        {
                            app.turns.push(turn);
                            app.sync_results_views(None, cx);
                        }
                        app.status_text = SharedString::from(msg);
                    }
                    Err(join_err) => {
                        let msg = format!("Image {op_name} ({wf_label}) task failed: {join_err}");
                        if let Ok(turn) = app.store.append_turn(
                            &session_id,
                            "error",
                            &msg,
                            "",
                            &model_tag,
                        ) && is_active
                        {
                            app.turns.push(turn);
                            app.sync_results_views(None, cx);
                        }
                        app.status_text = SharedString::from(msg);
                    }
                }
                cx.notify();
                app.drain_comfy_queue(cx);
            });
        })
        .detach();
    }

    /// 1-click Background Removal / Transparent RGBA PNG Cutout (`WorkflowRole::Cutout`).
    pub(crate) fn cutout_image_in_comfy(
        &mut self,
        source_path: PathBuf,
        workflow_override: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.cutout_region_in_comfy(
            source_path.clone(),
            source_path,
            workflow_override,
            None,
            Vec::new(),
            cx,
        );
    }

    /// Region or Full-Frame BiRefNet Cutout (`WorkflowRole::Cutout`), supporting optional
    /// post-render trimmed or full-frame transparent placement (`CutoutPlacementPlan`).
    pub(crate) fn cutout_region_in_comfy(
        &mut self,
        source_path: PathBuf,
        orig_source_path: PathBuf,
        workflow_override: Option<String>,
        placement: Option<CutoutPlacementPlan>,
        cleanup_temp_files: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        self.overlays.image_context_menu = None;
        let session_id = self.active_session_id.clone();
        let session_name = self.active_session_name();
        let wf_req = workflow_override.or_else(|| self.active_comfy_cutout_workflow_stem());
        if self.comfy.busy || self.comfy.queue_paused {
            let qid = self.push_comfy_queue_job(QueuedComfyJob::CutoutImage {
                session_id,
                session_name,
                source_path,
                orig_source_path,
                workflow: wf_req,
                placement,
                cleanup_temp_files,
            });
            self.status_text = SharedString::from(format!(
                "Queued Image Cutout #{qid} ({} waiting)",
                self.comfy.queue.len()
            ));
            self.sync_results_views(None, cx);
            cx.notify();
            return;
        }
        self.begin_kobo_direct_job(&orig_source_path);
        self.start_cutout_image_comfy_render(
            session_id,
            session_name,
            source_path,
            orig_source_path,
            wf_req,
            placement,
            cleanup_temp_files,
            cx,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn start_cutout_image_comfy_render(
        &mut self,
        session_id: String,
        session_name: String,
        source_path: PathBuf,
        orig_source_path: PathBuf,
        workflow_req: Option<String>,
        placement: Option<CutoutPlacementPlan>,
        cleanup_temp_files: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let live_url = self.comfy.url_input.read(cx).value().trim().to_string();
        if !live_url.is_empty() && live_url != self.config.comfyui.url {
            self.config.comfyui.url = live_url;
            self.persist_config();
        }
        let report_cut_err = |this: &mut Self, err_msg: String, cx: &mut Context<Self>| {
            for tmp in &cleanup_temp_files {
                let _ = std::fs::remove_file(tmp);
            }
            let is_active = this.active_session_id == session_id;
            if let Ok(turn) =
                this.store
                    .append_turn(&session_id, "error", &err_msg, "", "ComfyUI Cutout")
                && is_active
            {
                this.turns.push(turn);
                this.sync_results_views(None, cx);
            }
            this.status_text = SharedString::from(err_msg);
            cx.notify();
            this.drain_comfy_queue(cx);
        };
        if let Err(msg) = self.ensure_comfy_network_allowed() {
            report_cut_err(self, msg, cx);
            return;
        }
        let Some(wf) = resolve_comfy_workflow_for_role(
            &self.comfy.workflows,
            WorkflowRole::Cutout,
            workflow_req.as_deref(),
        ) else {
            report_cut_err(
                self,
                "No Image Cutout workflow found — install sample templates or add a Cutout workflow (e.g. birefnet-cutout.json) in Alt+G → Cutout".to_string(),
                cx,
            );
            return;
        };
        let comfy_url = self.config.comfyui.url.clone();
        self.kobo_prepare_warm_vram_for_workflow(&comfy_url, &wf.stem, cx);
        let warm_clean_cache = self.kobo_effective_clean_cache_flag(&comfy_url, &wf.stem);
        let patch_opts = ComfyPatchOptions {
            max_mp: self.config.comfyui.max_mp as f64,
            clean_cache: warm_clean_cache,
            valid_aspect_ratios: self.comfy.server_info.aspect_ratios.clone(),
            ..ComfyPatchOptions::default()
        };
        if warm_clean_cache == Some(false) {
            self.kobo_mark_comfy_warm(comfy_url.clone(), wf.stem.clone(), cx);
        }
        let out_root = expand_tilde_path(&self.config.comfyui.output_dir);
        let thumb_px = self.config.comfyui.thumb_px;
        let auth_hdr = self.active_comfy_auth_header();
        let comfy_timeout = self
            .config
            .providers
            .active_comfy(&self.comfy.edit_id)
            .timeout_secs;
        let global_online = self.config.providers.global_online;

        let cancel = Arc::new(AtomicBool::new(false));
        self.comfy.cancel_flag = Some(cancel.clone());
        self.comfy.busy = true;
        self.comfy.started_at = Some(Instant::now());
        self.comfy.is_remote = !is_local_or_lan_url(&comfy_url);
        let init_prog = ComfyProgress {
            workflow: wf.stem.clone(),
            batch_index: 1,
            batch_total: 1,
            stage: if placement.is_some() {
                "cutting out selected subject".to_string()
            } else {
                "removing background".to_string()
            },
            step: None,
            max_steps: None,
            elapsed_secs: 0,
        };
        self.status_text = SharedString::from(init_prog.format_status());
        self.comfy.progress = Some(init_prog);
        cx.notify();

        let (progress_tx, mut progress_rx) = mpsc::unbounded_channel::<ComfyProgress>();
        let wf_path = wf.path.clone();
        let wf_stem = wf.stem.clone();
        let src_bg = source_path.clone();
        let src_name = orig_source_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("image")
            .to_string();
        let rt = self.rt.clone();
        let cancel_check = cancel.clone();
        let handle = rt.spawn(async move {
            let client = ComfyClient::with_auth_and_timeout(
                comfy_url,
                auth_hdr,
                global_online,
                comfy_timeout,
            )?;
            let uploaded_name = client.upload_image(&src_bg).await?;
            let mut opts_with_img = patch_opts;
            opts_with_img.input_image_name = Some(uploaded_name);
            let mut images = client
                .run_batch(
                    &wf_path,
                    &wf_stem,
                    &opts_with_img,
                    1,
                    &out_root,
                    &session_name,
                    thumb_px,
                    &cancel,
                    |prog| {
                        let _ = progress_tx.send(prog);
                    },
                )
                .await?;
            if let Some(plan) = placement {
                let thumbs_dir = jinrai_core::thumbs::default_thumbs_cache_dir().ok();
                let clamped_thumb = thumb_px.clamp(128, 1024);
                for img in &mut images {
                    if let Ok((sw, sh)) = apply_cutout_placement_plan(plan, &img.path) {
                        img.width = sw;
                        img.height = sh;
                        if img.thumb_path != img.path {
                            let _ = std::fs::remove_file(&img.thumb_path);
                        }
                        if let Some(ref tdir) = thumbs_dir
                            && let Ok(new_thumb) =
                                jinrai_core::thumbs::ensure_thumbnail(&img.path, tdir, clamped_thumb)
                        {
                            img.thumb_path = new_thumb;
                        }
                    }
                }
            }
            Ok::<_, anyhow::Error>(images)
        });

        let wf_label = wf.stem.clone();
        cx.spawn(async move |this, cx| {
            while let Some(prog) = progress_rx.recv().await {
                if this
                    .update(cx, |app, cx| {
                        app.status_text = SharedString::from(prog.format_status());
                        app.comfy.progress = Some(prog);
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
            let res = handle.await;
            let was_cancelled = cancel_check.load(Ordering::Relaxed);
            for tmp in &cleanup_temp_files {
                let _ = std::fs::remove_file(tmp);
            }
            let _ = this.update(cx, |app, cx| {
                app.comfy.busy = false;
                app.comfy.cancel_flag = None;
                app.comfy.progress = None;
                app.comfy.started_at = None;
                app.comfy.is_remote = false;
                let is_active = app.active_session_id == session_id;
                let model_tag = format!("ComfyUI Cutout ({wf_label})");
                match res {
                    Ok(Ok(images)) if !images.is_empty() => {
                        if let Some(first_out) = images.first() {
                            app.deck.alpha_cache.insert(first_out.path.clone(), true);
                            if is_active {
                                app.set_active_comfy_image(Some(first_out.path.clone()), cx);
                                let cut_op = MilestoneOp::Cutout {
                                    workflow: Some(wf_label.clone()),
                                    region: placement.map(|p| CropRectPx {
                                        x: p.crop_x,
                                        y: p.crop_y,
                                        width: p.crop_w,
                                        height: p.crop_h,
                                    }),
                                    full_frame: placement
                                        .is_some_and(|p| p.mode == CutoutOutputMode::FullFrame),
                                };
                                app.notify_kobo_stage_result_with_milestone(
                                    &orig_source_path,
                                    first_out.path.clone(),
                                    None,
                                    cut_op,
                                    cx,
                                );
                            } else {
                                let _ = app.store.update_session_active_comfy_image(
                                    &session_id,
                                    Some(&first_out.path.to_string_lossy()),
                                );
                            }
                        }
                        let caption = format!("Cutout {src_name} (RGBA PNG)");
                        let md = format_rendered_images_markdown(&images, &caption);
                        if let Ok(turn) = app.store.append_turn_with_kind(
                            &session_id,
                            "assistant",
                            &md,
                            "",
                            &model_tag,
                            TurnKind::ComfyRender,
                        ) && is_active
                        {
                            app.turns.push(turn);
                        }
                        if is_active {
                            app.refresh_predictive_sources();
                            app.sync_results_views(None, cx);
                            if app.results.autoscroll {
                                app.results.scroll.scroll_to_bottom();
                            }
                        }
                        if app.layout.collage_mode {
                            app.refresh_deck_items_async(cx);
                        }
                        app.status_text = SharedString::from(format!(
                            "Kōbō Cutout ({wf_label}): saved transparent RGBA PNG for {src_name}"
                        ));
                    }
                    Ok(Ok(_)) => {
                        app.status_text = SharedString::from(if was_cancelled {
                            "Image Cutout cancelled"
                        } else {
                            "Image Cutout produced no output images"
                        });
                    }
                    Ok(Err(err)) => {
                        let msg = format!("Image Cutout ({wf_label}) error: {err}");
                        if let Ok(turn) = app.store.append_turn(
                            &session_id,
                            "error",
                            &msg,
                            "",
                            &model_tag,
                        ) && is_active
                        {
                            app.turns.push(turn);
                            app.sync_results_views(None, cx);
                        }
                        app.status_text = SharedString::from(msg);
                    }
                    Err(join_err) => {
                        let msg = format!("Image Cutout ({wf_label}) task failed: {join_err}");
                        if let Ok(turn) = app.store.append_turn(
                            &session_id,
                            "error",
                            &msg,
                            "",
                            &model_tag,
                        ) && is_active
                        {
                            app.turns.push(turn);
                            app.sync_results_views(None, cx);
                        }
                        app.status_text = SharedString::from(msg);
                    }
                }
                cx.notify();
                app.drain_comfy_queue(cx);
            });
        })
        .detach();
    }

    pub(crate) fn render_prompt_cards_in_comfy(
        &mut self,
        cards: Vec<ParsedPromptCard>,
        explicit_overrides: RenderOverrides,
        in_place_user_turn_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let valid_cards: Vec<ParsedPromptCard> = cards
            .into_iter()
            .filter(|c| !c.prompt.trim().is_empty())
            .collect();
        if valid_cards.is_empty() {
            return;
        }
        if valid_cards.len() == 1 {
            let card = valid_cards.into_iter().next().unwrap();
            let merged = explicit_overrides.merge_over(&card.overrides);
            self.render_in_comfy(card.prompt, merged, in_place_user_turn_id, cx);
            return;
        }
        if self.comfy.busy {
            let count = valid_cards.len();
            self.push_comfy_queue_job(QueuedComfyJob::PromptCards {
                session_id: self.active_session_id.clone(),
                session_name: self.active_session_name(),
                cards: valid_cards,
                explicit_overrides,
                in_place_user_turn_id,
                active_workflow: self.comfy.active_workflow.clone(),
                session_negative: self.comfy.active_negative.clone(),
            });
            let qlen = self.comfy.queue.len();
            self.status_text = SharedString::from(format!(
                "Queued {count}-card ComfyUI render (+{qlen} in queue)"
            ));
            self.sync_results_views(None, cx);
            cx.notify();
            return;
        }
        let session_id = self.active_session_id.clone();
        let session_name = self.active_session_name();
        let active_workflow = self.comfy.active_workflow.clone();
        let session_negative = self.comfy.active_negative.clone();
        self.start_prompt_cards_comfy_render(
            session_id,
            session_name,
            valid_cards,
            explicit_overrides,
            in_place_user_turn_id,
            active_workflow,
            session_negative,
            cx,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn start_prompt_cards_comfy_render(
        &mut self,
        session_id: String,
        session_name: String,
        valid_cards: Vec<ParsedPromptCard>,
        explicit_overrides: RenderOverrides,
        in_place_user_turn_id: Option<String>,
        active_workflow: Option<String>,
        session_negative: Option<String>,
        cx: &mut Context<Self>,
    ) {
        // Build bounded sequential job list across all cards (capped at MAX_AUTO_RENDER_IMAGES).
        struct QueuedCardJob {
            wf: ComfyWorkflowSummary,
            prompt: String,
            patch_opts: ComfyPatchOptions,
            batch_count: u8,
        }

        let mut jobs: Vec<QueuedCardJob> = Vec::new();
        let mut remaining = MAX_AUTO_RENDER_IMAGES;
        let mut was_capped = false;
        let active_wf_req = active_workflow.as_deref().unwrap_or("");

        for card in valid_cards {
            if remaining == 0 {
                was_capped = true;
                break;
            }
            let merged = explicit_overrides.merge_over(&card.overrides);
            let wf_req = merged.workflow.as_deref().unwrap_or(active_wf_req);
            let Some(wf) = resolve_comfy_workflow(&self.comfy.workflows, wf_req)
                .or_else(|| resolve_comfy_workflow(&self.comfy.workflows, active_wf_req))
            else {
                let err_msg = format!(
                    "No ComfyUI workflow JSON found in {} ({})",
                    display_config_subpath("comfy-workflows"),
                    if cfg!(target_os = "macos") { "⌘⌥G" } else { "Alt+G" }
                );
                if let Ok(turn) =
                    self.store
                        .append_turn(&session_id, "error", &err_msg, "", "ComfyUI")
                    && self.active_session_id == session_id
                {
                    self.turns.push(turn);
                    self.sync_results_views(None, cx);
                }
                self.status_text = SharedString::from(err_msg);
                cx.notify();
                self.drain_comfy_queue(cx);
                return;
            };
            let requested_count = merged.batch_count.unwrap_or(1).max(1) as usize;
            let count_for_card = requested_count.min(remaining);
            if requested_count > remaining {
                was_capped = true;
            }
            remaining -= count_for_card;

            let clean_prompt = card.prompt.trim().to_string();
            let resolved_neg = self.effective_negative_prompt_for_workflow_with_session(
                &wf.stem,
                merged.negative_prompt.as_deref(),
                session_negative.as_deref(),
            );
            let patch_opts = ComfyPatchOptions {
                prompt: clean_prompt.clone(),
                negative_prompt: resolved_neg,
                seed: merged.seed,
                megapixels: merged
                    .megapixels
                    .or_else(|| self.config.comfyui.megapixels.map(f64::from)),
                aspect_ratio: merged
                    .aspect_ratio
                    .or_else(|| self.config.comfyui.aspect_ratio.clone()),
                max_mp: f64::from(self.config.comfyui.max_mp),
                steps: merged.steps.or(self.config.comfyui.steps),
                cfg: merged
                    .cfg
                    .or_else(|| self.config.comfyui.cfg.map(f64::from)),
                sampler_name: merged
                    .sampler_name
                    .or_else(|| self.config.comfyui.sampler_name.clone()),
                scheduler: merged
                    .scheduler
                    .or_else(|| self.config.comfyui.scheduler.clone()),
                clean_cache: None,
                valid_aspect_ratios: self.comfy.server_info.aspect_ratios.clone(),
                ..ComfyPatchOptions::default()
            };
            jobs.push(QueuedCardJob {
                wf,
                prompt: clean_prompt,
                patch_opts,
                batch_count: count_for_card as u8,
            });
        }

        if jobs.is_empty() {
            return;
        }
        if let Some(last_job) = jobs.last()
            && !last_job.prompt.trim().is_empty()
            && self.comfy.active_prompt.as_deref().map(str::trim) != Some(last_job.prompt.trim())
        {
            self.set_active_comfy_prompt(
                Some(last_job.prompt.clone()),
                ActivePromptSource::Llm,
                cx,
            );
        }
        // Evict VRAM when switching workflows between consecutive cards, and on the final card.
        let job_len = jobs.len();
        for i in 0..job_len {
            let switches_wf = i + 1 < job_len && jobs[i].wf.stem != jobs[i + 1].wf.stem;
            let is_last = i + 1 == job_len;
            jobs[i].patch_opts.clean_cache = Some(switches_wf || is_last);
        }

        let live_url = self.comfy.url_input.read(cx).value().trim().to_string();
        if !live_url.is_empty() && live_url != self.config.comfyui.url {
            self.config.comfyui.url = live_url;
            self.persist_config();
        }
        let comfy_url = self.config.comfyui.url.clone();
        let out_root = expand_tilde_path(&self.config.comfyui.output_dir);
        let thumb_px = self.config.comfyui.thumb_px;
        let auth_hdr = self.active_comfy_auth_header();
        let global_online = self.config.providers.global_online;

        let total_images: u8 = jobs.iter().map(|j| j.batch_count).sum();
        let first_wf_label = jobs[0].wf.stem.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.comfy.cancel_flag = Some(cancel.clone());
        self.comfy.busy = true;
        let is_remote_comfy = !is_local_or_lan_url(&comfy_url);
        self.comfy.started_at = Some(Instant::now());
        self.comfy.is_remote = is_remote_comfy;
        let init_prog = ComfyProgress {
            workflow: first_wf_label.clone(),
            batch_index: 1,
            batch_total: total_images,
            stage: "queuing".to_string(),
            step: None,
            max_steps: None,
            elapsed_secs: 0,
        };
        self.status_text = SharedString::from(init_prog.format_status());
        self.comfy.progress = Some(init_prog);
        self.sync_results_views(None, cx);
        if self.results.autoscroll {
            self.results.scroll.scroll_to_bottom();
        }
        cx.notify();

        if is_remote_comfy && !cfg!(test) {
            let wf_tick_name = first_wf_label;
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_secs(1))
                        .await;
                    let keep_going = this
                        .update(cx, |app, cx| {
                            let Some(ref prog) = app.comfy.progress else {
                                return false;
                            };
                            if !app.comfy.busy || !app.comfy.is_remote {
                                return false;
                            }
                            let elapsed = app
                                .comfy
                                .started_at
                                .map(|t| t.elapsed().as_secs())
                                .unwrap_or(0);
                            if elapsed >= 3
                                && prog.step.is_none()
                                && matches!(
                                    prog.stage.as_str(),
                                    "queuing" | "re-rendering" | "connecting"
                                )
                            {
                                app.status_text = SharedString::from(format!(
                                    "ComfyUI ({wf_tick_name}): waking remote container… ({elapsed}s)"
                                ));
                                app.sync_results_views(None, cx);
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

        enum MultiCardEvent {
            Progress(ComfyProgress),
            CardCompleted {
                card_idx: usize,
                wf_stem: String,
                prompt: String,
                images: Vec<RenderedImage>,
            },
        }

        let (ev_tx, mut ev_rx) = mpsc::unbounded_channel::<MultiCardEvent>();
        let rt = self.rt.clone();
        let cancel_bg = cancel.clone();
        let client_wf_label = jobs[0].wf.stem.clone();

        let comfy_timeout = self
            .config
            .providers
            .active_comfy(&self.comfy.edit_id)
            .timeout_secs;
        let handle = rt.spawn(async move {
            let client = ComfyClient::with_auth_and_timeout(
                comfy_url,
                auth_hdr,
                global_online,
                comfy_timeout,
            )
                .map_err(|err| (client_wf_label, err))?;
            let mut completed_images: usize = 0;
            for (card_idx, job) in jobs.into_iter().enumerate() {
                if cancel_bg.load(Ordering::Relaxed) {
                    break;
                }
                let tx_inner = ev_tx.clone();
                let wf_stem = job.wf.stem.clone();
                let base_offset = completed_images as u8;
                let imgs = client
                    .run_batch(
                        &job.wf.path,
                        &job.wf.stem,
                        &job.patch_opts,
                        job.batch_count,
                        &out_root,
                        &session_name,
                        thumb_px,
                        &cancel_bg,
                        |mut prog| {
                            prog.batch_index =
                                (base_offset.saturating_add(prog.batch_index)).min(total_images);
                            prog.batch_total = total_images;
                            let _ = tx_inner.send(MultiCardEvent::Progress(prog));
                        },
                    )
                    .await;
                match imgs {
                    Ok::<_, anyhow::Error>(images) => {
                        completed_images += images.len();
                        if !images.is_empty() {
                            let _ = ev_tx.send(MultiCardEvent::CardCompleted {
                                card_idx,
                                wf_stem,
                                prompt: job.prompt,
                                images,
                            });
                        }
                    }
                    Err(err) => {
                        if cancel_bg.load(Ordering::Relaxed) {
                            break;
                        }
                        return Err((wf_stem, err));
                    }
                }
            }
            Ok::<usize, (String, anyhow::Error)>(completed_images)
        });

        cx.spawn(async move |this, cx| {
            let mut rendered_so_far: usize = 0;
            while let Some(ev) = ev_rx.recv().await {
                if this
                    .update(cx, |app, cx| match ev {
                        MultiCardEvent::Progress(prog) => {
                            app.status_text = SharedString::from(prog.format_status());
                            app.comfy.progress = Some(prog);
                            cx.notify();
                        }
                        MultiCardEvent::CardCompleted {
                            card_idx,
                            wf_stem,
                            prompt,
                            images,
                        } => {
                            rendered_so_far += images.len();
                            let model_tag = format!("ComfyUI ({wf_stem})");
                            let md = format_rendered_images_markdown(&images, &prompt);
                            let is_active = app.active_session_id == session_id;
                            if let Some(first_out) = images.first() {
                                if is_active {
                                    app.set_active_comfy_image(Some(first_out.path.clone()), cx);
                                } else {
                                    let _ = app.store.update_session_active_comfy_image(
                                        &session_id,
                                        Some(&first_out.path.to_string_lossy()),
                                    );
                                }
                            }
                            if card_idx == 0
                                && let Some(ref uid) = in_place_user_turn_id
                            {
                                let _ = app.store.replace_assistant_reply_for_user_turn(
                                    &session_id,
                                    uid,
                                    &md,
                                    "",
                                    &model_tag,
                                );
                                if is_active {
                                    app.turns = app
                                        .store
                                        .list_turns(&session_id)
                                        .unwrap_or_default();
                                }
                            } else if let Ok(turn) = app.store.append_turn_with_kind(
                                &session_id,
                                "assistant",
                                &md,
                                "",
                                &model_tag,
                                TurnKind::ComfyRender,
                            ) && is_active
                            {
                                app.turns.push(turn);
                            }
                            if is_active {
                                app.refresh_predictive_sources();
                            }
                            if app.layout.collage_mode {
                                app.refresh_deck_items_async(cx);
                            }
                            if is_active {
                                app.sync_results_views(None, cx);
                                if app.results.autoscroll {
                                    app.results.scroll.scroll_to_bottom();
                                }
                            }
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    return;
                }
            }
            let res = handle.await;
            let was_cancelled = cancel.load(Ordering::Relaxed);
            let _ = this.update(cx, |app, cx| {
                app.comfy.busy = false;
                app.comfy.cancel_flag = None;
                app.comfy.progress = None;
                app.comfy.started_at = None;
                app.comfy.is_remote = false;
                let is_active = app.active_session_id == session_id;
                match res {
                    Ok(Ok(total_done)) => {
                        let done = total_done.max(rendered_so_far);
                        if was_cancelled {
                            app.status_text = SharedString::from(format!(
                                "ComfyUI: rendered {done}/{total_images} images (stopped)"
                            ));
                        } else if done > 0 {
                            let cap_note = if was_capped {
                                format!(" (capped at {MAX_AUTO_RENDER_IMAGES})")
                            } else {
                                String::new()
                            };
                            app.status_text = SharedString::from(format!(
                                "ComfyUI: rendered {done} {}{cap_note}",
                                if done == 1 { "image" } else { "images" }
                            ));
                        } else {
                            app.status_text = SharedString::from(
                                "ComfyUI finished without producing any images",
                            );
                        }
                    }
                    Ok(Err((wf_stem, err))) => {
                        let err_str = err.to_string();
                        let model_tag = format!("ComfyUI ({wf_stem})");
                        let diag = diagnose_error(ErrorDomain::ComfyUi, &err_str);
                        if let Ok(turn) = app.store.append_turn(
                            &session_id,
                            "error",
                            &err_str,
                            "",
                            &model_tag,
                        ) && is_active
                        {
                            app.turns.push(turn);
                        }
                        if is_active {
                            app.sync_results_views(None, cx);
                            if app.results.autoscroll {
                                app.results.scroll.scroll_to_bottom();
                            }
                        }
                        app.status_text = SharedString::from(format!(
                            "{}: {}",
                            model_tag, diag.headline
                        ));
                    }
                    Err(join_err) => {
                        app.status_text =
                            SharedString::from(format!("ComfyUI task error: {join_err}"));
                    }
                }
                if is_active {
                    app.sync_results_views(None, cx);
                }
                let advance_after_skip = app.comfy.skip_current_only;
                app.comfy.skip_current_only = false;
                if !was_cancelled || advance_after_skip {
                    app.drain_comfy_queue(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }


    pub(crate) fn render_in_comfy(
        &mut self,
        prompt_text: String,
        overrides: RenderOverrides,
        in_place_user_turn_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let clean_prompt = prompt_text.trim().to_string();
        if clean_prompt.is_empty() {
            self.status_text = SharedString::from("Image prompt cannot be empty");
            cx.notify();
            return;
        }
        if self.comfy.busy {
            self.push_comfy_queue_job(QueuedComfyJob::Single {
                session_id: self.active_session_id.clone(),
                session_name: self.active_session_name(),
                prompt_text: clean_prompt,
                overrides,
                in_place_user_turn_id,
                active_workflow: self.comfy.active_workflow.clone(),
                session_negative: self.comfy.active_negative.clone(),
            });
            let qlen = self.comfy.queue.len();
            self.status_text = SharedString::from(format!(
                "Queued ComfyUI render (+{qlen} in queue)"
            ));
            self.sync_results_views(None, cx);
            cx.notify();
            return;
        }
        let session_id = self.active_session_id.clone();
        let session_name = self.active_session_name();
        let active_workflow = self.comfy.active_workflow.clone();
        let session_negative = self.comfy.active_negative.clone();
        self.start_single_comfy_render(
            session_id,
            session_name,
            clean_prompt,
            overrides,
            in_place_user_turn_id,
            active_workflow,
            session_negative,
            cx,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn start_single_comfy_render(
        &mut self,
        session_id: String,
        session_name: String,
        clean_prompt: String,
        overrides: RenderOverrides,
        in_place_user_turn_id: Option<String>,
        active_workflow: Option<String>,
        session_negative: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let wf_req = overrides
            .workflow
            .as_deref()
            .or(active_workflow.as_deref())
            .unwrap_or("");
        let Some(wf) = resolve_comfy_workflow(&self.comfy.workflows, wf_req) else {
            let err_msg = format!(
                "No ComfyUI workflow JSON found in {} ({})",
                display_config_subpath("comfy-workflows"),
                if cfg!(target_os = "macos") { "⌘⌥G" } else { "Alt+G" }
            );
            let is_active = self.active_session_id == session_id;
            if let Some(ref uid) = in_place_user_turn_id {
                let _ = self
                    .store
                    .replace_error_note_for_user_turn(&session_id, uid, &err_msg, "ComfyUI");
                if is_active {
                    self.turns = self.store.list_turns(&session_id).unwrap_or_default();
                }
            } else if let Ok(turn) =
                self.store
                    .append_turn(&session_id, "error", &err_msg, "", "ComfyUI")
                && is_active
            {
                self.turns.push(turn);
            }
            if is_active {
                self.sync_results_views(None, cx);
            }
            self.status_text = SharedString::from(err_msg);
            cx.notify();
            self.drain_comfy_queue(cx);
            return;
        };

        let live_url = self.comfy.url_input.read(cx).value().trim().to_string();
        if !live_url.is_empty() && live_url != self.config.comfyui.url {
            self.config.comfyui.url = live_url;
            self.persist_config();
        }
        let comfy_url = self.config.comfyui.url.clone();
        let out_root = expand_tilde_path(&self.config.comfyui.output_dir);
        let batch_count = overrides
            .batch_count
            .unwrap_or(self.config.comfyui.batch_count)
            .clamp(1, 4);
        let thumb_px = self.config.comfyui.thumb_px;
        if !clean_prompt.trim().is_empty() && self.active_session_id == session_id {
            self.set_active_comfy_prompt(
                Some(clean_prompt.clone()),
                ActivePromptSource::User,
                cx,
            );
        }
        let resolved_neg = self.effective_negative_prompt_for_workflow_with_session(
            &wf.stem,
            overrides.negative_prompt.as_deref(),
            session_negative.as_deref(),
        );
        let patch_opts = ComfyPatchOptions {
            prompt: clean_prompt.clone(),
            negative_prompt: resolved_neg,
            seed: overrides.seed,
            megapixels: overrides
                .megapixels
                .or_else(|| self.config.comfyui.megapixels.map(f64::from)),
            aspect_ratio: overrides
                .aspect_ratio
                .or_else(|| self.config.comfyui.aspect_ratio.clone()),
            max_mp: f64::from(self.config.comfyui.max_mp),
            steps: overrides.steps.or(self.config.comfyui.steps),
            cfg: overrides
                .cfg
                .or_else(|| self.config.comfyui.cfg.map(f64::from)),
            sampler_name: overrides
                .sampler_name
                .clone()
                .or_else(|| self.config.comfyui.sampler_name.clone()),
            scheduler: overrides
                .scheduler
                .clone()
                .or_else(|| self.config.comfyui.scheduler.clone()),
            clean_cache: None,
            valid_aspect_ratios: self.comfy.server_info.aspect_ratios.clone(),
            ..ComfyPatchOptions::default()
        };

        let cancel = Arc::new(AtomicBool::new(false));
        self.comfy.cancel_flag = Some(cancel.clone());
        self.comfy.busy = true;
        let is_remote_comfy = !is_local_or_lan_url(&comfy_url);
        self.comfy.started_at = Some(Instant::now());
        self.comfy.is_remote = is_remote_comfy;
        let init_progress = ComfyProgress {
            workflow: wf.stem.clone(),
            batch_index: 1,
            batch_total: batch_count,
            stage: if in_place_user_turn_id.is_some() {
                "re-rendering".to_string()
            } else {
                "queuing".to_string()
            },
            step: None,
            max_steps: None,
            elapsed_secs: 0,
        };
        self.status_text = SharedString::from(init_progress.format_status());
        self.comfy.progress = Some(init_progress);
        self.sync_results_views(None, cx);
        if self.results.autoscroll {
            self.results.scroll.scroll_to_bottom();
        }
        cx.notify();

        // Friendly cold-start heartbeat for remote HTTPS ComfyUI servers (e.g. Modal):
        // after 3s without execution steps, surface a clear waking-container indicator in Results & status bar.
        if is_remote_comfy && !cfg!(test) {
            let wf_tick_name = wf.stem.clone();
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_secs(1))
                        .await;
                    let keep_going = this
                        .update(cx, |app, cx| {
                            let Some(ref prog) = app.comfy.progress else {
                                return false;
                            };
                            if !app.comfy.busy || !app.comfy.is_remote {
                                return false;
                            }
                            let elapsed = app
                                .comfy.started_at
                                .map(|t| t.elapsed().as_secs())
                                .unwrap_or(0);
                            if elapsed >= 3
                                && prog.step.is_none()
                                && matches!(
                                    prog.stage.as_str(),
                                    "queuing" | "re-rendering" | "connecting"
                                )
                            {
                                app.status_text = SharedString::from(format!(
                                    "ComfyUI ({wf_tick_name}): waking remote container… ({elapsed}s)"
                                ));
                                app.sync_results_views(None, cx);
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

        let (progress_tx, mut progress_rx) = mpsc::unbounded_channel::<ComfyProgress>();
        let wf_path = wf.path.clone();
        let wf_stem = wf.stem.clone();
        let rt = self.rt.clone();

        let auth_hdr = self.active_comfy_auth_header();
        let comfy_timeout = self
            .config
            .providers
            .active_comfy(&self.comfy.edit_id)
            .timeout_secs;
        let global_online = self.config.providers.global_online;
        let cancel_check = cancel.clone();
        let handle = rt.spawn(async move {
            let client = ComfyClient::with_auth_and_timeout(
                comfy_url,
                auth_hdr,
                global_online,
                comfy_timeout,
            )?;
            client
                .run_batch(
                    &wf_path,
                    &wf_stem,
                    &patch_opts,
                    batch_count,
                    &out_root,
                    &session_name,
                    thumb_px,
                    &cancel,
                    |prog| {
                        let _ = progress_tx.send(prog);
                    },
                )
                .await
        });

        let wf_label = wf.stem.clone();
        cx.spawn(async move |this, cx| {
            while let Some(prog) = progress_rx.recv().await {
                if this
                    .update(cx, |app, cx| {
                        app.status_text = SharedString::from(prog.format_status());
                        app.comfy.progress = Some(prog);
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
            let res = handle.await;
            let was_cancelled = cancel_check.load(Ordering::Relaxed);
            let _ = this.update(cx, |app, cx| {
                app.comfy.busy = false;
                app.comfy.cancel_flag = None;
                app.comfy.progress = None;
                app.comfy.started_at = None;
                app.comfy.is_remote = false;
                let is_active = app.active_session_id == session_id;
                let model_tag = format!("ComfyUI ({wf_label})");
                let mut comfy_fail_msg: Option<String> = None;
                match res {
                    Ok(Ok(images)) if !images.is_empty() => {
                        let count = images.len();
                        if let Some(first_out) = images.first() {
                            if is_active {
                                app.set_active_comfy_image(Some(first_out.path.clone()), cx);
                            } else {
                                let _ = app.store.update_session_active_comfy_image(
                                    &session_id,
                                    Some(&first_out.path.to_string_lossy()),
                                );
                            }
                        }
                        let md = format_rendered_images_markdown(&images, &clean_prompt);
                        let was_in_place = in_place_user_turn_id.is_some();
                        if let Some(ref uid) = in_place_user_turn_id {
                            let _ = app.store.replace_assistant_reply_for_user_turn(
                                &session_id,
                                uid,
                                &md,
                                "",
                                &model_tag,
                            );
                            if is_active {
                                app.turns = app
                                    .store
                                    .list_turns(&session_id)
                                    .unwrap_or_default();
                            }
                        } else if let Ok(turn) = app.store.append_turn_with_kind(
                            &session_id,
                            "assistant",
                            &md,
                            "",
                            &model_tag,
                            TurnKind::ComfyRender,
                        ) && is_active
                        {
                            app.turns.push(turn);
                        }
                        if is_active {
                            app.refresh_predictive_sources();
                        }
                        if app.layout.collage_mode {
                            app.refresh_deck_items_async(cx);
                        }
                        if is_active {
                            app.sync_results_views(None, cx);
                            if !was_in_place && app.results.autoscroll {
                                app.results.scroll.scroll_to_bottom();
                            }
                        }
                        app.status_text = SharedString::from(format!(
                            "ComfyUI ({wf_label}): {} {count} {}",
                            if was_in_place { "updated" } else { "rendered" },
                            if count == 1 { "image" } else { "images" }
                        ));
                    }
                    Ok(Ok(_)) => {
                        if was_cancelled {
                            app.status_text = SharedString::from(format!(
                                "ComfyUI ({wf_label}): stopped"
                            ));
                        } else {
                            comfy_fail_msg = Some("ComfyUI finished without producing any images".to_string());
                        }
                    }
                    Ok(Err(err)) => {
                        comfy_fail_msg = Some(err.to_string());
                    }
                    Err(join_err) => {
                        comfy_fail_msg = Some(format!("ComfyUI task error: {join_err}"));
                    }
                }
                if let Some(err_str) = comfy_fail_msg {
                    let diag = diagnose_error(ErrorDomain::ComfyUi, &err_str);
                    if let Some(ref uid) = in_place_user_turn_id {
                        let _ = app.store.replace_error_note_for_user_turn(
                            &session_id,
                            uid,
                            &err_str,
                            &model_tag,
                        );
                        if is_active {
                            app.turns = app.store.list_turns(&session_id).unwrap_or_default();
                        }
                    } else if let Ok(turn) = app.store.append_turn(
                        &session_id,
                        "error",
                        &err_str,
                        "",
                        &model_tag,
                    ) && is_active
                    {
                        app.turns.push(turn);
                    }
                    if is_active {
                        app.sync_results_views(None, cx);
                        if in_place_user_turn_id.is_none() && app.results.autoscroll {
                            app.results.scroll.scroll_to_bottom();
                        }
                    }
                    app.status_text = SharedString::from(format!(
                        "{}: {}",
                        model_tag, diag.headline
                    ));
                }
                if is_active {
                    app.sync_results_views(None, cx);
                }
                let advance_after_skip = app.comfy.skip_current_only;
                app.comfy.skip_current_only = false;
                if !was_cancelled || advance_after_skip {
                    app.drain_comfy_queue(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }


    /// Extracts the ComfyUI [`WorkflowRole`] and workflow stem from a persisted `ComfyRender`
    /// turn's `model` tag (e.g. `"ComfyUI Pose (qwen-pose-quality)"`, `"ComfyUI Edit (qwen-edit-turbo)"`,
    /// `"ComfyUI Upscale (seedvr2-upscale)"`, `"ComfyUI (qwen-quality)"`).
    pub(crate) fn parse_comfy_turn_role_and_workflow(
        model_tag: &str,
    ) -> (Option<WorkflowRole>, Option<String>) {
        let trimmed = model_tag.trim();
        let extract_paren = |prefix: &str| -> Option<Option<String>> {
            let rest = trimmed.strip_prefix(prefix)?;
            let wf = rest
                .trim()
                .strip_prefix('(')
                .and_then(|s| s.strip_suffix(')'))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            Some(wf)
        };
        if let Some(wf) = extract_paren("ComfyUI Pose") {
            return (Some(WorkflowRole::Pose), wf);
        }
        if let Some(wf) = extract_paren("ComfyUI Edit") {
            return (Some(WorkflowRole::Edit), wf);
        }
        if let Some(wf) = extract_paren("ComfyUI Upscale") {
            return (Some(WorkflowRole::Upscale), wf);
        }
        if let Some(wf) = extract_paren("ComfyUI") {
            return (Some(WorkflowRole::Create), wf);
        }
        (None, None)
    }

    /// Resolves which ComfyUI [`WorkflowRole`] a re-render / render action should dispatch to:
    /// 1. Explicit role from the source turn's `model` tag (`ComfyUI Pose / Edit / Upscale / Create`).
    /// 2. Explicit workflow stem from PNG metadata, Timeline, or `/render <workflow>`.
    /// 3. Active armed strip above Prompt (`posing_source_images` → Pose, `editing_source_image` → Edit).
    /// 4. Active `Alt+X` top configuration bar mode (`ComfyPose`, `ComfyEdit`, `ComfyUpscale`, `Comfy`).
    /// 5. `{SUBJECT}` prompt heuristic when an Active Image is set, else `Create`.
    pub(crate) fn resolve_comfy_rerender_role(
        &self,
        explicit_role: Option<WorkflowRole>,
        wf_stem: Option<&str>,
        prompt_text: &str,
    ) -> WorkflowRole {
        if let Some(role) = explicit_role {
            return role;
        }
        if let Some(stem) = wf_stem.map(str::trim).filter(|s| !s.is_empty())
            && let Some(wf) = resolve_comfy_workflow(&self.comfy.workflows, stem)
        {
            return wf.info.role;
        }
        if !self.comfy.posing_source_images.is_empty() {
            return WorkflowRole::Pose;
        }
        if self.comfy.editing_source_image.is_some() {
            return WorkflowRole::Edit;
        }
        match self.layout.model_bar_mode {
            ModelBarMode::ComfyPose => return WorkflowRole::Pose,
            ModelBarMode::ComfyEdit => return WorkflowRole::Edit,
            ModelBarMode::ComfyInpaint => return WorkflowRole::Inpaint,
            ModelBarMode::ComfyCutout => return WorkflowRole::Cutout,
            ModelBarMode::ComfyUpscale => return WorkflowRole::Upscale,
            ModelBarMode::Comfy => return WorkflowRole::Create,
            ModelBarMode::Llm => {}
        }
        if prompt_has_pose_subject(prompt_text)
            && self.resolve_target_active_image().is_some()
        {
            return WorkflowRole::Pose;
        }
        WorkflowRole::Create
    }

    /// Unified mode-aware ComfyUI re-render dispatcher across all 4 ComfyUI roles
    /// (`Create`, `Edit`, `Pose`, `Upscale`). Never silently falls back to `Create` when
    /// `Edit`, `Pose`, or `Upscale` is targeted without a valid source image.
    pub(crate) fn dispatch_mode_aware_comfy_rerender(
        &mut self,
        prompt: String,
        overrides: RenderOverrides,
        explicit_role: Option<WorkflowRole>,
        fallback_source_image: Option<PathBuf>,
        in_place_user_turn_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let role =
            self.resolve_comfy_rerender_role(explicit_role, overrides.workflow.as_deref(), &prompt);
        match role {
            WorkflowRole::Pose => {
                let mut sources = self.resolve_target_pose_images();
                if sources.is_empty()
                    && let Some(fb) = fallback_source_image.filter(|p| p.is_file())
                {
                    sources.push(fb);
                }
                if sources.is_empty() {
                    self.status_text = SharedString::from(
                        "Pose re-render needs a subject image — stage a Pose subject or set an Active Image first",
                    );
                    cx.notify();
                    return;
                }
                self.pose_image_in_comfy(sources, prompt, overrides, cx);
            }
            WorkflowRole::Edit => {
                let src = self
                    .comfy
                    .editing_source_image
                    .as_ref()
                    .filter(|p| p.is_file())
                    .cloned()
                    .or_else(|| self.resolve_target_active_image())
                    .or_else(|| fallback_source_image.filter(|p| p.is_file()));
                let Some(src) = src else {
                    self.status_text = SharedString::from(
                        "Edit re-render needs a source image — arm Image Edit or set an Active Image first",
                    );
                    cx.notify();
                    return;
                };
                self.edit_image_in_comfy(
                    src,
                    prompt,
                    overrides.workflow,
                    None,
                    overrides.batch_count,
                    cx,
                );
            }
            WorkflowRole::Inpaint => {
                self.status_text = SharedString::from(
                    "Inpaint requires a mask — open an image in Kōbō (Mask or Outpaint) to paint & run",
                );
                cx.notify();
            }
            WorkflowRole::Cutout => {
                let src = fallback_source_image
                    .filter(|p| p.is_file())
                    .or_else(|| self.resolve_target_active_image());
                let Some(src) = src else {
                    self.status_text = SharedString::from(
                        "Cutout needs a source image — set an Active Image or right-click an image",
                    );
                    cx.notify();
                    return;
                };
                self.cutout_image_in_comfy(src, overrides.workflow, cx);
            }
            WorkflowRole::Upscale => {
                let src = fallback_source_image
                    .filter(|p| p.is_file())
                    .or_else(|| self.resolve_target_active_image());
                let Some(src) = src else {
                    self.status_text = SharedString::from(
                        "Upscale re-render needs a source image — set an Active Image or right-click an image",
                    );
                    cx.notify();
                    return;
                };
                self.upscale_image_in_comfy(src, overrides.workflow, None, cx);
            }
            WorkflowRole::Create => {
                self.render_in_comfy(prompt, overrides, in_place_user_turn_id, cx);
            }
        }
    }

    /// Dispatches one or more structured prompt cards respecting the active/source ComfyUI role.
    pub(crate) fn render_prompt_cards_mode_aware(
        &mut self,
        cards: Vec<ParsedPromptCard>,
        explicit_overrides: RenderOverrides,
        explicit_role: Option<WorkflowRole>,
        fallback_source_image: Option<PathBuf>,
        in_place_user_turn_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let first_prompt = cards.first().map(|c| c.prompt.as_str()).unwrap_or("");
        let first_wf = explicit_overrides
            .workflow
            .as_deref()
            .or_else(|| cards.first().and_then(|c| c.overrides.workflow.as_deref()));
        let role = self.resolve_comfy_rerender_role(explicit_role, first_wf, first_prompt);
        if role == WorkflowRole::Create {
            self.render_prompt_cards_in_comfy(
                cards,
                explicit_overrides,
                in_place_user_turn_id,
                cx,
            );
            return;
        }
        if role == WorkflowRole::Upscale {
            let wf = explicit_overrides
                .workflow
                .or_else(|| cards.into_iter().next().and_then(|c| c.overrides.workflow));
            let ov = RenderOverrides {
                workflow: wf,
                ..Default::default()
            };
            self.dispatch_mode_aware_comfy_rerender(
                String::new(),
                ov,
                Some(WorkflowRole::Upscale),
                fallback_source_image,
                None,
                cx,
            );
            return;
        }
        for card in cards {
            let merged = explicit_overrides.merge_over(&card.overrides);
            self.dispatch_mode_aware_comfy_rerender(
                card.prompt,
                merged,
                Some(role),
                fallback_source_image.clone(),
                None,
                cx,
            );
        }
    }

    pub(crate) fn render_latest_prompt_card(
        &mut self,
        arg_text: &str,
        in_place_user_turn_id: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.comfy.diffusion_enabled {
            self.status_text = SharedString::from(
                "Enable Diffusion (Ctrl+Shift+G) first to render in ComfyUI",
            );
            cx.notify();
            return;
        }
        let overrides = parse_render_overrides(arg_text, &self.comfy.workflows);
        if !overrides.leftover_text.is_empty() && in_place_user_turn_id.is_none() {
            // Natural-language tweak instructions route through /render-image-prompt
            let tweak = overrides.leftover_text.clone();
            self.prompt.input.update(cx, |inp, cx| {
                inp.set_value(format!("/render-image-prompt\n{tweak}"), window, cx);
            });
            self.send_prompt(window, cx);
            return;
        }
        if self.resolve_comfy_rerender_role(None, overrides.workflow.as_deref(), "")
            == WorkflowRole::Upscale
        {
            self.dispatch_mode_aware_comfy_rerender(
                String::new(),
                overrides,
                Some(WorkflowRole::Upscale),
                None,
                in_place_user_turn_id,
                cx,
            );
            return;
        }
        let search_slice: &[TurnRecord] = if let Some(ref uid) = in_place_user_turn_id {
            let cut = self
                .turns
                .iter()
                .position(|t| &t.id == uid)
                .unwrap_or(self.turns.len());
            &self.turns[..cut]
        } else {
            &self.turns
        };
        let latest_cards = search_slice
            .iter()
            .rev()
            .filter(|t| t.role == "assistant")
            .find_map(|t| {
                let c = extract_structured_prompt_cards(&t.content, &self.comfy.workflows);
                (!c.is_empty()).then_some(c)
            })
            .or_else(|| {
                self.turns
                    .iter()
                    .rev()
                    .filter(|t| t.role == "assistant")
                    .find_map(|t| {
                        let c = extract_structured_prompt_cards(&t.content, &self.comfy.workflows);
                        (!c.is_empty()).then_some(c)
                    })
            });
        let Some(cards) = latest_cards else {
            self.status_text = SharedString::from(
                "No snippet found in this session — use /render-image-prompt or /create-image",
            );
            cx.notify();
            return;
        };
        let session_id = self.active_session_id.clone();
        let label = if arg_text.trim().is_empty() {
            "/render".to_string()
        } else {
            format!("/render {}", arg_text.trim())
        };
        if let Some(ref uid) = in_place_user_turn_id {
            let _ = self.store.update_turn_content(uid, &label);
            self.turns = self.store.list_turns(&session_id).unwrap_or_default();
            self.sync_results_views(Some(window), cx);
        } else if let Ok(turn) = self.store.append_turn(&session_id, "user", &label, "", "") {
            self.turns.push(turn);
            self.sync_results_views(Some(window), cx);
        }
        self.render_prompt_cards_mode_aware(cards, overrides, None, None, in_place_user_turn_id, cx);
    }


    pub(crate) fn send_direct_comfy_from_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.comfy.diffusion_enabled {
            self.status_text = SharedString::from(
                "Enable Diffusion (Ctrl+Shift+G) first to send directly to ComfyUI (Alt+Enter)",
            );
            cx.notify();
            return;
        }
        let raw = self.prompt.input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            if self.layout.model_bar_mode == ModelBarMode::ComfyUpscale {
                self.dispatch_mode_aware_comfy_rerender(
                    String::new(),
                    RenderOverrides::default(),
                    Some(WorkflowRole::Upscale),
                    None,
                    None,
                    cx,
                );
            }
            return;
        }
        // When an Image Edit source is attached above Prompt, send plain text or `/create-image\n<text>`
        // directly to the active Image Edit workflow (Option 1 chained editing, zero LLM)!
        if let Some(edit_src) = self.comfy.editing_source_image.clone() {
            let edit_instruction = if let Some((spec, _)) = parse_slash_command(&raw)
                && spec.cmd == "/create-image"
            {
                match parse_comfy_multiline_command(&raw, "/create-image", &self.comfy.workflows) {
                    Ok(p) => Some(p.body),
                    Err(err) => {
                        self.status_text = SharedString::from(err.display_message());
                        cx.notify();
                        return;
                    }
                }
            } else if !raw.starts_with('/') {
                Some(raw.clone())
            } else {
                None
            };
            if let Some(instruction) = edit_instruction {
                self.dispatch_edit_image_from_prompt(edit_src, instruction, window, cx);
                return;
            }
        }
        // When Pose subject reference(s) are attached above Prompt, send plain text or `/create-image`
        // directly to the active Image Pose workflow with `{SUBJECT}` auto-prepend safety net!
        if !self.comfy.posing_source_images.is_empty() {
            let pose_srcs = self.comfy.posing_source_images.clone();
            let pose_parsed = if let Some((spec, _)) = parse_slash_command(&raw)
                && spec.cmd == "/create-image"
            {
                match parse_comfy_multiline_command(&raw, "/create-image", &self.comfy.workflows) {
                    Ok(p) => Some((p.body, p.overrides)),
                    Err(err) => {
                        self.status_text = SharedString::from(err.display_message());
                        cx.notify();
                        return;
                    }
                }
            } else if !raw.starts_with('/') {
                Some((raw.clone(), RenderOverrides::default()))
            } else {
                None
            };
            if let Some((pose_body, pose_ov)) = pose_parsed {
                self.dispatch_pose_image_from_prompt(pose_srcs, pose_body, pose_ov, window, cx);
                return;
            }
        }
        let (stored_user, clean_prompt, direct_overrides) =
            if let Some((spec, _)) = parse_slash_command(&raw) && spec.cmd == "/create-image" {
                match parse_comfy_multiline_command(&raw, "/create-image", &self.comfy.workflows) {
                    Ok(p) => (raw.clone(), p.body, p.overrides),
                    Err(err) => {
                        self.status_text = SharedString::from(err.display_message());
                        cx.notify();
                        return;
                    }
                }
            } else if self.prompt.editing_turn.is_some() {
                (raw.clone(), raw, RenderOverrides::default())
            } else {
                (format!("/create-image\n{raw}"), raw, RenderOverrides::default())
            };
        self.prompt.input.update(cx, |inp, cx| {
            inp.set_value("", window, cx);
        });
        self.clear_prompt_transient_ui();
        let session_id = self.active_session_id.clone();
        let _ = self.store.push_prompt_history(&session_id, &clean_prompt);
        self.prompt.history.push(clean_prompt.clone());
        self.set_active_comfy_prompt(Some(clean_prompt.clone()), ActivePromptSource::User, cx);
        let edit_target = self.prompt.editing_turn.take();
        let in_place_uid = if let Some((edit_tid, _, _)) = edit_target {
            self.prompt.edit_saved_draft.clear();
            let _ = self.store.update_turn_content(&edit_tid, &stored_user);
            self.turns = self.store.list_turns(&session_id).unwrap_or_default();
            self.sync_results_views(Some(window), cx);
            Some(edit_tid)
        } else {
            if let Ok(turn) = self
                .store
                .append_turn(&session_id, "user", &stored_user, "", "")
            {
                self.turns.push(turn);
                self.sync_results_views(Some(window), cx);
            }
            None
        };
        let direct_role =
            self.resolve_comfy_rerender_role(None, direct_overrides.workflow.as_deref(), &clean_prompt);
        if direct_role != WorkflowRole::Create {
            self.dispatch_mode_aware_comfy_rerender(
                clean_prompt,
                direct_overrides,
                Some(direct_role),
                None,
                in_place_uid,
                cx,
            );
            return;
        }
        self.render_in_comfy(clean_prompt, direct_overrides, in_place_uid, cx);
    }

    /// Resolves a Matrix workflow token: accepts 1-based workflow index (`1`, `2`, `3`, `4`)
    /// matching the Workflows list order, or a workflow stem/substring name.
    pub(crate) fn resolve_matrix_workflow_token(&self, token: &str) -> Option<ComfyWorkflowSummary> {
        let t = token.trim();
        if let Ok(idx) = t.parse::<usize>()
            && idx >= 1
            && idx <= self.comfy.workflows.len()
        {
            return Some(self.comfy.workflows[idx - 1].clone());
        }
        resolve_comfy_workflow(&self.comfy.workflows, t)
    }

    /// Runs a sequential 1-axis ComfyUI Matrix sweep (`Seeds`, `Workflows`, or `Aspect Ratios`)
    /// from Deck → Matrix or `/deck matrix ...`, refreshing the Deck live after each image and
    /// auto-loading the first two renders into Deck → Compare when finished.
    pub(crate) fn run_deck_matrix(
        &mut self,
        spec: MatrixRunSpec,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if !self.comfy.diffusion_enabled {
            self.status_text =
                SharedString::from("Enable Diffusion (Ctrl+Shift+G) first to run a Matrix sweep");
            cx.notify();
            return;
        }
        let Some((clean_prompt, _src)) = self.deck_matrix_prompt_source(cx) else {
            self.status_text = SharedString::from(
                "Type an image prompt or generate a Prompt Card before running a Matrix sweep",
            );
            cx.notify();
            return;
        };
        if self.comfy.busy {
            let axis_lbl = spec.axis.label();
            self.push_comfy_queue_job(QueuedComfyJob::Matrix {
                session_id: self.active_session_id.clone(),
                session_name: self.active_session_name(),
                spec,
                prompt_text: clean_prompt,
                active_workflow: self.comfy.active_workflow.clone(),
                session_negative: self.comfy.active_negative.clone(),
            });
            let qlen = self.comfy.queue.len();
            self.status_text = SharedString::from(format!(
                "Queued Matrix ({axis_lbl}) sweep (+{qlen} in queue)"
            ));
            self.sync_results_views(window, cx);
            cx.notify();
            return;
        }
        let session_id = self.active_session_id.clone();
        let session_name = self.active_session_name();
        let active_workflow = self.comfy.active_workflow.clone();
        let session_negative = self.comfy.active_negative.clone();
        self.start_deck_matrix_comfy_render(
            session_id,
            session_name,
            spec,
            clean_prompt,
            active_workflow,
            session_negative,
            window,
            cx,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn start_deck_matrix_comfy_render(
        &mut self,
        session_id: String,
        session_name: String,
        spec: MatrixRunSpec,
        clean_prompt: String,
        active_workflow: Option<String>,
        session_negative: Option<String>,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        // Build sequential job list: (ComfyWorkflowSummary, ComfyPatchOptions)
        let mut jobs: Vec<(ComfyWorkflowSummary, ComfyPatchOptions)> = Vec::new();
        let active_wf_req = active_workflow.as_deref().unwrap_or("");
        let base_opts = |wf_stem: &str, ar_override: Option<String>, clean_cache: Option<bool>| {
            ComfyPatchOptions {
                prompt: clean_prompt.clone(),
                negative_prompt: self.effective_negative_prompt_for_workflow_with_session(
                    wf_stem,
                    None,
                    session_negative.as_deref(),
                ),
                seed: None,
                megapixels: self.config.comfyui.megapixels.map(f64::from),
                aspect_ratio: ar_override.or_else(|| self.config.comfyui.aspect_ratio.clone()),
                max_mp: f64::from(self.config.comfyui.max_mp),
                steps: self.config.comfyui.steps,
                cfg: self.config.comfyui.cfg.map(f64::from),
                sampler_name: self.config.comfyui.sampler_name.clone(),
                scheduler: self.config.comfyui.scheduler.clone(),
                clean_cache,
                valid_aspect_ratios: self.comfy.server_info.aspect_ratios.clone(),
                ..ComfyPatchOptions::default()
            }
        };

        match spec.axis {
            MatrixAxis::Seeds => {
                let Some(wf) = resolve_comfy_workflow(&self.comfy.workflows, active_wf_req) else {
                    self.status_text = SharedString::from(format!(
                        "No ComfyUI workflow JSON found in {} ({})",
                        display_config_subpath("comfy-workflows"),
                        if cfg!(target_os = "macos") { "⌘⌥G" } else { "Alt+G" }
                    ));
                    cx.notify();
                    return;
                };
                let n = spec.seed_count.clamp(2, 4);
                for idx in 0..n {
                    let opts = base_opts(&wf.stem, None, Some(idx + 1 == n));
                    jobs.push((wf.clone(), opts));
                }
            }
            MatrixAxis::Workflows => {
                for wf_tok in &spec.values {
                    if let Some(wf) = self.resolve_matrix_workflow_token(wf_tok) {
                        // Evict VRAM between different workflows so local GPUs never OOM.
                        let opts = base_opts(&wf.stem, None, Some(true));
                        jobs.push((wf, opts));
                    }
                }
                if jobs.is_empty() {
                    self.status_text = SharedString::from(format!(
                        "None of the requested workflows matched {}",
                        display_config_subpath("comfy-workflows")
                    ));
                    cx.notify();
                    return;
                }
            }
            MatrixAxis::AspectRatios => {
                let Some(wf) = resolve_comfy_workflow(&self.comfy.workflows, active_wf_req) else {
                    self.status_text = SharedString::from(format!(
                        "No ComfyUI workflow JSON found in {} ({})",
                        display_config_subpath("comfy-workflows"),
                        if cfg!(target_os = "macos") { "⌘⌥G" } else { "Alt+G" }
                    ));
                    cx.notify();
                    return;
                };
                let total = spec.values.len().min(4);
                for (idx, ar) in spec.values.iter().take(4).enumerate() {
                    let opts = base_opts(&wf.stem, Some(ar.clone()), Some(idx + 1 == total));
                    jobs.push((wf.clone(), opts));
                }
            }
        }

        if !self.layout.collage_mode {
            self.set_collage_mode(true, cx);
        }

        let live_url = self.comfy.url_input.read(cx).value().trim().to_string();
        if !live_url.is_empty() && live_url != self.config.comfyui.url {
            self.config.comfyui.url = live_url;
            self.persist_config();
        }
        let comfy_url = self.config.comfyui.url.clone();
        let out_root = expand_tilde_path(&self.config.comfyui.output_dir);
        let thumb_px = self.config.comfyui.thumb_px;
        let auth_hdr = self.active_comfy_auth_header();
        let global_online = self.config.providers.global_online;

        let summary_cmd = match spec.axis {
            MatrixAxis::Seeds => format!("/deck matrix seeds {}", jobs.len()),
            MatrixAxis::Workflows => format!("/deck matrix workflows {}", spec.values.join(",")),
            MatrixAxis::AspectRatios => format!("/deck matrix ar {}", spec.values.join(",")),
        };
        if let Ok(turn) = self
            .store
            .append_turn(&session_id, "user", &summary_cmd, "", "")
            && self.active_session_id == session_id
        {
            self.turns.push(turn);
            self.sync_results_views(window, cx);
        }

        let cancel = Arc::new(AtomicBool::new(false));
        self.comfy.cancel_flag = Some(cancel.clone());
        self.comfy.busy = true;
        self.comfy.started_at = Some(Instant::now());
        self.comfy.is_remote = !is_local_or_lan_url(&comfy_url);
        let total_jobs = jobs.len() as u8;
        let init_prog = ComfyProgress {
            workflow: format!("Matrix ({})", spec.axis.label()),
            batch_index: 1,
            batch_total: total_jobs,
            stage: "queuing".to_string(),
            step: None,
            max_steps: None,
            elapsed_secs: 0,
        };
        self.status_text = SharedString::from(init_prog.format_status());
        self.comfy.progress = Some(init_prog);
        cx.notify();

        let (progress_tx, mut progress_rx) = mpsc::unbounded_channel::<(ComfyProgress, bool)>();
        let rt = self.rt.clone();
        let axis_label = spec.axis.label();
        let cancel_check = cancel.clone();

        let comfy_timeout = self
            .config
            .providers
            .active_comfy(&self.comfy.edit_id)
            .timeout_secs;
        let handle = rt.spawn(async move {
            let client = ComfyClient::with_auth_and_timeout(
                comfy_url,
                auth_hdr,
                global_online,
                comfy_timeout,
            )?;
            let mut all_images = Vec::new();
            for (idx, (wf, opts)) in jobs.into_iter().enumerate() {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let tx_inner = progress_tx.clone();
                let wf_name = wf.stem.clone();
                let imgs = client
                    .run_batch(
                        &wf.path,
                        &wf.stem,
                        &opts,
                        1,
                        &out_root,
                        &session_name,
                        thumb_px,
                        &cancel,
                        |mut prog| {
                            prog.workflow = format!("Matrix · {wf_name}");
                            prog.batch_index = (idx + 1) as u8;
                            prog.batch_total = total_jobs;
                            let _ = tx_inner.send((prog, false));
                        },
                    )
                    .await?;
                all_images.extend(imgs);
                let _ = progress_tx.send((
                    ComfyProgress {
                        workflow: format!("Matrix · {wf_name}"),
                        batch_index: (idx + 1) as u8,
                        batch_total: total_jobs,
                        stage: "saved".to_string(),
                        step: None,
                        max_steps: None,
                        elapsed_secs: 0,
                    },
                    true,
                ));
            }
            Ok::<_, anyhow::Error>(all_images)
        });

        cx.spawn(async move |this, cx| {
            while let Some((prog, did_save)) = progress_rx.recv().await {
                if this
                    .update(cx, |app, cx| {
                        app.status_text = SharedString::from(prog.format_status());
                        app.comfy.progress = Some(prog);
                        if did_save && app.layout.collage_mode {
                            app.refresh_deck_items_async(cx);
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
            let res = handle.await;
            let was_cancelled = cancel_check.load(Ordering::Relaxed);
            let _ = this.update(cx, |app, cx| {
                app.comfy.busy = false;
                app.comfy.cancel_flag = None;
                app.comfy.progress = None;
                app.comfy.started_at = None;
                app.comfy.is_remote = false;
                let is_active = app.active_session_id == session_id;
                let model_tag = format!("ComfyUI Matrix ({axis_label})");
                match res {
                    Ok(Ok(images)) if !images.is_empty() => {
                        let count = images.len();
                        if let Some(first_out) = images.first() {
                            if is_active {
                                app.set_active_comfy_image(Some(first_out.path.clone()), cx);
                            } else {
                                let _ = app.store.update_session_active_comfy_image(
                                    &session_id,
                                    Some(&first_out.path.to_string_lossy()),
                                );
                            }
                        }
                        let md = format_rendered_images_markdown(&images, &clean_prompt);
                        if let Ok(turn) = app.store.append_turn_with_kind(
                            &session_id,
                            "assistant",
                            &md,
                            "",
                            &model_tag,
                            TurnKind::ComfyRender,
                        ) && is_active
                        {
                            app.turns.push(turn);
                        }
                        if is_active {
                            app.refresh_predictive_sources();
                        }
                        app.refresh_deck_items_async(cx);
                        if images.len() >= 2 && is_active {
                            app.deck.compare_a = Some(images[0].path.clone());
                            app.deck.compare_b = Some(images[1].path.clone());
                            app.deck.view = DeckViewMode::Compare;
                            app.deck.selects_dirty = true;
                        }
                        if is_active {
                            app.sync_results_views(None, cx);
                            if app.results.autoscroll {
                                app.results.scroll.scroll_to_bottom();
                            }
                        }
                        app.status_text = SharedString::from(format!(
                            "Matrix ({axis_label}): rendered {count} images — loaded A/B Compare in Deck"
                        ));
                    }
                    Ok(Ok(_)) => {
                        app.status_text =
                            SharedString::from("Matrix sweep cancelled or produced no images");
                    }
                    Ok(Err(err)) => {
                        let err_str = err.to_string();
                        let diag = diagnose_error(ErrorDomain::ComfyUi, &err_str);
                        if let Ok(turn) =
                            app.store
                                .append_turn(&session_id, "error", &err_str, "", &model_tag)
                            && is_active
                        {
                            app.turns.push(turn);
                        }
                        if is_active {
                            app.sync_results_views(None, cx);
                        }
                        app.status_text =
                            SharedString::from(format!("{model_tag}: {}", diag.headline));
                    }
                    Err(join_err) => {
                        app.status_text =
                            SharedString::from(format!("Matrix task error: {join_err}"));
                    }
                }
                if is_active {
                    app.sync_results_views(None, cx);
                }
                let advance_after_skip = app.comfy.skip_current_only;
                app.comfy.skip_current_only = false;
                if !was_cancelled || advance_after_skip {
                    app.drain_comfy_queue(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Runs a sequential 3-frame Concept-to-Mood-Strip render through ComfyUI, cleaning VRAM
    /// at the end of the strip, refreshing Deck live after each frame, and appending the strip
    /// to Results.
    pub(crate) fn run_mood_strip_renders(
        &mut self,
        frames: Vec<MoodFrame>,
        cx: &mut Context<Self>,
    ) {
        if !self.comfy.diffusion_enabled {
            self.status_text =
                SharedString::from("Enable Diffusion (Ctrl+Shift+G) first to render a Mood Strip");
            cx.notify();
            return;
        }
        let frames: Vec<MoodFrame> = frames.into_iter().take(4).collect();
        if frames.is_empty() {
            return;
        }
        if self.comfy.busy {
            let n = frames.len();
            self.push_comfy_queue_job(QueuedComfyJob::MoodStrip {
                session_id: self.active_session_id.clone(),
                session_name: self.active_session_name(),
                frames,
                active_workflow: self.comfy.active_workflow.clone(),
                session_negative: self.comfy.active_negative.clone(),
            });
            let qlen = self.comfy.queue.len();
            self.status_text = SharedString::from(format!(
                "Queued {n}-frame Mood Strip (+{qlen} in queue)"
            ));
            self.sync_results_views(None, cx);
            cx.notify();
            return;
        }
        let session_id = self.active_session_id.clone();
        let session_name = self.active_session_name();
        let active_workflow = self.comfy.active_workflow.clone();
        let session_negative = self.comfy.active_negative.clone();
        self.start_mood_strip_comfy_render(
            session_id,
            session_name,
            frames,
            active_workflow,
            session_negative,
            cx,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn start_mood_strip_comfy_render(
        &mut self,
        session_id: String,
        session_name: String,
        frames: Vec<MoodFrame>,
        active_workflow: Option<String>,
        session_negative: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let active_wf_req = active_workflow.as_deref().unwrap_or("");
        let Some(wf) = resolve_comfy_workflow(&self.comfy.workflows, active_wf_req) else {
            self.status_text = SharedString::from(format!(
                "No ComfyUI workflow JSON found in {} ({})",
                display_config_subpath("comfy-workflows"),
                if cfg!(target_os = "macos") { "⌘⌥G" } else { "Alt+G" }
            ));
            cx.notify();
            self.drain_comfy_queue(cx);
            return;
        };

        if !self.layout.collage_mode {
            self.set_collage_mode(true, cx);
        }

        let live_url = self.comfy.url_input.read(cx).value().trim().to_string();
        if !live_url.is_empty() && live_url != self.config.comfyui.url {
            self.config.comfyui.url = live_url;
            self.persist_config();
        }
        let comfy_url = self.config.comfyui.url.clone();
        let out_root = expand_tilde_path(&self.config.comfyui.output_dir);
        let thumb_px = self.config.comfyui.thumb_px;
        let auth_hdr = self.active_comfy_auth_header();
        let global_online = self.config.providers.global_online;

        let total_jobs = frames.len() as u8;
        let mood_neg = self.effective_negative_prompt_for_workflow_with_session(
            &wf.stem,
            None,
            session_negative.as_deref(),
        );
        let jobs: Vec<(String, ComfyPatchOptions)> = frames
            .iter()
            .enumerate()
            .map(|(idx, f)| {
                (
                    f.title.clone(),
                    ComfyPatchOptions {
                        prompt: f.prompt.clone(),
                        negative_prompt: mood_neg.clone(),
                        seed: None,
                        megapixels: self.config.comfyui.megapixels.map(f64::from),
                        aspect_ratio: self.config.comfyui.aspect_ratio.clone(),
                        max_mp: f64::from(self.config.comfyui.max_mp),
                        steps: self.config.comfyui.steps,
                        cfg: self.config.comfyui.cfg.map(f64::from),
                        sampler_name: self.config.comfyui.sampler_name.clone(),
                        scheduler: self.config.comfyui.scheduler.clone(),
                        clean_cache: Some(idx + 1 == frames.len()),
                        valid_aspect_ratios: self.comfy.server_info.aspect_ratios.clone(),
                        ..ComfyPatchOptions::default()
                    },
                )
            })
            .collect();

        let combined_prompt = frames
            .iter()
            .map(|f| format!("Frame {} ({}): {}", f.index, f.title, f.prompt))
            .collect::<Vec<_>>()
            .join("\n");

        let cancel = Arc::new(AtomicBool::new(false));
        self.comfy.cancel_flag = Some(cancel.clone());
        self.comfy.busy = true;
        self.comfy.started_at = Some(Instant::now());
        self.comfy.is_remote = !is_local_or_lan_url(&comfy_url);
        let init_prog = ComfyProgress {
            workflow: format!("Mood Strip · {}", wf.stem),
            batch_index: 1,
            batch_total: total_jobs,
            stage: "queuing".to_string(),
            step: None,
            max_steps: None,
            elapsed_secs: 0,
        };
        self.status_text = SharedString::from(init_prog.format_status());
        self.comfy.progress = Some(init_prog);
        cx.notify();

        let (progress_tx, mut progress_rx) = mpsc::unbounded_channel::<(ComfyProgress, bool)>();
        let rt = self.rt.clone();
        let wf_path = wf.path.clone();
        let wf_stem = wf.stem.clone();
        let cancel_check = cancel.clone();

        let comfy_timeout = self
            .config
            .providers
            .active_comfy(&self.comfy.edit_id)
            .timeout_secs;
        let handle = rt.spawn(async move {
            let client = ComfyClient::with_auth_and_timeout(
                comfy_url,
                auth_hdr,
                global_online,
                comfy_timeout,
            )?;
            let mut all_images = Vec::new();
            for (idx, (title, opts)) in jobs.into_iter().enumerate() {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let tx_inner = progress_tx.clone();
                let label = format!("Mood Strip · {title}");
                let imgs = client
                    .run_batch(
                        &wf_path,
                        &wf_stem,
                        &opts,
                        1,
                        &out_root,
                        &session_name,
                        thumb_px,
                        &cancel,
                        |mut prog| {
                            prog.workflow = label.clone();
                            prog.batch_index = (idx + 1) as u8;
                            prog.batch_total = total_jobs;
                            let _ = tx_inner.send((prog, false));
                        },
                    )
                    .await?;
                all_images.extend(imgs);
                let _ = progress_tx.send((
                    ComfyProgress {
                        workflow: label,
                        batch_index: (idx + 1) as u8,
                        batch_total: total_jobs,
                        stage: "saved".to_string(),
                        step: None,
                        max_steps: None,
                        elapsed_secs: 0,
                    },
                    true,
                ));
            }
            Ok::<_, anyhow::Error>(all_images)
        });

        cx.spawn(async move |this, cx| {
            while let Some((prog, did_save)) = progress_rx.recv().await {
                if this
                    .update(cx, |app, cx| {
                        app.status_text = SharedString::from(prog.format_status());
                        app.comfy.progress = Some(prog);
                        if did_save && app.layout.collage_mode {
                            app.refresh_deck_items_async(cx);
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
            let res = handle.await;
            let was_cancelled = cancel_check.load(Ordering::Relaxed);
            let _ = this.update(cx, |app, cx| {
                app.comfy.busy = false;
                app.comfy.cancel_flag = None;
                app.comfy.progress = None;
                app.comfy.started_at = None;
                app.comfy.is_remote = false;
                let is_active = app.active_session_id == session_id;
                let model_tag = "ComfyUI Mood Strip";
                match res {
                    Ok(Ok(images)) if !images.is_empty() => {
                        let count = images.len();
                        let md = format_rendered_images_markdown(&images, &combined_prompt);
                        if let Ok(turn) = app.store.append_turn_with_kind(
                            &session_id,
                            "assistant",
                            &md,
                            "",
                            model_tag,
                            TurnKind::ComfyRender,
                        ) && is_active
                        {
                            app.turns.push(turn);
                        }
                        if is_active {
                            app.refresh_predictive_sources();
                        }
                        app.refresh_deck_items_async(cx);
                        if is_active {
                            app.sync_results_views(None, cx);
                            if app.results.autoscroll {
                                app.results.scroll.scroll_to_bottom();
                            }
                        }
                        app.status_text = SharedString::from(format!(
                            "Mood Strip rendered {count} frames — open in Deck"
                        ));
                    }
                    Ok(Ok(_)) => {
                        app.status_text =
                            SharedString::from("Mood Strip cancelled or produced no images");
                    }
                    Ok(Err(err)) => {
                        let err_str = err.to_string();
                        let diag = diagnose_error(ErrorDomain::ComfyUi, &err_str);
                        if let Ok(turn) =
                            app.store
                                .append_turn(&session_id, "error", &err_str, "", model_tag)
                            && is_active
                        {
                            app.turns.push(turn);
                        }
                        if is_active {
                            app.sync_results_views(None, cx);
                        }
                        app.status_text =
                            SharedString::from(format!("{model_tag}: {}", diag.headline));
                    }
                    Err(join_err) => {
                        app.status_text =
                            SharedString::from(format!("Mood Strip task error: {join_err}"));
                    }
                }
                if is_active {
                    app.sync_results_views(None, cx);
                }
                let advance_after_skip = app.comfy.skip_current_only;
                app.comfy.skip_current_only = false;
                if !was_cancelled || advance_after_skip {
                    app.drain_comfy_queue(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Persists and activates (or clears) the session's Active Image (paired with Active Prompt).
    pub(crate) fn set_active_comfy_image(
        &mut self,
        path: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let clean = path.filter(|p| p.is_file());
        let path_str = clean.as_ref().map(|p| p.to_string_lossy().to_string());
        let sid = self.active_session_id.clone();
        let _ = self
            .store
            .update_session_active_comfy_image(&sid, path_str.as_deref());
        if let Some(s) = self.sessions.iter_mut().find(|s| s.id == sid) {
            s.active_comfy_image = path_str;
        }
        self.comfy.active_image = clean;
        self.sync_session_image_slots();
        cx.notify();
    }

    /// Resolves the target image for `/edit-image` and `/upscale-image`:
    /// 1. Currently armed Editing source image (`editing_source_image`)
    /// 2. Session's Active Image (`active_image`)
    /// 3. Most recent rendered local image in the current session's turns
    pub(crate) fn resolve_target_active_image(&self) -> Option<PathBuf> {
        if let Some(ref p) = self.comfy.editing_source_image
            && p.is_file()
        {
            return Some(p.clone());
        }
        if let Some(p) = self.comfy.posing_source_images.iter().find(|p| p.is_file()) {
            return Some(p.clone());
        }
        if let Some(ref p) = self.comfy.active_image
            && p.is_file()
        {
            return Some(p.clone());
        }
        for turn in self.turns.iter().rev() {
            for p in extract_local_file_paths(&turn.content).into_iter().rev() {
                if p.is_file() {
                    return Some(p);
                }
            }
        }
        None
    }

    // ── Phase 27: Living Active Image Prompt & Dual-Layer Negative Prompt ────────

    /// Persists and activates (or clears) the session's Living Active Image Prompt.
    /// Automatically unwraps hallucinated JSON tool-call envelopes and refuses raw JSON blobs
    /// so an un-unwrappable JSON payload can never overwrite a valid Active Image Prompt.
    pub(crate) fn set_active_comfy_prompt(
        &mut self,
        prompt: Option<String>,
        source: ActivePromptSource,
        cx: &mut Context<Self>,
    ) {
        let clean = match prompt {
            None => None,
            Some(raw) => {
                if raw.trim().is_empty() {
                    None
                } else {
                    match sanitize_active_comfy_prompt(&raw) {
                        Some(ok) => Some(ok),
                        None => return,
                    }
                }
            }
        };
        let src_str = clean.as_ref().map(|_| source.as_str());
        let sid = self.active_session_id.clone();
        let _ = self
            .store
            .update_session_active_comfy_prompt(&sid, clean.as_deref(), src_str);
        if let Some(s) = self.sessions.iter_mut().find(|s| s.id == sid) {
            s.active_comfy_prompt = clean.clone();
            s.active_comfy_prompt_source = src_str.map(str::to_string);
        }
        self.comfy.active_prompt = clean;
        self.comfy.active_prompt_source = source;
        self.sync_results_views(None, cx);
        cx.notify();
    }

    /// Strips optional `/create-image ` prefix or ```` ```prompt ```` fence/directives from raw editor text
    /// and syncs it directly as the session's Active Image Prompt (`User` source) without rendering.
    pub(crate) fn sync_prompt_editor_to_active_comfy(&mut self, cx: &mut Context<Self>) {
        let raw = self.prompt.input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            self.status_text = SharedString::from("Prompt is empty — type or yank a prompt first");
            cx.notify();
            return;
        }
        let cleaned = if let Some((spec, arg)) = parse_slash_command(&raw)
            && spec.cmd == "/create-image"
        {
            parse_comfy_multiline_command(&raw, "/create-image", &self.comfy.workflows)
                .map(|p| p.body)
                .unwrap_or(arg)
        } else if let Some(card) = extract_prompt_cards(&raw).into_iter().next() {
            card
        } else {
            raw
        };
        if cleaned.trim().is_empty() {
            self.status_text = SharedString::from("Prompt is empty — type or yank a prompt first");
            cx.notify();
            return;
        }
        self.set_active_comfy_prompt(Some(cleaned), ActivePromptSource::User, cx);
        self.status_text = SharedString::from(
            "Set Prompt as Active Directive — Chat will use your edits on refinement follow-ups",
        );
        cx.notify();
    }

    /// Yanks the session's Active Directive into the main Prompt editor and focuses it.
    pub(crate) fn yank_active_comfy_prompt_to_editor(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(active) = self.comfy.active_prompt.clone() else {
            self.status_text = SharedString::from("No Active Directive to yank");
            cx.notify();
            return;
        };
        self.pull_text_into_prompt(active, "Yanked Active Directive into Prompt", window, cx);
    }

    /// Returns true if the currently selected ComfyUI workflow JSON exposes a negative prompt input.
    pub(crate) fn active_workflow_supports_negative(&self) -> bool {
        self.active_bar_workflow_summary()
            .is_some_and(|wf| wf.info.negative_id.is_some())
    }

    /// Returns the workflow JSON's built-in default negative prompt (if any).
    pub(crate) fn active_workflow_json_default_negative(&self) -> Option<String> {
        self.active_bar_workflow_summary()
            .and_then(|wf| wf.info.defaults.negative_prompt.clone())
    }

    /// Resolves the negative prompt override sent to `patch_workflow` for `workflow_stem`:
    /// 1. Explicit card/render directive (`negative: ...`)
    /// 2. Session override (`self.comfy.active_negative`)
    /// 3. Per-workflow saved profile baseline (`config.comfyui.negative_prompt` / `workflow_profiles`)
    /// 4. `None` (leaves workflow JSON's built-in default `✦` untouched)
    #[cfg(test)]
    pub(crate) fn effective_negative_prompt_for_workflow(
        &self,
        workflow_stem: &str,
        card_override: Option<&str>,
    ) -> Option<String> {
        self.effective_negative_prompt_for_workflow_with_session(
            workflow_stem,
            card_override,
            self.comfy.active_negative.as_deref(),
        )
    }

    pub(crate) fn effective_negative_prompt_for_workflow_with_session(
        &self,
        workflow_stem: &str,
        card_override: Option<&str>,
        session_negative: Option<&str>,
    ) -> Option<String> {
        if let Some(card_neg) = card_override {
            return Some(card_neg.trim().to_string());
        }
        if let Some(sess_neg) = session_negative {
            return Some(sess_neg.to_string());
        }
        let is_active = self
            .comfy
            .active_workflow
            .as_deref()
            .is_some_and(|s| s.eq_ignore_ascii_case(workflow_stem));
        if is_active {
            self.config.comfyui.negative_prompt.clone()
        } else {
            self.config
                .comfyui
                .workflow_profiles
                .get(workflow_stem.trim())
                .and_then(|p| p.negative_prompt.clone())
        }
    }

    /// Returns the effective negative prompt text & origin label for display & LLM context.
    /// Returns `(None, "Unsupported")` when the active workflow has no negative prompt node.
    pub(crate) fn effective_negative_prompt_display(&self) -> (Option<String>, &'static str) {
        if self.active_bar_workflow_summary().is_some() && !self.active_workflow_supports_negative() {
            return (None, "Unsupported");
        }
        if let Some(ref sess_neg) = self.comfy.active_negative {
            let clean = sess_neg.trim();
            return if clean.is_empty() {
                (None, "Session (cleared)")
            } else {
                (Some(clean.to_string()), "Session")
            };
        }
        if let Some(ref wf_neg) = self.config.comfyui.negative_prompt {
            let clean = wf_neg.trim();
            return if clean.is_empty() {
                (None, "Workflow (cleared)")
            } else {
                (Some(clean.to_string()), "Workflow")
            };
        }
        if let Some(def_neg) = self.active_workflow_json_default_negative() {
            return (Some(def_neg), "Default ✦");
        }
        (None, "Default ✦")
    }

    /// Switches the top configuration bar to `target`, persisting the outgoing Comfy workflow
    /// profile and hydrating the incoming one cleanly.
    pub(crate) fn set_config_bar_mode(
        &mut self,
        target: ModelBarMode,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if self.layout.model_bar_mode == target {
            return;
        }
        if self.layout.model_bar_mode.is_comfy() {
            self.persist_active_comfy_workflow_profile();
        }
        self.layout.model_bar_mode = target;
        if let Some(stem) = self.active_bar_workflow_stem() {
            self.config.comfyui.apply_workflow_profile(&stem);
        }
        if target.is_comfy() {
            if let Some(win) = window {
                self.sync_comfy_param_selects(win, cx);
                self.comfy.params_dirty = false;
            } else {
                self.comfy.params_dirty = true;
            }
        }
    }

    /// Restores the top bar mode that was active before staging an image into Edit or Pose
    /// (only when the user hasn't manually cycled the top bar away with `Alt+X`).
    pub(crate) fn restore_bar_mode_after_staged_clear(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if let Some(prev) = self.layout.pre_staged_bar_mode.take() {
            self.set_config_bar_mode(prev, window, cx);
        }
    }

    /// Cycles the top configuration bar across all 5 modes (`Alt+X` / `⌘⌥X`):
    /// `LLM → Create → Edit → Pose → Upscale → LLM`.
    pub(crate) fn toggle_config_bar_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Manual override via Alt+X / mode button takes ownership of the top bar.
        self.layout.pre_staged_bar_mode = None;
        let next = self.layout.model_bar_mode.next();
        self.set_config_bar_mode(next, Some(window), cx);
        self.status_text = SharedString::from(format!(
            "Config bar: {}",
            match self.layout.model_bar_mode {
                ModelBarMode::Llm => "Chat (LLM)",
                ModelBarMode::Comfy => "Kōbō · Create",
                ModelBarMode::ComfyEdit => "Kōbō · Edit",
                ModelBarMode::ComfyPose => "Kōbō · Pose",
                ModelBarMode::ComfyInpaint => "Kōbō · Inpaint",
                ModelBarMode::ComfyCutout => "Kōbō · Cutout",
                ModelBarMode::ComfyUpscale => "Kōbō · Upscale",
            }
        ));
        cx.notify();
    }

    /// Opens the unified Negative Prompt popover in `Workflow` or `Session` scope.
    pub(crate) fn open_negative_prompt_popover(
        &mut self,
        scope: NegativePromptScope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.overlays.active_picker = None;
        self.overlays.image_context_menu = None;
        self.comfy.negative_popover_open = Some(scope);
        let initial = match scope {
            NegativePromptScope::Workflow => self
                .config
                .comfyui
                .negative_prompt
                .clone()
                .or_else(|| self.active_workflow_json_default_negative())
                .unwrap_or_default(),
            NegativePromptScope::Session => self
                .comfy
                .active_negative
                .clone()
                .or_else(|| self.config.comfyui.negative_prompt.clone())
                .or_else(|| self.active_workflow_json_default_negative())
                .unwrap_or_default(),
        };
        self.comfy.negative_input.update(cx, |ta, cx| {
            ta.set_value(initial, window, cx);
            ta.focus(window, cx);
        });
        cx.notify();
    }

    /// Switches scope inside an already-open Negative Prompt popover.
    pub(crate) fn switch_negative_prompt_scope(
        &mut self,
        scope: NegativePromptScope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_negative_prompt_popover(scope, window, cx);
    }

    /// Saves the Negative Prompt textarea contents to the active scope (`Workflow` or `Session`).
    pub(crate) fn save_negative_prompt_from_popover(
        &mut self,
        close: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(scope) = self.comfy.negative_popover_open else {
            return;
        };
        let text = self.comfy.negative_input.read(cx).value().trim().to_string();
        match scope {
            NegativePromptScope::Workflow => {
                let json_def = self
                    .active_workflow_json_default_negative()
                    .unwrap_or_default();
                if text == json_def.trim() {
                    self.config.comfyui.negative_prompt = None;
                } else {
                    self.config.comfyui.negative_prompt = Some(text);
                }
                self.persist_active_comfy_workflow_profile();
                self.status_text = SharedString::from("Saved workflow baseline negative prompt");
            }
            NegativePromptScope::Session => {
                let sid = self.active_session_id.clone();
                let wf_base = self
                    .config
                    .comfyui
                    .negative_prompt
                    .clone()
                    .or_else(|| self.active_workflow_json_default_negative())
                    .unwrap_or_default();
                let next = if text == wf_base.trim() {
                    None
                } else {
                    Some(text)
                };
                let _ = self
                    .store
                    .update_session_active_comfy_negative(&sid, next.as_deref());
                if let Some(s) = self.sessions.iter_mut().find(|s| s.id == sid) {
                    s.active_comfy_negative = next.clone();
                }
                self.comfy.active_negative = next;
                self.status_text = SharedString::from("Saved session negative prompt override");
            }
        }
        if close {
            self.close_negative_prompt_popover(window, cx);
        } else {
            cx.notify();
        }
    }

    /// Resets the currently selected scope (`Workflow` → JSON default `✦`, `Session` → inherit workflow).
    pub(crate) fn reset_negative_prompt(
        &mut self,
        scope: NegativePromptScope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match scope {
            NegativePromptScope::Workflow => {
                self.config.comfyui.negative_prompt = None;
                self.persist_active_comfy_workflow_profile();
                let fallback = self.active_workflow_json_default_negative().unwrap_or_default();
                self.comfy.negative_input.update(cx, |ta, cx| {
                    ta.set_value(fallback, window, cx);
                });
                self.status_text = SharedString::from(
                    "Reset workflow negative prompt to workflow JSON default (✦)",
                );
            }
            NegativePromptScope::Session => {
                let sid = self.active_session_id.clone();
                let _ = self.store.update_session_active_comfy_negative(&sid, None);
                if let Some(s) = self.sessions.iter_mut().find(|s| s.id == sid) {
                    s.active_comfy_negative = None;
                }
                self.comfy.active_negative = None;
                let fallback = self
                    .config
                    .comfyui
                    .negative_prompt
                    .clone()
                    .or_else(|| self.active_workflow_json_default_negative())
                    .unwrap_or_default();
                self.comfy.negative_input.update(cx, |ta, cx| {
                    ta.set_value(fallback, window, cx);
                });
                self.status_text =
                    SharedString::from("Cleared session negative override (inheriting workflow)");
            }
        }
        cx.notify();
    }

    /// Closes the Negative Prompt popover and returns focus cleanly.
    pub(crate) fn close_negative_prompt_popover(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.comfy.negative_popover_open.take().is_some() {
            self.focus_after_overlay(window, cx);
            cx.notify();
        }
    }

}
