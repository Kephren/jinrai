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


    pub(crate) fn delete_edited_comfy_profile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.config.providers.comfy.len() <= 1 {
            self.status_text = SharedString::from("Keep at least one ComfyUI server configured");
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


    pub(crate) fn retry_comfy_turn_at_1mp(
        &mut self,
        user_turn_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.llm.busy {
            self.status_text = SharedString::from("Wait for generation to finish before retrying");
            cx.notify();
            return;
        }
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
                "/comfy" => arg,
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
            if self
                .comfy.active_workflow
                .as_deref()
                .map(|cur| !self.comfy.workflows.iter().any(|w| w.stem == cur))
                .unwrap_or(true)
            {
                self.comfy.active_workflow =
                    resolve_comfy_workflow(&self.comfy.workflows, "").map(|w| w.stem);
            }
            self.comfy.params_dirty = true;
        }
        cx.notify();
    }


    pub(crate) fn set_session_comfy_workflow(&mut self, workflow_req: &str, cx: &mut Context<Self>) {
        let Some(found) = resolve_comfy_workflow(&self.comfy.workflows, workflow_req) else {
            let names: Vec<&str> = self.comfy.workflows.iter().map(|w| w.stem.as_str()).collect();
            self.status_text = SharedString::from(if names.is_empty() {
                "No ComfyUI workflows found in ~/.config/jinrai/comfy-workflows".to_string()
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
            let s = chosen.as_ref().trim();
            self.config.comfyui.megapixels = if is_auto_dropdown_label(s) {
                None
            } else {
                s.parse::<f32>().ok().map(|v| v.clamp(0.25, 16.0))
            };
        }
        if let Some(chosen) = self.comfy.batch_select.read(cx).selected_value()
            && let Ok(n) = chosen.as_ref().trim().parse::<u8>()
        {
            self.config.comfyui.batch_count = n.clamp(1, 4);
        }
        if let Some(chosen) = self.comfy.thumb_select.read(cx).selected_value()
            && let Ok(px_v) = chosen.as_ref().trim().parse::<u32>()
        {
            self.config.comfyui.thumb_px = px_v.clamp(120, 1200);
        }
        if let Some(chosen) = self.comfy.steps_select.read(cx).selected_value() {
            let s = chosen.as_ref().trim();
            self.config.comfyui.steps = if is_auto_dropdown_label(s) {
                None
            } else {
                s.parse::<u32>().ok()
            };
        }
        if let Some(chosen) = self.comfy.cfg_select.read(cx).selected_value() {
            let s = chosen.as_ref().trim();
            self.config.comfyui.cfg = if is_auto_dropdown_label(s) {
                None
            } else {
                s.parse::<f32>().ok()
            };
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
            self.comfy.modal_open = false;
        }
        self.status_text = SharedString::from(format!(
            "Saved Providers & ComfyUI settings ({})",
            self.config.comfyui.url
        ));
        cx.notify();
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


    /// Rebuilds the 3 non-searchable default-bearing ComfyUI dropdowns (`MP`, `Steps`, `CFG`) so
    /// index 0 shows `<workflow default> ✦` (e.g. `1.0 ✦`, `4 ✦`) rather than a bare star.
    pub(crate) fn sync_comfy_param_selects(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wf = self.active_comfy_workflow_summary();

        let mut mp_items: Vec<SharedString> = vec![comfy_default_mp_label(wf.as_ref())];
        mp_items.extend(COMFY_MP_PRESETS.iter().map(|s| SharedString::from(*s)));
        let mp_idx = self
            .config
            .comfyui
            .megapixels
            .and_then(|v| {
                mp_items
                    .iter()
                    .enumerate()
                    .skip(1)
                    .find(|(_, s)| s.parse::<f32>().ok().is_some_and(|p| (p - v).abs() < 0.02))
                    .map(|(i, _)| i)
            })
            .unwrap_or(0);
        self.comfy.mp_select.update(cx, |sel, cx| {
            sel.set_items(SearchableVec::new(mp_items), window, cx);
            sel.set_selected_index(Some(IndexPath::new(mp_idx)), window, cx);
        });

        let mut steps_items: Vec<SharedString> = vec![comfy_default_steps_label(wf.as_ref())];
        steps_items.extend(COMFY_STEPS_PRESETS.iter().map(|s| SharedString::from(*s)));
        let steps_idx = self
            .config
            .comfyui
            .steps
            .and_then(|v| {
                steps_items
                    .iter()
                    .enumerate()
                    .skip(1)
                    .find(|(_, s)| s.parse::<u32>().ok() == Some(v))
                    .map(|(i, _)| i)
            })
            .unwrap_or(0);
        self.comfy.steps_select.update(cx, |sel, cx| {
            sel.set_items(SearchableVec::new(steps_items), window, cx);
            sel.set_selected_index(Some(IndexPath::new(steps_idx)), window, cx);
        });

        let mut cfg_items: Vec<SharedString> = vec![comfy_default_cfg_label(wf.as_ref())];
        cfg_items.extend(COMFY_CFG_PRESETS.iter().map(|s| SharedString::from(*s)));
        let cfg_idx = self
            .config
            .comfyui
            .cfg
            .and_then(|v| {
                cfg_items
                    .iter()
                    .enumerate()
                    .skip(1)
                    .find(|(_, s)| s.parse::<f32>().ok().is_some_and(|p| (p - v).abs() < 0.05))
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
        let global_online = self.config.providers.global_online;
        let rt = self.rt.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = rt
                .spawn(async move {
                    let client = ComfyClient::with_auth(target, auth_hdr, global_online)?;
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


    pub(crate) fn render_in_comfy(
        &mut self,
        prompt_text: String,
        overrides: RenderOverrides,
        in_place_user_turn_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if self.llm.busy {
            return;
        }
        let clean_prompt = prompt_text.trim().to_string();
        if clean_prompt.is_empty() {
            self.status_text = SharedString::from("Image prompt cannot be empty");
            cx.notify();
            return;
        }
        let wf_req = overrides
            .workflow
            .as_deref()
            .or(self.comfy.active_workflow.as_deref())
            .unwrap_or("");
        let Some(wf) = resolve_comfy_workflow(&self.comfy.workflows, wf_req) else {
            let err_msg =
                "No ComfyUI workflow JSON found in ~/.config/jinrai/comfy-workflows (Alt+G)";
            let session_id = self.active_session_id.clone();
            if let Some(ref uid) = in_place_user_turn_id {
                let _ = self
                    .store
                    .replace_error_note_for_user_turn(&session_id, uid, err_msg, "ComfyUI");
                self.turns = self.store.list_turns(&session_id).unwrap_or_default();
            } else if let Ok(turn) =
                self.store
                    .append_turn(&session_id, "error", err_msg, "", "ComfyUI")
            {
                self.turns.push(turn);
            }
            self.sync_results_views(None, cx);
            self.status_text = SharedString::from(err_msg);
            cx.notify();
            return;
        };

        let live_url = self.comfy.url_input.read(cx).value().trim().to_string();
        if !live_url.is_empty() && live_url != self.config.comfyui.url {
            self.config.comfyui.url = live_url;
            self.persist_config();
        }
        let comfy_url = self.config.comfyui.url.clone();
        let out_root = expand_tilde_path(&self.config.comfyui.output_dir);
        let session_id = self.active_session_id.clone();
        let session_name = self.active_session_name();
        let batch_count = overrides
            .batch_count
            .unwrap_or(self.config.comfyui.batch_count)
            .clamp(1, 4);
        let thumb_px = self.config.comfyui.thumb_px;
        let patch_opts = ComfyPatchOptions {
            prompt: clean_prompt.clone(),
            negative_prompt: None,
            seed: overrides.seed,
            megapixels: overrides
                .megapixels
                .or_else(|| self.config.comfyui.megapixels.map(f64::from)),
            aspect_ratio: overrides
                .aspect_ratio
                .or_else(|| self.config.comfyui.aspect_ratio.clone()),
            max_mp: f64::from(self.config.comfyui.max_mp),
            steps: self.config.comfyui.steps,
            cfg: self.config.comfyui.cfg.map(f64::from),
            sampler_name: self.config.comfyui.sampler_name.clone(),
            scheduler: self.config.comfyui.scheduler.clone(),
            clean_cache: None,
            valid_aspect_ratios: self.comfy.server_info.aspect_ratios.clone(),
        };

        let cancel = Arc::new(AtomicBool::new(false));
        self.llm.cancel_flag = Some(cancel.clone());
        self.llm.busy = true;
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
                            if !app.llm.busy || !app.comfy.is_remote {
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
        let global_online = self.config.providers.global_online;
        let handle = rt.spawn(async move {
            let client = ComfyClient::with_auth(comfy_url, auth_hdr, global_online)?;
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
            let _ = this.update(cx, |app, cx| {
                app.llm.busy = false;
                app.llm.cancel_flag = None;
                app.comfy.progress = None;
                app.comfy.started_at = None;
                app.comfy.is_remote = false;
                let model_tag = format!("ComfyUI ({wf_label})");
                let mut comfy_fail_msg: Option<String> = None;
                match res {
                    Ok(Ok(images)) if !images.is_empty() => {
                        let count = images.len();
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
                            app.turns = app
                                .store
                                .list_turns(&session_id)
                                .unwrap_or_default();
                        } else if let Ok(turn) = app.store.append_turn(
                            &session_id,
                            "assistant",
                            &md,
                            "",
                            &model_tag,
                        ) {
                            app.turns.push(turn);
                        }
                        app.refresh_predictive_sources();
                        if app.layout.collage_mode {
                            app.refresh_deck_items_async(cx);
                        }
                        app.sync_results_views(None, cx);
                        if !was_in_place && app.results.autoscroll {
                            app.results.scroll.scroll_to_bottom();
                        }
                        app.status_text = SharedString::from(format!(
                            "ComfyUI ({wf_label}): {} {count} {}",
                            if was_in_place { "updated" } else { "rendered" },
                            if count == 1 { "image" } else { "images" }
                        ));
                    }
                    Ok(Ok(_)) => {
                        comfy_fail_msg = Some("ComfyUI finished without producing any images".to_string());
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
                        app.turns = app.store.list_turns(&session_id).unwrap_or_default();
                    } else if let Ok(turn) = app.store.append_turn(
                        &session_id,
                        "error",
                        &err_str,
                        "",
                        &model_tag,
                    ) {
                        app.turns.push(turn);
                    }
                    app.sync_results_views(None, cx);
                    if in_place_user_turn_id.is_none() && app.results.autoscroll {
                        app.results.scroll.scroll_to_bottom();
                    }
                    app.status_text = SharedString::from(format!(
                        "{}: {}",
                        model_tag, diag.headline
                    ));
                }
                cx.notify();
            });
        })
        .detach();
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
            // Natural-language tweak instructions route through Ollama /draw
            let tweak = overrides.leftover_text.clone();
            self.prompt.input.update(cx, |inp, cx| {
                inp.set_value(format!("/draw {tweak}"), window, cx);
            });
            self.send_prompt(window, cx);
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
        let Some(card) = extract_latest_prompt_card(search_slice)
            .or_else(|| extract_latest_prompt_card(&self.turns))
        else {
            self.status_text = SharedString::from(
                "No snippet found in this session — use /draw <idea> or /comfy <prompt>",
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
        self.render_in_comfy(card, overrides, in_place_user_turn_id, cx);
    }


    pub(crate) fn send_direct_comfy_from_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.llm.busy {
            return;
        }
        if !self.comfy.diffusion_enabled {
            self.status_text = SharedString::from(
                "Enable Diffusion (Ctrl+Shift+G) first to send directly to ComfyUI (Alt+Enter)",
            );
            cx.notify();
            return;
        }
        let raw = self.prompt.input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            return;
        }
        let (stored_user, clean_prompt) =
            if let Some((spec, arg)) = parse_slash_command(&raw) && spec.cmd == "/comfy" {
                if arg.is_empty() {
                    self.status_text = SharedString::from("Usage: /comfy <exact image prompt>");
                    cx.notify();
                    return;
                }
                (format!("/comfy {arg}"), arg)
            } else if self.prompt.editing_turn.is_some() {
                (raw.clone(), raw)
            } else {
                (format!("/comfy {raw}"), raw)
            };
        self.prompt.input.update(cx, |inp, cx| {
            inp.set_value("", window, cx);
        });
        let session_id = self.active_session_id.clone();
        let _ = self.store.push_prompt_history(&session_id, &clean_prompt);
        self.prompt.history.push(clean_prompt.clone());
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
        self.render_in_comfy(clean_prompt, RenderOverrides::default(), in_place_uid, cx);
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
        if self.llm.busy || self.comfy.progress.is_some() {
            self.status_text = SharedString::from("Wait for current generation to finish before starting Matrix");
            cx.notify();
            return;
        }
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

        // Build sequential job list: (ComfyWorkflowSummary, ComfyPatchOptions)
        let mut jobs: Vec<(ComfyWorkflowSummary, ComfyPatchOptions)> = Vec::new();
        let active_wf_req = self.comfy.active_workflow.as_deref().unwrap_or("");
        let base_opts = |ar_override: Option<String>, clean_cache: Option<bool>| ComfyPatchOptions {
            prompt: clean_prompt.clone(),
            negative_prompt: None,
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
        };

        match spec.axis {
            MatrixAxis::Seeds => {
                let Some(wf) = resolve_comfy_workflow(&self.comfy.workflows, active_wf_req) else {
                    self.status_text = SharedString::from(
                        "No ComfyUI workflow JSON found in ~/.config/jinrai/comfy-workflows (Alt+G)",
                    );
                    cx.notify();
                    return;
                };
                let n = spec.seed_count.clamp(2, 4);
                for idx in 0..n {
                    jobs.push((wf.clone(), base_opts(None, Some(idx + 1 == n))));
                }
            }
            MatrixAxis::Workflows => {
                for wf_tok in &spec.values {
                    if let Some(wf) = self.resolve_matrix_workflow_token(wf_tok) {
                        // Evict VRAM between different workflows so local GPUs never OOM.
                        jobs.push((wf, base_opts(None, Some(true))));
                    }
                }
                if jobs.is_empty() {
                    self.status_text = SharedString::from(
                        "None of the requested workflows matched ~/.config/jinrai/comfy-workflows",
                    );
                    cx.notify();
                    return;
                }
            }
            MatrixAxis::AspectRatios => {
                let Some(wf) = resolve_comfy_workflow(&self.comfy.workflows, active_wf_req) else {
                    self.status_text = SharedString::from(
                        "No ComfyUI workflow JSON found in ~/.config/jinrai/comfy-workflows (Alt+G)",
                    );
                    cx.notify();
                    return;
                };
                let total = spec.values.len().min(4);
                for (idx, ar) in spec.values.iter().take(4).enumerate() {
                    jobs.push((
                        wf.clone(),
                        base_opts(Some(ar.clone()), Some(idx + 1 == total)),
                    ));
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
        let session_id = self.active_session_id.clone();
        let session_name = self.active_session_name();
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
        {
            self.turns.push(turn);
            self.sync_results_views(window, cx);
        }

        let cancel = Arc::new(AtomicBool::new(false));
        self.llm.cancel_flag = Some(cancel.clone());
        self.llm.busy = true;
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

        let handle = rt.spawn(async move {
            let client = ComfyClient::with_auth(comfy_url, auth_hdr, global_online)?;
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
            let _ = this.update(cx, |app, cx| {
                app.llm.busy = false;
                app.llm.cancel_flag = None;
                app.comfy.progress = None;
                app.comfy.started_at = None;
                app.comfy.is_remote = false;
                let model_tag = format!("ComfyUI Matrix ({axis_label})");
                match res {
                    Ok(Ok(images)) if !images.is_empty() => {
                        let count = images.len();
                        let md = format_rendered_images_markdown(&images, &clean_prompt);
                        if let Ok(turn) =
                            app.store
                                .append_turn(&session_id, "assistant", &md, "", &model_tag)
                        {
                            app.turns.push(turn);
                        }
                        app.refresh_predictive_sources();
                        app.refresh_deck_items_async(cx);
                        if images.len() >= 2 {
                            app.deck.compare_a = Some(images[0].path.clone());
                            app.deck.compare_b = Some(images[1].path.clone());
                            app.deck.view = DeckViewMode::Compare;
                            app.deck.selects_dirty = true;
                        }
                        app.sync_results_views(None, cx);
                        if app.results.autoscroll {
                            app.results.scroll.scroll_to_bottom();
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
                        {
                            app.turns.push(turn);
                        }
                        app.sync_results_views(None, cx);
                        app.status_text =
                            SharedString::from(format!("{model_tag}: {}", diag.headline));
                    }
                    Err(join_err) => {
                        app.status_text =
                            SharedString::from(format!("Matrix task error: {join_err}"));
                    }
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
        if self.llm.busy || self.comfy.progress.is_some() {
            self.status_text = SharedString::from("Wait for current generation to finish first");
            cx.notify();
            return;
        }
        if !self.comfy.diffusion_enabled {
            self.status_text =
                SharedString::from("Enable Diffusion (Ctrl+Shift+G) first to render a Mood Strip");
            cx.notify();
            return;
        }
        let active_wf_req = self.comfy.active_workflow.as_deref().unwrap_or("");
        let Some(wf) = resolve_comfy_workflow(&self.comfy.workflows, active_wf_req) else {
            self.status_text = SharedString::from(
                "No ComfyUI workflow JSON found in ~/.config/jinrai/comfy-workflows (Alt+G)",
            );
            cx.notify();
            return;
        };
        let frames: Vec<MoodFrame> = frames.into_iter().take(4).collect();
        if frames.is_empty() {
            return;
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
        let session_id = self.active_session_id.clone();
        let session_name = self.active_session_name();
        let thumb_px = self.config.comfyui.thumb_px;
        let auth_hdr = self.active_comfy_auth_header();
        let global_online = self.config.providers.global_online;

        let total_jobs = frames.len() as u8;
        let jobs: Vec<(String, ComfyPatchOptions)> = frames
            .iter()
            .enumerate()
            .map(|(idx, f)| {
                (
                    f.title.clone(),
                    ComfyPatchOptions {
                        prompt: f.prompt.clone(),
                        negative_prompt: None,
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
        self.llm.cancel_flag = Some(cancel.clone());
        self.llm.busy = true;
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

        let handle = rt.spawn(async move {
            let client = ComfyClient::with_auth(comfy_url, auth_hdr, global_online)?;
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
            let _ = this.update(cx, |app, cx| {
                app.llm.busy = false;
                app.llm.cancel_flag = None;
                app.comfy.progress = None;
                app.comfy.started_at = None;
                app.comfy.is_remote = false;
                let model_tag = "ComfyUI Mood Strip";
                match res {
                    Ok(Ok(images)) if !images.is_empty() => {
                        let count = images.len();
                        let md = format_rendered_images_markdown(&images, &combined_prompt);
                        if let Ok(turn) =
                            app.store
                                .append_turn(&session_id, "assistant", &md, "", model_tag)
                        {
                            app.turns.push(turn);
                        }
                        app.refresh_predictive_sources();
                        app.refresh_deck_items_async(cx);
                        app.sync_results_views(None, cx);
                        if app.results.autoscroll {
                            app.results.scroll.scroll_to_bottom();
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
                        {
                            app.turns.push(turn);
                        }
                        app.sync_results_views(None, cx);
                        app.status_text =
                            SharedString::from(format!("{model_tag}: {}", diag.headline));
                    }
                    Err(join_err) => {
                        app.status_text =
                            SharedString::from(format!("Mood Strip task error: {join_err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

}
