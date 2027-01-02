use crate::*;

impl JinraiApp {
    pub(crate) fn persist_model_params(&mut self) {
        let _ = self.store.update_session_model_params(
            &self.active_session_id,
            self.llm.ctx_override,
            self.llm.temp_override,
            self.llm.repeat_penalty,
        );
        if !self.llm.active_provider_id.trim().is_empty()
            && !self.llm.selected_model.trim().is_empty()
        {
            let _ = self.store.upsert_model_profile(
                &self.llm.active_provider_id,
                &self.llm.selected_model,
                &ModelSamplingProfile {
                    ctx_override: self.llm.ctx_override,
                    temp_override: self.llm.temp_override,
                    repeat_penalty: self.llm.repeat_penalty,
                },
            );
        }
        if let Some(s) = self
            .sessions
            .iter_mut()
            .find(|s| s.id == self.active_session_id)
        {
            s.ctx_override = self.llm.ctx_override;
            s.temp_override = self.llm.temp_override;
            s.repeat_penalty = self.llm.repeat_penalty;
        }
    }

    /// Loads the saved per-model sampling profile for `(active_provider_id, selected_model)`,
    /// or resets to clean `Auto (✦)` if none has been saved yet so one model's settings
    /// (e.g. `repeat_penalty = 1.15`) never bleed silently into another model (e.g. Gemma 4).
    /// Returns any authoritative cached/catalog thinking capability for the active `(provider, model)`.
    pub(crate) fn active_model_probed_thinking(&self) -> Option<bool> {
        let pid = self.llm.active_provider_id.trim();
        let model = self.llm.selected_model.trim();
        if model.is_empty() {
            return None;
        }
        if let Some(&cached) = self
            .llm
            .thinking_caps_cache
            .get(&(pid.to_string(), model.to_string()))
        {
            return Some(cached);
        }
        self.llm
            .models
            .iter()
            .find(|m| m.name == model)
            .and_then(|m| m.supports_thinking)
    }

    /// Looks up cached/catalog vision capability for the currently selected `(provider, model)`.
    pub(crate) fn active_model_probed_vision(&self) -> Option<bool> {
        let model = self.llm.selected_model.trim();
        if model.is_empty() {
            return None;
        }
        let key = (self.llm.active_provider_id.clone(), model.to_string());
        if let Some(&cached) = self.llm.vision_caps_cache.get(&key) {
            return Some(cached);
        }
        self.llm
            .models
            .iter()
            .find(|m| m.name == model)
            .and_then(|m| m.supports_vision)
    }

    /// Computes effective capabilities for the active `(provider, model)` incorporating live
    /// probed metadata (Ollama `/api/show`, OpenRouter `supported_parameters`/`architecture`,
    /// `llama-server /props`).
    pub(crate) fn active_provider_capabilities(&self) -> ProviderCapabilities {
        let prov = self.active_llm_provider();
        provider_capabilities_with_probes(
            &prov,
            &self.llm.selected_model,
            self.llm.thinking_enabled,
            self.active_model_probed_thinking(),
            self.active_model_probed_vision(),
        )
    }

    /// Attaches one or more local image paths to the current Prompt for Vision LLM chat
    /// (persisting external copies safely inside the session's media folder so Results thumbnails
    /// never break, capped at `VISION_MAX_ATTACHMENTS_PER_TURN`).
    pub(crate) fn attach_vision_images(
        &mut self,
        paths: &[PathBuf],
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> usize {
        if paths.is_empty() {
            return 0;
        }
        let sess_name = self.active_session_name();
        let out_dir = self.config.comfyui.output_dir.clone();
        let persisted = match import_images_into_session_gallery(&out_dir, &sess_name, paths) {
            Ok(v) if !v.is_empty() => v,
            Ok(_) => {
                self.status_text = SharedString::from(
                    "No supported images found (.png, .jpg, .jpeg, .webp)",
                );
                cx.notify();
                return 0;
            }
            Err(err) => {
                self.status_text = SharedString::from(format!("Could not attach image: {err}"));
                cx.notify();
                return 0;
            }
        };

        // Leaving chained ComfyUI Image Edit / Pose mode cleanly if user explicitly attaches for Vision
        self.comfy.editing_source_image = None;
        self.comfy.edit_override_workflow = None;
        self.comfy.edit_override_res = None;
        self.comfy.posing_source_images.clear();
        self.comfy.pose_override_workflow = None;
        self.comfy.pose_override_ar = None;
        self.layout.pre_staged_bar_mode = None;
        self.set_config_bar_mode(ModelBarMode::Llm, None, cx);
        let mut added = 0usize;
        for p in persisted {
            if self.prompt.vision_images.len() >= VISION_MAX_ATTACHMENTS_PER_TURN {
                break;
            }
            if !self.prompt.vision_images.contains(&p) {
                self.prompt.vision_images.push(p);
                added += 1;
            }
        }
        if added > 0 {
            self.deck.selects_dirty = true;
            self.refresh_deck_items();
            self.hydrate_visible_deck_items(cx);
            let caps = self.active_provider_capabilities();
            let count = self.prompt.vision_images.len();
            if !caps.supports_vision && !self.llm.selected_model.is_empty() {
                self.status_text = SharedString::from(format!(
                    "Attached {count} image{} — note: `{}` may not support vision",
                    if count == 1 { "" } else { "s" },
                    self.llm.selected_model
                ));
            } else {
                self.status_text = SharedString::from(format!(
                    "Attached {count} image{} for Vision chat",
                    if count == 1 { "" } else { "s" }
                ));
            }
        } else if self.prompt.vision_images.len() >= VISION_MAX_ATTACHMENTS_PER_TURN {
            self.status_text = SharedString::from(format!(
                "Maximum {VISION_MAX_ATTACHMENTS_PER_TURN} images per turn reached"
            ));
        }
        if let Some(w) = window {
            self.prompt.input.update(cx, |ed, cx| ed.focus(w, cx));
        }
        cx.notify();
        added
    }

    pub(crate) fn remove_vision_image(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx < self.prompt.vision_images.len() {
            self.prompt.vision_images.remove(idx);
            cx.notify();
        }
    }

    pub(crate) fn clear_vision_images(&mut self, cx: &mut Context<Self>) {
        if !self.prompt.vision_images.is_empty() {
            self.prompt.vision_images.clear();
            cx.notify();
        }
    }

    pub(crate) fn prompt_attach_vision_images(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(SharedString::from("Attach Image(s) for Vision Chat")),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let _ = this.update_in(cx, |app, window, cx| {
                app.attach_vision_images(&paths, Some(window), cx);
            });
        })
        .detach();
    }

    /// Intercepts `InputPaste` (`Ctrl+V` / `⌘V`) when the Prompt editor is focused and the
    /// clipboard holds an image (screenshot or copied image file), persisting it into the
    /// session's media folder and staging it in `prompt.vision_images`.
    /// Returns `false` when clipboard contains text so standard text paste proceeds untouched.
    pub(crate) fn try_paste_clipboard_image_into_prompt(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.has_blocking_modal_overlay()
            || self.workspace.editing_file.is_some()
            || self.doc.active_table_editor.is_some()
            || self.ai_drawer.open
            || !self.prompt.input.focus_handle(cx).is_focused(window)
        {
            return false;
        }
        let Some(clip) = cx.read_from_clipboard() else {
            return false;
        };
        // If clipboard has non-empty plain text, let normal text paste run.
        if clip.text().is_some_and(|t| !t.trim().is_empty()) {
            return false;
        }

        // 1. Check for raw clipboard image bytes (screenshots / Copy Image)
        for entry in clip.entries() {
            if let ClipboardEntry::Image(img) = entry
                && !img.bytes.is_empty()
            {
                let base_dir = expand_tilde_path(&self.config.comfyui.output_dir);
                let sess_slug = sanitize_session_folder(&self.active_session_name());
                let dest_dir = base_dir.join(&sess_slug);
                if std::fs::create_dir_all(&dest_dir).is_err() {
                    return false;
                }
                let ext = match img.format {
                    ImageFormat::Jpeg => "jpg",
                    ImageFormat::Webp => "webp",
                    _ => "png",
                };
                let ts = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis())
                    .unwrap_or(0);
                let dst = dest_dir.join(format!("clipboard_{ts}.{ext}"));
                if std::fs::write(&dst, &img.bytes).is_ok() {
                    self.attach_vision_images(&[dst], Some(window), cx);
                    return true;
                }
            }
        }

        // 2. Check for copied image file paths (`ExternalPaths`)
        let mut ext_imgs: Vec<PathBuf> = Vec::new();
        for entry in clip.entries() {
            if let ClipboardEntry::ExternalPaths(ep) = entry {
                for p in ep.paths() {
                    if p.is_file() && is_supported_image_ext(p) {
                        ext_imgs.push(p.clone());
                    }
                }
            }
        }
        if !ext_imgs.is_empty() {
            self.attach_vision_images(&ext_imgs, Some(window), cx);
            return true;
        }
        false
    }

    /// 1-click flip: switch a staged Vision image straight into chained ComfyUI Image Edit mode.
    pub(crate) fn flip_vision_image_to_comfy_edit(
        &mut self,
        idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = self.prompt.vision_images.get(idx).cloned() else {
            return;
        };
        self.prompt.vision_images.clear();
        self.start_edit_image_from_path(path, window, cx);
    }

    /// 1-click flip: switch staged Vision image(s) straight into ComfyUI Image Pose mode.
    pub(crate) fn flip_vision_images_to_comfy_pose(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.prompt.vision_images.is_empty() {
            return;
        }
        let paths = std::mem::take(&mut self.prompt.vision_images);
        self.start_pose_images_from_paths(&paths, window, cx);
    }

    /// 1-click flip: switch staged Pose reference image(s) straight into Vision LLM chat.
    pub(crate) fn flip_comfy_pose_to_vision(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.comfy.posing_source_images.is_empty() {
            return;
        }
        let paths = std::mem::take(&mut self.comfy.posing_source_images);
        self.attach_vision_images(&paths, Some(window), cx);
    }

    /// 1-click flip: switch the primary Pose reference image into ComfyUI Image Edit mode.
    pub(crate) fn flip_comfy_pose_to_edit(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(first) = self.comfy.posing_source_images.first().cloned() else {
            return;
        };
        self.comfy.posing_source_images.clear();
        self.start_edit_image_from_path(first, window, cx);
    }

    /// 1-click flip: switch the active ComfyUI Image Edit source straight into Vision LLM chat.
    pub(crate) fn flip_comfy_edit_to_vision(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = self.comfy.editing_source_image.take() else {
            return;
        };
        self.attach_vision_images(&[path], Some(window), cx);
    }

    /// Runs a 1-click Vision quick action (`/describe`, `/critique`, `/reverse-prompt`) against
    /// currently staged Vision image(s) (or Active Image fallback), using any non-slash text
    /// currently typed in the Prompt editor as the optional `[focus]` / `[notes]` argument.
    pub(crate) fn run_vision_quick_action(
        &mut self,
        kind: VisionActionKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let draft = self.prompt.input.read(cx).value().to_string();
        let trimmed = draft.trim();
        let cmd_line = if trimmed.is_empty() || trimmed.starts_with('/') {
            kind.slash_cmd().to_string()
        } else {
            format!("{} {}", kind.slash_cmd(), trimmed)
        };
        self.send_prompt_from_text(cmd_line, true, window, cx);
    }

    /// Attaches a specific image from Gallery/Results/Lightbox and immediately executes a Vision
    /// action (`/describe`, `/critique`, or `/reverse-prompt`) without clobbering the Prompt draft.
    pub(crate) fn run_vision_action_on_image(
        &mut self,
        path: PathBuf,
        kind: VisionActionKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.prompt.armed_action.take().is_some() {
            self.sync_prompt_placeholder(window, cx);
        }
        self.prompt.vision_images.clear();
        if self.attach_vision_images(&[path], Some(window), cx) == 0 {
            return;
        }
        self.send_prompt_from_text(kind.slash_cmd().to_string(), false, window, cx);
    }

    /// 1-click Vision A/B Compare directly from Deck Compare: attaches slots A and B in order
    /// and dispatches `/compare` without clobbering any unsent Prompt draft.
    pub(crate) fn run_deck_compare_in_vision(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.prompt.armed_action.take().is_some() {
            self.sync_prompt_placeholder(window, cx);
        }
        let (Some(a), Some(b)) = (
            self.deck.compare_a.as_ref().filter(|p| p.is_file()).cloned(),
            self.deck.compare_b.as_ref().filter(|p| p.is_file()).cloned(),
        ) else {
            self.status_text = SharedString::from(
                "Pick both Image A and Image B in Deck Compare first",
            );
            cx.notify();
            return;
        };
        self.prompt.vision_images.clear();
        self.prompt.vision_images.push(a);
        self.prompt.vision_images.push(b);
        self.send_prompt_from_text("/compare".to_string(), false, window, cx);
    }

    /// Automatically syncs `llm.thinking_enabled` to the active model's thinking capability without
    /// clobbering `llm.session_thinking_pref` (the user's saved session preference).
    /// Returns `true` if `thinking_enabled` changed.
    pub(crate) fn sync_thinking_to_active_model(&mut self) -> bool {
        let can_think = self.active_provider_capabilities().supports_thinking;
        let next = if can_think {
            self.llm.session_thinking_pref
        } else {
            false
        };
        let changed = self.llm.thinking_enabled != next;
        self.llm.thinking_enabled = next;
        changed
    }

    /// Probes local server metadata (`POST /api/show` for Ollama, `GET /props` for `llama-server`)
    /// in the background for the currently selected model when not yet cached, and automatically
    /// syncs the Thinking toggle when the authoritative result arrives.
    pub(crate) fn probe_active_model_thinking_async(&mut self, cx: &mut Context<Self>) {
        if cfg!(test) {
            return;
        }
        let prov = self.active_llm_provider();
        let needs_probe = matches!(prov.protocol, LlmProtocol::Ollama)
            || (matches!(prov.protocol, LlmProtocol::OpenAiCompatible) && prov.is_local());
        if !needs_probe {
            return;
        }
        let model = self.llm.selected_model.trim().to_string();
        if model.is_empty()
            || (self.active_model_probed_thinking().is_some()
                && self.active_model_probed_vision().is_some())
        {
            return;
        }
        let pid = prov.id.clone();
        let model_queried = model.clone();
        let api_key = self.active_llm_api_key(&prov);
        let global_online = self.config.providers.global_online;
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let (thinking_res, vision_res) = rt
                .spawn(async move {
                    probe_provider_model_capabilities(
                        &prov,
                        &model,
                        api_key.as_deref(),
                        global_online,
                    )
                    .await
                })
                .await
                .unwrap_or((None, None));
            if thinking_res.is_none() && vision_res.is_none() {
                return;
            }
            let _ = this.update(cx, |app, cx| {
                if let Some(supports) = thinking_res {
                    app.llm
                        .thinking_caps_cache
                        .insert((pid.clone(), model_queried.clone()), supports);
                }
                if let Some(supports_v) = vision_res {
                    app.llm
                        .vision_caps_cache
                        .insert((pid.clone(), model_queried.clone()), supports_v);
                }
                if app.llm.active_provider_id == pid
                    && app.llm.selected_model.trim() == model_queried
                {
                    let prev_enabled = app.llm.thinking_enabled;
                    let changed = app.sync_thinking_to_active_model();
                    if changed && prev_enabled && !app.llm.thinking_enabled {
                        app.status_text = SharedString::from(format!(
                            "Thinking OFF — {model_queried} does not support thinking"
                        ));
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(crate) fn apply_model_profile_for_active_model(&mut self) {
        self.sync_thinking_to_active_model();
        let pid = self.llm.active_provider_id.trim().to_string();
        let model = self.llm.selected_model.trim().to_string();
        if pid.is_empty() || model.is_empty() {
            return;
        }
        let prof = self
            .store
            .get_model_profile(&pid, &model)
            .ok()
            .flatten()
            .unwrap_or_default();
        self.llm.ctx_override = prof.ctx_override;
        self.llm.temp_override = prof.temp_override;
        self.llm.repeat_penalty = prof.repeat_penalty;
        self.llm.param_selects_dirty = true;
        let _ = self.store.update_session_model_params(
            &self.active_session_id,
            self.llm.ctx_override,
            self.llm.temp_override,
            self.llm.repeat_penalty,
        );
        if let Some(s) = self
            .sessions
            .iter_mut()
            .find(|s| s.id == self.active_session_id)
        {
            s.ctx_override = self.llm.ctx_override;
            s.temp_override = self.llm.temp_override;
            s.repeat_penalty = self.llm.repeat_penalty;
        }
    }


    /// Computes the effective `ChatOptions` sent to the active LLM provider.
    /// For Ollama, `Auto (✦)` (`None`) applies known model-family recommended defaults
    /// (e.g., Gemma 4 -> `temp = 1.0`, `repeat_penalty = 1.0`) so Ollama's generic `1.1`
    /// fallback does not silently trap thinking-exit tokens.
    pub(crate) fn effective_chat_options(&self, prov: &LlmProviderConfig) -> ChatOptions {
        if prov.protocol == LlmProtocol::Ollama {
            let hint = model_family_hint(&self.llm.selected_model);
            ChatOptions {
                num_ctx: self.llm.ctx_override,
                temperature: self
                    .llm
                    .temp_override
                    .or_else(|| hint.as_ref().map(|h| h.recommended_temp)),
                repeat_penalty: self
                    .llm
                    .repeat_penalty
                    .or_else(|| hint.as_ref().map(|h| h.recommended_rep)),
                reasoning_effort: Some(self.llm.reasoning_effort),
                ..Default::default()
            }
        } else {
            ChatOptions {
                num_ctx: None,
                temperature: self.llm.temp_override,
                repeat_penalty: None,
                reasoning_effort: Some(self.llm.reasoning_effort),
                ..Default::default()
            }
        }
    }

    pub(crate) fn model_param_target_suffix(&self) -> String {
        let m = self.llm.selected_model.trim();
        if m.is_empty() {
            "saved".to_string()
        } else {
            format!("saved for {m}")
        }
    }

    pub(crate) fn sync_model_bar_selects(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.llm.param_selects_dirty {
            let model_name = self.llm.selected_model.clone();
            let ctx_items: Vec<SharedString> = CTX_PRESETS
                .iter()
                .map(|&v| ctx_to_label(v, self.llm.running_model_ctx))
                .collect();
            let ctx_idx = CTX_PRESETS
                .iter()
                .position(|&p| p == self.llm.ctx_override)
                .unwrap_or(0);
            let temp_items: Vec<SharedString> = TEMP_PRESETS
                .iter()
                .map(|&v| temp_to_label_for_model(v, &model_name))
                .collect();
            let temp_idx = TEMP_PRESETS
                .iter()
                .position(|&p| match (p, self.llm.temp_override) {
                    (None, None) => true,
                    (Some(a), Some(b)) => (a - b).abs() < 0.01,
                    _ => false,
                })
                .unwrap_or(0);
            let rep_items: Vec<SharedString> = REP_PRESETS
                .iter()
                .map(|&v| rep_to_label_for_model(v, &model_name))
                .collect();
            let rep_idx = REP_PRESETS
                .iter()
                .position(|&p| match (p, self.llm.repeat_penalty) {
                    (None, None) => true,
                    (Some(a), Some(b)) => (a - b).abs() < 0.01,
                    _ => false,
                })
                .unwrap_or(0);
            self.llm.ctx_select.update(cx, |sel, cx| {
                sel.set_items(SearchableVec::new(ctx_items), window, cx);
                sel.set_selected_index(Some(IndexPath::new(ctx_idx)), window, cx);
            });
            self.llm.temp_select.update(cx, |sel, cx| {
                sel.set_items(SearchableVec::new(temp_items), window, cx);
                sel.set_selected_index(Some(IndexPath::new(temp_idx)), window, cx);
            });
            self.llm.rep_select.update(cx, |sel, cx| {
                sel.set_items(SearchableVec::new(rep_items), window, cx);
                sel.set_selected_index(Some(IndexPath::new(rep_idx)), window, cx);
            });
            self.llm.param_selects_dirty = false;
        }
        if self.comfy.params_dirty {
            self.sync_comfy_param_selects(window, cx);
            self.comfy.params_dirty = false;
        }
    }


    pub(crate) fn cycle_ctx(&mut self, cx: &mut Context<Self>) {
        let cur = CTX_PRESETS
            .iter()
            .position(|&p| p == self.llm.ctx_override)
            .unwrap_or(0);
        self.llm.ctx_override = CTX_PRESETS[(cur + 1) % CTX_PRESETS.len()];
        self.llm.param_selects_dirty = true;
        self.persist_model_params();
        let suffix = self.model_param_target_suffix();
        self.status_text = SharedString::from(match self.llm.ctx_override {
            Some(c) => format!("Context size: {c} tk — {suffix}"),
            None => format!("Context size: Auto (✦) — {suffix}"),
        });
        cx.notify();
    }


    pub(crate) fn reset_ctx(&mut self, cx: &mut Context<Self>) {
        self.llm.ctx_override = None;
        self.llm.param_selects_dirty = true;
        self.persist_model_params();
        let suffix = self.model_param_target_suffix();
        self.status_text = SharedString::from(format!("Context size: Auto (✦) — {suffix}"));
        cx.notify();
    }


    pub(crate) fn cycle_temp(&mut self, cx: &mut Context<Self>) {
        let cur = TEMP_PRESETS
            .iter()
            .position(|&p| match (p, self.llm.temp_override) {
                (None, None) => true,
                (Some(a), Some(b)) => (a - b).abs() < 0.01,
                _ => false,
            })
            .unwrap_or(0);
        self.llm.temp_override = TEMP_PRESETS[(cur + 1) % TEMP_PRESETS.len()];
        self.llm.param_selects_dirty = true;
        self.persist_model_params();
        let suffix = self.model_param_target_suffix();
        self.status_text = SharedString::from(match self.llm.temp_override {
            Some(t) => format!("Temperature: {t:.1} — {suffix}"),
            None => format!(
                "Temperature: {} — {suffix}",
                temp_to_label_for_model(None, &self.llm.selected_model)
            ),
        });
        cx.notify();
    }


    pub(crate) fn reset_temp(&mut self, cx: &mut Context<Self>) {
        self.llm.temp_override = None;
        self.llm.param_selects_dirty = true;
        self.persist_model_params();
        let suffix = self.model_param_target_suffix();
        self.status_text = SharedString::from(format!(
            "Temperature: {} — {suffix}",
            temp_to_label_for_model(None, &self.llm.selected_model)
        ));
        cx.notify();
    }


    pub(crate) fn cycle_repeat(&mut self, cx: &mut Context<Self>) {
        let cur = REP_PRESETS
            .iter()
            .position(|&p| match (p, self.llm.repeat_penalty) {
                (None, None) => true,
                (Some(a), Some(b)) => (a - b).abs() < 0.01,
                _ => false,
            })
            .unwrap_or(0);
        self.llm.repeat_penalty = REP_PRESETS[(cur + 1) % REP_PRESETS.len()];
        self.llm.param_selects_dirty = true;
        self.persist_model_params();
        let suffix = self.model_param_target_suffix();
        let mut msg = match self.llm.repeat_penalty {
            Some(r) => format!("Repeat penalty: {} — {suffix}", rep_to_label(Some(r))),
            None => format!(
                "Repeat penalty: {} — {suffix}",
                rep_to_label_for_model(None, &self.llm.selected_model)
            ),
        };
        if let Some(warn) =
            repeat_penalty_warning(&self.llm.selected_model, self.llm.repeat_penalty)
        {
            msg = format!("{msg} • ⚠ {warn}");
        }
        self.status_text = SharedString::from(msg);
        cx.notify();
    }


    pub(crate) fn reset_repeat(&mut self, cx: &mut Context<Self>) {
        self.llm.repeat_penalty = None;
        self.llm.param_selects_dirty = true;
        self.persist_model_params();
        let suffix = self.model_param_target_suffix();
        self.status_text = SharedString::from(format!(
            "Repeat penalty: {} — {suffix}",
            rep_to_label_for_model(None, &self.llm.selected_model)
        ));
        cx.notify();
    }


    pub(crate) fn persist_secrets(&self) {
        if let Some(path) = &self.llm.secrets_path {
            let _ = self.llm.secrets.save_to(path);
        }
    }


    pub(crate) fn active_llm_provider(&self) -> LlmProviderConfig {
        self.config
            .providers
            .find_by_id(&self.llm.active_provider_id)
            .cloned()
            .or_else(|| self.config.providers.llm.first().cloned())
            .unwrap_or_else(|| LlmProviderConfig::preset_ollama(&self.llm.api_base))
    }


    pub(crate) fn active_llm_api_key(&self, prov: &LlmProviderConfig) -> Option<String> {
        self.llm.secrets.resolve_llm_api_key(prov)
    }


    pub(crate) fn request_toggle_global_online(&mut self, cx: &mut Context<Self>) {
        if self.config.providers.global_online {
            self.config.providers.global_online = false;
            self.overlays.global_online_confirm_open = false;
            self.persist_config();
            let prov = self.active_llm_provider();
            self.status_text = SharedString::from(if !prov.is_local() {
                format!(
                    "Global Online OFF (Local-Only) — '{}' is locked until Online is re-enabled",
                    prov.name
                )
            } else {
                "Global Online OFF — Local / LAN / Tailscale providers only".to_string()
            });
            cx.notify();
        } else {
            self.overlays.global_online_confirm_open = true;
            self.overlays.active_picker = None;
            cx.notify();
        }
    }


    pub(crate) fn confirm_global_online(&mut self, cx: &mut Context<Self>) {
        self.overlays.global_online_confirm_open = false;
        self.config.providers.global_online = true;
        self.persist_config();
        self.status_text = SharedString::from(
            "Global Online ON — external LLM & ComfyUI providers unlocked",
        );
        self.refresh_models(cx);
        cx.notify();
    }


    pub(crate) fn open_providers_modal(
        &mut self,
        tab: ProvidersModalTab,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        self.llm.providers_modal_tab = tab;
        self.comfy.modal_open = true;
        self.workspace.panel_open = false;
        self.overlays.skills_modal_open = false;
        self.overlays.font_modal_open = false;
        self.overlays.global_online_confirm_open = false;
        self.llm.local_subnet = detect_local_ipv4_subnet();
        self.reload_comfy_workflows(cx);
        let edit_id = if self
            .config
            .providers
            .find_by_id(&self.llm.provider_edit_id)
            .is_some()
        {
            self.llm.provider_edit_id.clone()
        } else {
            self.llm.active_provider_id.clone()
        };
        if let Some(win) = window {
            self.load_provider_into_editor(&edit_id, win, cx);
        }
        self.refresh_semantic_index_stats(cx);
        match tab {
            ProvidersModalTab::Llm => {
                self.start_provider_discovery(DiscoveryTargetKind::Llm, false, cx);
            }
            ProvidersModalTab::ComfyUi => {
                self.start_provider_discovery(DiscoveryTargetKind::ComfyUi, false, cx);
            }
            ProvidersModalTab::ComfyEdit => {
                if let Some(stem) = self.active_comfy_edit_workflow_stem() {
                    self.config.comfyui.apply_workflow_profile(&stem);
                    self.comfy.params_dirty = true;
                }
            }
            ProvidersModalTab::ComfyPose => {
                if let Some(stem) = self.active_comfy_pose_workflow_stem() {
                    self.config.comfyui.apply_workflow_profile(&stem);
                    self.comfy.params_dirty = true;
                }
            }
            ProvidersModalTab::ComfyInpaint => {
                if let Some(stem) = self.active_comfy_inpaint_workflow_stem() {
                    self.config.comfyui.apply_workflow_profile(&stem);
                    self.comfy.params_dirty = true;
                }
            }
            ProvidersModalTab::ComfyCutout => {
                if let Some(stem) = self.active_comfy_cutout_workflow_stem() {
                    self.config.comfyui.apply_workflow_profile(&stem);
                    self.comfy.params_dirty = true;
                }
            }
            ProvidersModalTab::ComfyUpscale => {
                if let Some(stem) = self.active_comfy_upscale_workflow_stem() {
                    self.config.comfyui.apply_workflow_profile(&stem);
                    self.comfy.params_dirty = true;
                }
            }
            ProvidersModalTab::Semantic => {}
        }
        cx.notify();
    }


    pub(crate) fn load_provider_into_editor(
        &mut self,
        provider_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(prov) = self.config.providers.find_by_id(provider_id).cloned() else {
            return;
        };
        self.llm.provider_edit_id = prov.id.clone();
        self.llm.provider_test_status = SharedString::default();
        self.llm.provider_preflight = None;
        self.llm.provider_advanced_open = !is_standard_cloud_preset(&prov);
        self.llm.provider_key_revealed = false;
        let raw_key = self.llm.secrets.raw_llm_key(&prov.id);
        let oauth_cid = prov.oauth_client_id.clone().unwrap_or_default();
        let oauth_csec = self
            .llm.secrets
            .oauth_record(&prov.id)
            .map(|r| r.client_secret.clone())
            .unwrap_or_default();
        self.llm.provider_name_input.update(cx, |inp, cx| {
            inp.set_value(prov.name.clone(), window, cx);
        });
        self.llm.provider_url_input.update(cx, |inp, cx| {
            inp.set_value(prov.base_url.clone(), window, cx);
        });
        self.llm.provider_key_input.update(cx, |inp, cx| {
            inp.set_masked(true, window, cx);
            inp.set_value(raw_key, window, cx);
        });
        self.llm.provider_oauth_client_id_input.update(cx, |inp, cx| {
            inp.set_value(oauth_cid, window, cx);
        });
        self.llm.provider_oauth_client_secret_input.update(cx, |inp, cx| {
            inp.set_masked(true, window, cx);
            inp.set_value(oauth_csec, window, cx);
        });
        cx.notify();
    }


    pub(crate) fn save_current_provider_edit(&mut self, cx: &mut Context<Self>) {
        let name = self.llm.provider_name_input.read(cx).value().trim().to_string();
        let url = self
            .llm.provider_url_input
            .read(cx)
            .value()
            .trim()
            .trim_end_matches('/')
            .to_string();
        let key = self
            .llm
            .provider_key_input
            .read(cx)
            .value()
            .trim()
            .trim_matches(['"', '\''])
            .to_string();
        let oauth_cid = self
            .llm.provider_oauth_client_id_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        let oauth_csec = self
            .llm.provider_oauth_client_secret_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        let edit_id = self.llm.provider_edit_id.clone();
        if let Some(prov) = self.config.providers.find_by_id_mut(&edit_id) {
            if !name.is_empty() {
                prov.name = name;
            }
            if !url.is_empty() {
                prov.base_url = url.clone();
                if edit_id == DEFAULT_LOCAL_PROVIDER_ID && prov.protocol == LlmProtocol::Ollama {
                    self.config.ollama.default_url = url.clone();
                }
            }
            prov.oauth_client_id = if oauth_cid.is_empty() {
                None
            } else {
                Some(oauth_cid)
            };
        }
        self.llm.secrets.set_llm_key(&edit_id, &key);
        self.llm.secrets.set_oauth_client_secret(&edit_id, &oauth_csec);
        self.llm.unavailable_models.retain(|(pid, _)| pid != &edit_id);
        self.persist_config();
        self.persist_secrets();
        if edit_id == self.llm.active_provider_id {
            let prov = self.active_llm_provider();
            self.llm.api_base = prov.base_url.clone();
            let _ = self.store.update_session_provider(
                &self.active_session_id,
                &prov.id,
                &prov.base_url,
            );
            if let Some(s) = self
                .sessions
                .iter_mut()
                .find(|s| s.id == self.active_session_id)
            {
                s.provider_id = prov.id.clone();
                s.api_base = prov.base_url.clone();
            }
        }
        self.status_text = SharedString::from("Saved provider settings & 0600 secrets.toml");
        cx.notify();
    }


    pub(crate) fn add_provider_preset(
        &mut self,
        mut preset: LlmProviderConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.save_current_provider_edit(cx);
        let base_id = preset.id.clone();
        let mut idx = 2usize;
        while self.config.providers.find_by_id(&preset.id).is_some() {
            preset.id = format!("{base_id}-{idx}");
            preset.name = format!("{} #{idx}", preset.name.split(" #").next().unwrap_or(&preset.name));
            idx += 1;
        }
        let new_id = preset.id.clone();
        self.config.providers.llm.push(preset);
        self.persist_config();
        self.load_provider_into_editor(&new_id, window, cx);
        self.status_text = SharedString::from(format!("Added provider '{new_id}'"));
        cx.notify();
    }


    pub(crate) fn request_delete_edited_provider(&mut self, cx: &mut Context<Self>) {
        if self.config.providers.llm.len() <= 1 {
            let msg = SharedString::from("Keep at least one LLM provider configured");
            self.llm.provider_test_status = msg.clone();
            self.status_text = msg;
            cx.notify();
            return;
        }
        let Some(prov) = self
            .config
            .providers
            .find_by_id(&self.llm.provider_edit_id)
            .cloned()
        else {
            return;
        };
        self.overlays.active_picker = None;
        self.overlays.pending_delete_provider =
            Some((ProvidersModalTab::Llm, prov.id, prov.name));
        cx.notify();
    }

    pub(crate) fn confirm_delete_provider(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((tab, id, _)) = self.overlays.pending_delete_provider.take() else {
            return;
        };
        match tab {
            ProvidersModalTab::Llm => {
                self.llm.provider_edit_id = id;
                self.delete_edited_provider(window, cx);
            }
            ProvidersModalTab::ComfyUi => {
                self.comfy.edit_id = id;
                self.delete_edited_comfy_profile(window, cx);
            }
            ProvidersModalTab::ComfyEdit
            | ProvidersModalTab::ComfyPose
            | ProvidersModalTab::ComfyInpaint
            | ProvidersModalTab::ComfyCutout
            | ProvidersModalTab::ComfyUpscale
            | ProvidersModalTab::Semantic => {}
        }
    }

    pub(crate) fn delete_edited_provider(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.config.providers.llm.len() <= 1 {
            let msg = SharedString::from("Keep at least one LLM provider configured");
            self.llm.provider_test_status = msg.clone();
            self.status_text = msg;
            cx.notify();
            return;
        }
        let del_id = self.llm.provider_edit_id.clone();
        self.config.providers.llm.retain(|p| p.id != del_id);
        self.llm.secrets.llm.remove(&del_id);
        self.llm.secrets.oauth.remove(&del_id);
        self.config
            .providers
            .normalize(&self.config.ollama.default_url);
        let next_id = self.config.providers.default_llm_id.clone();
        if self.llm.active_provider_id == del_id {
            self.switch_active_session_provider(&next_id, cx);
        }
        self.persist_config();
        self.persist_secrets();
        self.load_provider_into_editor(&next_id, window, cx);
        self.status_text = SharedString::from(format!("Removed provider '{del_id}'"));
        cx.notify();
    }

    pub(crate) fn move_edited_llm_provider(&mut self, delta: isize, cx: &mut Context<Self>) {
        self.save_current_provider_edit(cx);
        let id = self.llm.provider_edit_id.clone();
        if self.config.providers.move_llm_provider(&id, delta) {
            self.persist_config();
            let dir_lbl = if delta < 0 { "up" } else { "down" };
            let name = self
                .config
                .providers
                .find_by_id(&id)
                .map(|p| p.name.as_str())
                .unwrap_or(id.as_str());
            self.status_text = SharedString::from(format!("Moved provider '{name}' {dir_lbl}"));
            cx.notify();
        }
    }

    pub(crate) fn set_edited_llm_as_default(&mut self, cx: &mut Context<Self>) {
        self.save_current_provider_edit(cx);
        let id = self.llm.provider_edit_id.clone();
        if self.config.providers.set_default_llm_provider(&id) {
            self.persist_config();
            let name = self
                .config
                .providers
                .find_by_id(&id)
                .map(|p| p.name.as_str())
                .unwrap_or(id.as_str());
            self.status_text = SharedString::from(format!(
                "Default LLM provider set to '{name}'"
            ));
            cx.notify();
        }
    }

    pub(crate) fn apply_host_to_edited_llm_url(
        &mut self,
        new_host: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cur = self.llm.provider_url_input.read(cx).value().to_string();
        let next = replace_url_host_preserving_port_path(&cur, new_host);
        self.llm.provider_url_input.update(cx, |inp, cx| {
            inp.set_value(next.clone(), window, cx);
            inp.focus(window, cx);
        });
        if !new_host.ends_with('.') {
            self.save_current_provider_edit(cx);
        }
        cx.notify();
    }

    pub(crate) fn stop_provider_discovery(&mut self, cx: &mut Context<Self>) {
        if let Some(flag) = self.llm.discovery_cancel.take() {
            flag.store(true, Ordering::Relaxed);
        }
        if self.llm.discovery_busy {
            self.llm.discovery_busy = false;
            self.llm.discovery_status = SharedString::from("Scan stopped");
            cx.notify();
        }
    }

    pub(crate) fn start_provider_discovery(
        &mut self,
        kind: DiscoveryTargetKind,
        include_lan: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(prev) = self.llm.discovery_cancel.take() {
            prev.store(true, Ordering::Relaxed);
        }
        if self.llm.local_subnet.is_none() {
            self.llm.local_subnet = detect_local_ipv4_subnet();
        }
        let subnet = self.llm.local_subnet.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.llm.discovery_cancel = Some(cancel.clone());
        self.llm.discovery_kind = kind;
        self.llm.discovery_busy = true;
        if include_lan {
            if let Some(ref sub) = subnet {
                self.llm.discovery_status = SharedString::from(format!(
                    "Scanning localhost + LAN ({})…",
                    sub.cidr
                ));
            } else {
                self.llm.discovery_status = SharedString::from(
                    "No private LAN detected — scanning localhost…",
                );
            }
        } else {
            self.llm.discovery_status = SharedString::from("Checking localhost ports…");
        }
        cx.notify();

        let rt = self.rt.clone();
        let handle = rt.spawn(async move {
            if include_lan
                && let Some(ref sub) = subnet
            {
                discover_lan_servers(sub, kind, cancel).await
            } else {
                discover_local_servers(kind, cancel).await
            }
        });

        cx.spawn(async move |this, cx| {
            let found = handle.await.unwrap_or_default();
            let _ = this.update(cx, |app, cx| {
                if app.llm.discovery_kind != kind {
                    return;
                }
                app.llm.discovery_busy = false;
                app.llm.discovery_cancel = None;
                let count = found.len();
                app.llm.discovery_results = found;
                app.llm.discovery_status = SharedString::from(if count == 0 {
                    if include_lan {
                        "No local or LAN servers responded".to_string()
                    } else {
                        "No localhost servers found — click Scan LAN to check your network"
                            .to_string()
                    }
                } else if count == 1 {
                    "Found 1 server".to_string()
                } else {
                    format!("Found {count} servers")
                });
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn apply_discovered_server(
        &mut self,
        server: DiscoveredServer,
        add_new: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match server.kind {
            DiscoveryTargetKind::Llm => {
                if add_new {
                    let preset = server.to_llm_provider_config();
                    self.add_provider_preset(preset, window, cx);
                    self.test_edited_provider_connection(cx);
                } else {
                    let edit_id = self.llm.provider_edit_id.clone();
                    if let Some(p) = self.config.providers.find_by_id_mut(&edit_id) {
                        p.protocol = server.protocol;
                        p.base_url = server.base_url.clone();
                    }
                    self.persist_config();
                    self.load_provider_into_editor(&edit_id, window, cx);
                    self.test_edited_provider_connection(cx);
                }
            }
            DiscoveryTargetKind::ComfyUi => {
                if add_new {
                    let preset = server.to_comfy_provider_config();
                    self.add_comfy_preset(preset, window, cx);
                    self.test_comfy_connection(window, cx);
                } else {
                    let edit_id = self.comfy.edit_id.clone();
                    if let Some(p) = self.config.providers.find_comfy_by_id_mut(&edit_id) {
                        p.url = server.base_url.clone();
                    }
                    self.persist_config();
                    self.load_comfy_profile_into_editor(&edit_id, window, cx);
                    self.test_comfy_connection(window, cx);
                }
            }
        }
    }


    pub(crate) fn cancel_provider_browser_auth(&mut self, cx: &mut Context<Self>) {
        if let Some(flag) = self.llm.provider_oauth_cancel.take() {
            flag.store(true, Ordering::Relaxed);
        }
        if self.llm.provider_oauth_in_flight {
            self.llm.provider_oauth_in_flight = false;
            self.llm.provider_test_status = SharedString::from("Browser sign-in cancelled");
            cx.notify();
        }
    }


    pub(crate) fn open_provider_console_keys(&mut self, cx: &mut Context<Self>) {
        self.save_current_provider_edit(cx);
        let Some(prov) = self
            .config
            .providers
            .find_by_id(&self.llm.provider_edit_id)
            .cloned()
        else {
            return;
        };
        if let Some(url) = provider_console_key_url(&prov) {
            if !cfg!(test) {
                open_external_target(url);
            }
            self.llm.provider_test_status = SharedString::from(format!("Opened {url} in browser"));
            cx.notify();
        }
    }


    pub(crate) fn sign_out_provider_oauth(&mut self, cx: &mut Context<Self>) {
        let eid = self.llm.provider_edit_id.clone();
        self.llm.secrets.clear_oauth_tokens(&eid);
        self.persist_secrets();
        self.llm.provider_test_status = SharedString::from("Signed out of browser OAuth session");
        cx.notify();
    }


    pub(crate) fn start_provider_browser_auth(&mut self, cx: &mut Context<Self>) {
        if self.llm.provider_oauth_in_flight {
            self.cancel_provider_browser_auth(cx);
            return;
        }
        self.save_current_provider_edit(cx);
        let Some(prov) = self
            .config
            .providers
            .find_by_id(&self.llm.provider_edit_id)
            .cloned()
        else {
            return;
        };
        let global_online = self.config.providers.global_online;
        if let Err(err) = enforce_global_online_gate(&prov.base_url, global_online, &prov.name) {
            self.llm.provider_test_status = SharedString::from(err.to_string());
            cx.notify();
            return;
        }
        let kind = provider_browser_auth_kind(&prov);
        if matches!(kind, BrowserAuthKind::GoogleOAuth2Pkce)
            && prov
                .oauth_client_id
                .as_deref()
                .map(str::trim)
                .unwrap_or("")
                .is_empty()
        {
            self.llm.provider_test_status = SharedString::from(
                "Enter a Google Cloud Desktop OAuth Client ID first, or click Get Key ↗ for an AI Studio API key",
            );
            cx.notify();
            return;
        }
        if cfg!(test) {
            self.llm.provider_test_status =
                SharedString::from(format!("Browser sign-in queued for {}", prov.name));
            cx.notify();
            return;
        }

        let client_secret = self
            .llm.secrets
            .oauth_record(&prov.id)
            .and_then(|r| jinrai_core::resolve_secret_value(&r.client_secret));
        let cancel = Arc::new(AtomicBool::new(false));
        self.llm.provider_oauth_cancel = Some(cancel.clone());
        self.llm.provider_oauth_in_flight = true;
        self.llm.provider_test_status =
            SharedString::from(format!("Starting local sign-in listener for {}…", prov.name));
        cx.notify();

        let (ready_tx, ready_rx) = tokio::sync::oneshot::channel::<jinrai_core::BrowserAuthStart>();
        let prov_id = prov.id.clone();
        let prov_name = prov.name.clone();
        let rt = self.rt.clone();

        cx.spawn(async move |this, cx| {
            let auth_handle = rt.spawn(async move {
                let mut ready_slot = Some(ready_tx);
                run_browser_oauth_pkce(
                    &prov,
                    client_secret.as_deref(),
                    global_online,
                    cancel,
                    move |start| {
                        open_external_target(&start.auth_url);
                        if let Some(tx) = ready_slot.take() {
                            let _ = tx.send(start);
                        }
                    },
                )
                .await
            });

            if let Ok(start) = ready_rx.await {
                let _ = this.update(cx, |app, cx| {
                    app.llm.provider_test_status = SharedString::from(format!(
                        "Browser opened — waiting for {prov_name} callback on 127.0.0.1:{}…",
                        start.callback_port
                    ));
                    cx.notify();
                });
            }

            let res = auth_handle.await;
            let _ = this.update(cx, |app, cx| {
                app.llm.provider_oauth_in_flight = false;
                app.llm.provider_oauth_cancel = None;
                match res {
                    Ok(Ok(BrowserAuthOutcome::ApiKey(key))) => {
                        app.llm.secrets.set_llm_key(&prov_id, &key);
                        app.persist_secrets();
                        app.llm.provider_test_status = SharedString::from(format!(
                            "Signed in to {prov_name} ✓ — API key saved to 0600 secrets.toml"
                        ));
                        app.status_text = app.llm.provider_test_status.clone();
                        if app.llm.active_provider_id == prov_id {
                            app.refresh_models(cx);
                        }
                    }
                    Ok(Ok(BrowserAuthOutcome::OAuthTokens {
                        access_token,
                        refresh_token,
                        expires_at_unix,
                    })) => {
                        app.llm.secrets.set_oauth_tokens(
                            &prov_id,
                            access_token,
                            refresh_token,
                            expires_at_unix,
                        );
                        app.persist_secrets();
                        app.llm.provider_test_status = SharedString::from(format!(
                            "Signed in to {prov_name} (OAuth 2.0) ✓ — tokens saved to 0600 secrets.toml"
                        ));
                        app.status_text = app.llm.provider_test_status.clone();
                        if app.llm.active_provider_id == prov_id {
                            app.refresh_models(cx);
                        }
                    }
                    Ok(Err(err)) => {
                        app.llm.provider_test_status = SharedString::from(format!("Sign-in: {err}"));
                    }
                    Err(e) => {
                        app.llm.provider_test_status = SharedString::from(format!("Task error: {e}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }


    /// Unlocks Global Online (from explicit inline consent inside Providers modal) and runs Test.
    pub(crate) fn unlock_online_and_test_provider(&mut self, cx: &mut Context<Self>) {
        self.config.providers.global_online = true;
        self.persist_config();
        self.test_edited_provider_connection(cx);
    }

    /// Moves a mistakenly pasted API key (e.g. `sk-ant-...` pasted into OpenAI) onto the matching
    /// provider preset, creating the preset if needed and clearing the mismatched input.
    pub(crate) fn switch_provider_to_suggested_preset(
        &mut self,
        preset_id: &str,
        raw_key: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let clean_key = raw_key.trim().trim_matches(['"', '\'']).to_string();
        // Clear key from the currently edited (wrong) provider without touching its saved URL/name
        self.llm.provider_key_input.update(cx, |inp, cx| {
            inp.set_value("", window, cx);
        });
        let target_id = if let Some(existing) = self
            .config
            .providers
            .llm
            .iter()
            .find(|p| p.id == preset_id || p.id.starts_with(preset_id))
            .map(|p| p.id.clone())
        {
            existing
        } else {
            let new_prov = match preset_id {
                "anthropic" => LlmProviderConfig::preset_anthropic(),
                "openrouter" => LlmProviderConfig::preset_openrouter(),
                "gemini" => LlmProviderConfig::preset_gemini(),
                "groq" => LlmProviderConfig::preset_groq(),
                "openai" => LlmProviderConfig::preset_openai(),
                _ => return,
            };
            let id = new_prov.id.clone();
            self.config.providers.llm.push(new_prov);
            self.persist_config();
            id
        };
        self.llm.secrets.set_llm_key(&target_id, &clean_key);
        if let Some(ref sp) = self.llm.secrets_path {
            let _ = self.llm.secrets.save_to(sp);
        }
        self.load_provider_into_editor(&target_id, window, cx);
        self.llm.provider_test_status = SharedString::from(format!(
            "Moved API key to {}. Click Test to verify.",
            self.config
                .providers
                .find_by_id(&target_id)
                .map(|p| p.name.as_str())
                .unwrap_or(&target_id)
        ));
        cx.notify();
    }

    pub(crate) fn test_edited_provider_connection(&mut self, cx: &mut Context<Self>) {
        self.save_current_provider_edit(cx);
        let Some(prov) = self
            .config
            .providers
            .find_by_id(&self.llm.provider_edit_id)
            .cloned()
        else {
            return;
        };
        let secrets_snap = self.llm.secrets.clone();
        let secrets_path = self.llm.secrets_path.clone();
        let global_online = self.config.providers.global_online;
        let is_cloud_probe = prov.protocol != LlmProtocol::Ollama;
        self.llm.provider_preflight = None;
        self.llm.provider_test_status = SharedString::from(if is_cloud_probe {
            format!("Testing {} & verifying usable models…", prov.name)
        } else {
            format!("Testing {}…", prov.name)
        });
        cx.notify();

        let prov_id = prov.id.clone();
        let prov_for_report = prov.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let res = rt
                .spawn(async move {
                    let api_key = ensure_fresh_oauth_credential(
                        &prov,
                        secrets_path.as_deref(),
                        &secrets_snap,
                        global_online,
                    )
                    .await;
                    let key_hash = api_key_fingerprint(api_key.as_deref());
                    let models =
                        list_provider_models(&prov, api_key.as_deref(), global_online).await?;
                    // For cloud providers with a bounded catalog (<= 30 cleaned models), probe each
                    // candidate against the user's real API key so retired / limit:0 models are hidden.
                    let probe_results = if prov.protocol != LlmProtocol::Ollama
                        && !models.is_empty()
                        && models.len() <= 30
                    {
                        let names: Vec<String> = models.iter().map(|m| m.name.clone()).collect();
                        Some(
                            probe_provider_models_batch(
                                &prov,
                                api_key.as_deref(),
                                global_online,
                                &names,
                                4,
                            )
                            .await,
                        )
                    } else {
                        None
                    };
                    Ok::<_, anyhow::Error>((models, key_hash, probe_results))
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                match res {
                    Ok(Ok((mut models, key_hash, probe_results))) => {
                        let mut hidden_count = 0usize;
                        if let Some(verdicts) = probe_results {
                            let _ = app.store.clear_model_availability(&prov_id, &key_hash);
                            app.llm.unavailable_models.retain(|(p, _)| p != &prov_id);
                            for (mname, outcome, reason) in verdicts {
                                match outcome {
                                    ModelProbeOutcome::Usable => {
                                        let _ = app.store.set_model_availability(
                                            &prov_id, &key_hash, &mname, true, &reason,
                                        );
                                    }
                                    ModelProbeOutcome::Unusable => {
                                        let _ = app.store.set_model_availability(
                                            &prov_id, &key_hash, &mname, false, &reason,
                                        );
                                        app.llm.unavailable_models
                                            .insert((prov_id.clone(), mname.clone()));
                                        models.retain(|m| m.name != mname);
                                        hidden_count += 1;
                                    }
                                    ModelProbeOutcome::Inconclusive => {}
                                }
                            }
                        }
                        if app.llm.active_provider_id == prov_id {
                            for m in &models {
                                if let Some(st) = m.supports_thinking {
                                    app.llm
                                        .thinking_caps_cache
                                        .insert((prov_id.clone(), m.name.clone()), st);
                                }
                                if let Some(sv) = m.supports_vision {
                                    app.llm
                                        .vision_caps_cache
                                        .insert((prov_id.clone(), m.name.clone()), sv);
                                }
                            }
                            app.llm.models = models.clone();
                            let need_pick = app.llm.selected_model.is_empty()
                                || !app.llm.models.iter().any(|m| m.name == app.llm.selected_model);
                            if need_pick
                                && let Some(first) = app.llm.models.first()
                            {
                                app.llm.selected_model = first.name.clone();
                                app.persist_active_session_model();
                                app.apply_model_profile_for_active_model();
                            } else {
                                app.sync_thinking_to_active_model();
                            }
                            app.probe_active_model_thinking_async(cx);
                        }
                        app.llm.provider_preflight = Some(build_provider_preflight_report(
                            &prov_for_report,
                            global_online,
                            Ok(models.len()),
                        ));
                        app.llm.provider_test_status = SharedString::from(if hidden_count > 0 {
                            format!(
                                "Connected • {} usable {} ({hidden_count} unavailable hidden)",
                                models.len(),
                                if models.len() == 1 { "model" } else { "models" }
                            )
                        } else {
                            format!(
                                "Connected • {} {}",
                                models.len(),
                                if models.len() == 1 { "model" } else { "models" }
                            )
                        });
                    }
                    Ok(Err(err)) => {
                        let raw_err = format!("{err}");
                        app.llm.provider_preflight = Some(build_provider_preflight_report(
                            &prov_for_report,
                            global_online,
                            Err(&raw_err),
                        ));
                        app.llm.provider_test_status = SharedString::from(format!("Failed: {raw_err}"));
                    }
                    Err(err) => {
                        let raw_err = format!("{err}");
                        app.llm.provider_preflight = Some(build_provider_preflight_report(
                            &prov_for_report,
                            global_online,
                            Err(&raw_err),
                        ));
                        app.llm.provider_test_status = SharedString::from(format!("Error: {raw_err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }


    pub(crate) fn persist_active_session_model(&mut self) {
        let pid = self.llm.active_provider_id.trim().to_string();
        let model = self.llm.selected_model.trim().to_string();
        if !pid.is_empty() && !model.is_empty() {
            self.llm.session_provider_models
                .insert(pid.clone(), model.clone());
        }
        let _ = self.store.update_session_provider_model(
            &self.active_session_id,
            &pid,
            &model,
        );
        if let Some(s) = self
            .sessions
            .iter_mut()
            .find(|s| s.id == self.active_session_id)
        {
            s.model = model.clone();
            if !pid.is_empty() && !model.is_empty() {
                s.provider_models.insert(pid, model);
            }
        }
    }


    pub(crate) fn switch_active_session_provider(&mut self, provider_id: &str, cx: &mut Context<Self>) {
        let Some(prov) = self.config.providers.find_by_id(provider_id).cloned() else {
            return;
        };
        if !prov.is_local() && !self.config.providers.global_online {
            self.status_text = SharedString::from(format!(
                "Global Online is OFF — toggle Online ON (top-left) to use external provider '{}'",
                prov.name
            ));
            cx.notify();
            return;
        }
        // Persist outgoing provider's selected model for this session before switching away.
        if !self.llm.active_provider_id.is_empty() && !self.llm.selected_model.trim().is_empty() {
            self.persist_active_session_model();
        }
        self.llm.active_provider_id = prov.id.clone();
        self.llm.api_base = prov.base_url.clone();
        self.llm.models.clear();
        // Restore this session's last selected model for the target provider (if previously used).
        self.llm.selected_model = self
            .llm.session_provider_models
            .get(&prov.id)
            .cloned()
            .unwrap_or_default();
        let _ = self.store.update_session_provider(
            &self.active_session_id,
            &prov.id,
            &prov.base_url,
        );
        if let Some(s) = self
            .sessions
            .iter_mut()
            .find(|s| s.id == self.active_session_id)
        {
            s.provider_id = prov.id.clone();
            s.api_base = prov.base_url.clone();
        }
        if !self.llm.selected_model.is_empty() {
            self.persist_active_session_model();
            self.apply_model_profile_for_active_model();
        } else {
            self.sync_thinking_to_active_model();
        }
        self.refresh_models(cx);
        self.probe_active_model_thinking_async(cx);
        self.status_text = SharedString::from(format!(
            "Provider: {} ({})",
            prov.name,
            prov.scope_badge()
        ));
        cx.notify();
    }


    pub(crate) fn refresh_gpu_telemetry(&mut self, cx: &mut Context<Self>) {
        if cfg!(test) {
            return;
        }
        let prov = self.active_llm_provider();
        if prov.protocol != LlmProtocol::Ollama {
            self.llm.gpu_pct = None;
            if self.llm.running_model_ctx.is_some() {
                self.llm.running_model_ctx = None;
                self.llm.param_selects_dirty = true;
            }
            self.llm.gpu_badge = SharedString::from(prov.scope_badge());
            self.llm.gpu_tooltip = SharedString::from(format!(
                "{} ({}) — GPU VRAM telemetry applies to Ollama servers",
                prov.name,
                prov.protocol.label()
            ));
            cx.notify();
            return;
        }
        let api_base = prov.base_url.clone();
        let timeout_secs = prov.timeout_secs;
        let global_online = self.config.providers.global_online;
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let res = rt
                .spawn(async move {
                    enforce_global_online_gate(&api_base, global_online, "Ollama")?;
                    let client = OllamaClient::with_timeout(api_base, timeout_secs)?;
                    client.list_running_models().await
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                match res {
                    Ok(Ok(running)) if !running.is_empty() => {
                        let m = running
                            .iter()
                            .find(|m| m.name == app.llm.selected_model)
                            .unwrap_or(&running[0]);
                        let pct = m.gpu_pct();
                        let vram_gb = (m.size_vram_bytes as f64) / 1_073_741_824.0;
                        let total_gb = (m.size_bytes as f64) / 1_073_741_824.0;
                        app.llm.gpu_pct = Some(pct);
                        if app.llm.running_model_ctx != m.context_length {
                            app.llm.running_model_ctx = m.context_length;
                            app.llm.param_selects_dirty = true;
                        }
                        app.llm.gpu_badge = SharedString::from(format!("GPU {pct}%"));
                        let ctx_part = m
                            .context_length
                            .map(|c| format!(" • ctx {c}"))
                            .unwrap_or_default();
                        app.llm.gpu_tooltip = SharedString::from(format!(
                            "{} • {vram_gb:.1}G / {total_gb:.1}G VRAM ({pct}% GPU){ctx_part} — click to refresh",
                            m.name
                        ));
                    }
                    _ => {
                        app.llm.gpu_pct = None;
                        if app.llm.running_model_ctx.is_some() {
                            app.llm.running_model_ctx = None;
                            app.llm.param_selects_dirty = true;
                        }
                        app.llm.gpu_badge = SharedString::from("GPU --");
                        app.llm.gpu_tooltip = SharedString::from(
                            "No model loaded in Ollama — click to refresh (/api/ps)",
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }


    pub(crate) fn retry_failed_turn_by_id(
        &mut self,
        turn_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.llm.busy {
            self.status_text = SharedString::from("Wait for generation to finish before retrying");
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
        self.send_prompt_from_text(target.content, false, window, cx);
    }


    pub(crate) fn retry_turn_with_thinking_off(
        &mut self,
        turn_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.llm.busy {
            self.status_text = SharedString::from("Wait for generation to finish before retrying");
            cx.notify();
            return;
        }
        self.llm.session_thinking_pref = false;
        self.llm.thinking_enabled = false;
        self.persist_session_toggles();
        self.retry_failed_turn_by_id(turn_id, window, cx);
    }

    pub(crate) fn retry_turn_with_rep_one(
        &mut self,
        turn_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.llm.busy {
            self.status_text = SharedString::from("Wait for generation to finish before retrying");
            cx.notify();
            return;
        }
        self.llm.repeat_penalty = Some(1.0);
        self.llm.param_selects_dirty = true;
        self.persist_model_params();
        self.retry_failed_turn_by_id(turn_id, window, cx);
    }

    pub(crate) fn retry_turn_on_local(
        &mut self,
        turn_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.llm.busy {
            self.status_text = SharedString::from("Wait for generation to finish before retrying");
            cx.notify();
            return;
        }
        let Some(local_id) = self
            .config
            .providers
            .llm
            .iter()
            .find(|p| p.is_local())
            .map(|p| p.id.clone())
        else {
            self.status_text =
                SharedString::from("No local/LAN LLM provider configured in Providers (Alt+A)");
            cx.notify();
            return;
        };
        self.switch_active_session_provider(&local_id, cx);
        if self.llm.selected_model.trim().is_empty() {
            self.status_text = SharedString::from(
                "Switched to Local provider — select a model then click Retry",
            );
            cx.notify();
            return;
        }
        self.retry_failed_turn_by_id(turn_id, window, cx);
    }


    pub(crate) fn dismiss_failed_turn_by_id(
        &mut self,
        user_turn_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.llm.busy {
            return;
        }
        let sid = self.active_session_id.clone();
        if self
            .store
            .delete_entry_by_user_turn_id(&sid, user_turn_id)
            .is_ok()
        {
            self.turns = self.store.list_turns(&sid).unwrap_or_default();
            self.sync_results_views(Some(window), cx);
            self.status_text = SharedString::from("Dismissed failed entry");
            cx.notify();
        }
    }


    pub(crate) fn compact_session(&mut self, cx: &mut Context<Self>) {
        if self.llm.busy {
            self.status_text = SharedString::from("Wait for generation to finish before compacting");
            cx.notify();
            return;
        }
        const KEEP_RECENT: usize = 4;
        if self.turns.len() <= KEEP_RECENT + 1 {
            self.status_text = SharedString::from(
                "Need at least 6 messages in the session to compact older context",
            );
            cx.notify();
            return;
        }
        let model = self.llm.selected_model.clone();
        if model.is_empty() {
            self.status_text = SharedString::from("Select a model before compacting");
            cx.notify();
            return;
        }

        let split_at = self.turns.len() - KEEP_RECENT;
        let older_turns: Vec<TurnRecord> = self.turns[..split_at]
            .iter()
            .enumerate()
            .filter(|(idx, t)| {
                t.role != "error"
                    && !(t.role == "user"
                        && self.turns[..split_at]
                            .get(*idx + 1)
                            .is_some_and(|n| n.role == "error"))
            })
            .map(|(_, t)| t.clone())
            .collect();
        let msgs = build_compaction_messages(&older_turns);
        let session_id = self.active_session_id.clone();
        let prov = self.active_llm_provider();
        let api_key = self.active_llm_api_key(&prov);
        let global_online = self.config.providers.global_online;
        if let Err(err) = enforce_global_online_gate(&prov.base_url, global_online, &prov.name) {
            self.status_text = SharedString::from(err.to_string());
            cx.notify();
            return;
        }
        let chat_opts = ChatOptions {
            num_ctx: self.llm.ctx_override,
            temperature: Some(0.2),
            repeat_penalty: None,
            ..Default::default()
        };
        let rt = self.rt.clone();

        self.llm.busy = true;
        self.llm.compacting = true;
        self.prompt.editing_turn = None;
        self.status_text = SharedString::from(format!(
            "Compacting {} earlier messages with {model}…",
            older_turns.len()
        ));
        cx.notify();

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

            let _ = this.update(cx, |app, cx| {
                app.llm.busy = false;
                app.llm.compacting = false;
                match res {
                    Ok(Ok(summary)) if !summary.trim().is_empty() => {
                        match app
                            .store
                            .compact_session_turns(&session_id, KEEP_RECENT, &summary)
                        {
                            Ok(n) => {
                                if app.active_session_id == session_id {
                                    app.turns =
                                        app.store.list_turns(&session_id).unwrap_or_default();
                                    app.results.thinking_overrides.clear();
                                    app.results.error_details_expanded.clear();
                                    app.results.render_prompt_expanded.clear();
                                    app.results.edit_blocks_expanded.clear();
                                    app.results.pending_validator_repairs.clear();
                                    app.llm.last_prompt_tokens = None;
                                    app.sync_results_views(None, cx);
                                }
                                app.status_text = SharedString::from(format!(
                                    "Compacted {n} earlier messages into context summary"
                                ));
                            }
                            Err(err) => {
                                app.status_text =
                                    SharedString::from(format!("Compact save failed: {err}"));
                            }
                        }
                    }
                    Ok(Ok(_)) => {
                        app.status_text = SharedString::from("Compaction returned empty summary");
                    }
                    Ok(Err(err)) => {
                        app.status_text = SharedString::from(format!("Compact failed: {err}"));
                    }
                    Err(err) => {
                        app.status_text = SharedString::from(format!("Compact task error: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }


    pub(crate) fn save_api_base(&mut self, fetch_models: bool, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self
            .llm.api_input
            .read(cx)
            .value()
            .trim()
            .trim_end_matches('/')
            .to_string();
        if raw.is_empty() {
            self.status_text = SharedString::from("API URL cannot be empty");
            cx.notify();
            return;
        }
        self.llm.api_base = raw.clone();
        self.llm.api_input.update(cx, |inp, cx| {
            inp.set_value(raw.clone(), window, cx);
        });
        let _ = self
            .store
            .update_session_api_base(&self.active_session_id, &self.llm.api_base);
        if let Some(s) = self
            .sessions
            .iter_mut()
            .find(|s| s.id == self.active_session_id)
        {
            s.api_base = self.llm.api_base.clone();
        }
        self.persist_config();
        self.status_text = SharedString::from(format!("Saved API URL: {}", self.llm.api_base));
        if fetch_models {
            self.refresh_models(cx);
        } else {
            cx.notify();
        }
    }


    pub(crate) fn preload_model(&mut self, cx: &mut Context<Self>) {
        if self.llm.selected_model.is_empty() {
            self.status_text = SharedString::from("Select a model before preloading");
            cx.notify();
            return;
        }
        let prov = self.active_llm_provider();
        if prov.protocol != LlmProtocol::Ollama {
            self.status_text = SharedString::from(format!(
                "Preload into VRAM applies to Ollama providers (active: {})",
                prov.name
            ));
            cx.notify();
            return;
        }
        let global_online = self.config.providers.global_online;
        if self.is_model_online_only(&self.llm.selected_model) {
            self.status_text = SharedString::from(if global_online {
                format!(
                    "'{}' is an online-only cloud model — no local VRAM preload needed",
                    self.llm.selected_model
                )
            } else {
                format!(
                    "Global Online is OFF — toggle Online ON (top-left) to use online-only model '{}'",
                    self.llm.selected_model
                )
            });
            cx.notify();
            return;
        }
        if let Err(err) = enforce_global_online_gate(&prov.base_url, global_online, &prov.name) {
            self.status_text = SharedString::from(err.to_string());
            cx.notify();
            return;
        }
        let api_base = prov.base_url.clone();
        let timeout_secs = prov.timeout_secs;
        let model = self.llm.selected_model.clone();
        let ctx_override = self.llm.ctx_override;
        let rt = self.rt.clone();
        self.status_text = SharedString::from(format!("Preloading {model} into VRAM…"));
        cx.notify();

        cx.spawn(async move |this, cx| {
            let model_for_net = model.clone();
            let res = rt
                .spawn(async move {
                    let client = OllamaClient::with_timeout(api_base, timeout_secs)?;
                    client.preload_model(&model_for_net, ctx_override).await
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                match res {
                    Ok(Ok(())) => {
                        app.status_text = SharedString::from(format!("Loaded {model} into VRAM"));
                        app.refresh_gpu_telemetry(cx);
                    }
                    Ok(Err(err)) => {
                        app.status_text = SharedString::from(format!("Preload failed: {err}"));
                    }
                    Err(err) => {
                        app.status_text = SharedString::from(format!("Task error: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }


    /// Handles a local-validator failure on an assistant turn:
    /// - Local/LAN providers: silently runs a single 1-shot repair (capped at 1, cancellable via Esc/Ctrl+.).
    /// - External (paid) providers: never auto-spends tokens — stores the exact error and surfaces
    ///   a 1-click `[↻ Retry Repair]` action in Results so the user controls any retry.
    pub(crate) fn handle_turn_validator_repair(
        &mut self,
        mut repair: PendingValidatorRepair,
        turn_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let tid = turn_id
            .or_else(|| {
                self.turns
                    .iter()
                    .rev()
                    .find(|t| t.role == "assistant")
                    .map(|t| t.id.clone())
            })
            .unwrap_or_default();
        repair.turn_id = tid.clone();

        let prov = self.active_llm_provider();
        if prov.is_local() && !cfg!(test) {
            self.run_validator_repair_once(repair, true, cx);
        } else {
            let rel = repair.rel_path.clone();
            let err = repair.error_msg.clone();
            if !tid.is_empty() {
                self.results.pending_validator_repairs.insert(tid, repair);
            }
            self.status_text = SharedString::from(format!(
                "Validation error ({rel}): {err} — click [↻ Retry Repair] in Results"
            ));
            self.sync_results_views(None, cx);
            cx.notify();
        }
    }


    /// Executes a single, strictly bounded (1/1) local-validator repair request against the active
    /// LLM provider, sending ONLY the exact `L{line}:{col}` error + offending block.
    pub(crate) fn run_validator_repair_once(
        &mut self,
        repair: PendingValidatorRepair,
        is_auto: bool,
        cx: &mut Context<Self>,
    ) {
        let prov = self.active_llm_provider();
        if let Err(err) = enforce_global_online_gate(
            &prov.base_url,
            self.config.providers.global_online,
            &prov.name,
        ) {
            self.status_text = SharedString::from(err.to_string());
            cx.notify();
            return;
        }
        let model = self.llm.selected_model.trim().to_string();
        if model.is_empty() {
            self.status_text = SharedString::from("Select a model before retrying repair");
            cx.notify();
            return;
        }

        let mut repair_prompt = build_validator_repair_prompt(
            &repair.rel_path,
            repair.target.as_deref(),
            repair.kind.block_tag(),
            &repair.error_msg,
            &repair.failed_block,
        );
        if let Some(ref up) = repair.user_prompt {
            repair_prompt = format!("Original user request:\n{up}\n\n{repair_prompt}");
        }
        if let Some(ref live_ctx) = repair.live_context {
            repair_prompt = format!("{live_ctx}\n\n{repair_prompt}");
        }
        let messages = vec![
            ChatMessage::text(
                "system",
                "You are repairing a single syntax or schema error in a Jinrai structured edit block. Return ONLY the single corrected fenced block with no extra commentary.",
            ),
            ChatMessage::text("user", repair_prompt),
        ];

        let cancel = Arc::new(AtomicBool::new(false));
        self.llm.busy = true;
        self.llm.cancel_flag = Some(cancel.clone());
        self.status_text = SharedString::from(if is_auto {
            format!("Repairing syntax error (1/1) for {}…", repair.rel_path)
        } else {
            format!("Retrying repair (1/1) for {}…", repair.rel_path)
        });
        cx.notify();

        let mut chat_opts = self.effective_chat_options(&prov);
        // Phase 1.4C: Deterministic temperature=0.0 + protocol-level JSON Schema constrained
        // decoding for TablePatch validator repairs across Ollama, OpenAI-Compat, and Gemini!
        chat_opts.temperature = Some(0.0);
        if repair.kind == ValidatorRepairKind::TablePatch {
            chat_opts.structured_schema = Some(table_patch_json_schema());
            chat_opts.structured_schema_name = Some("jinrai_table_patch".to_string());
        }
        let secrets_snap = self.llm.secrets.clone();
        let secrets_path = self.llm.secrets_path.clone();
        let global_online = self.config.providers.global_online;
        let rt = self.rt.clone();
        let (tx, mut rx) = mpsc::unbounded_channel::<StreamDelta>();
        let model_for_net = model.clone();

        rt.spawn(async move {
            let api_key = ensure_fresh_oauth_credential(
                &prov,
                secrets_path.as_deref(),
                &secrets_snap,
                global_online,
            )
            .await;
            if cancel.load(Ordering::SeqCst) {
                let _ = tx.send(StreamDelta::Cancelled);
                return;
            }
            stream_provider_chat(
                &prov,
                api_key.as_deref(),
                global_online,
                model_for_net,
                messages,
                Some(false),
                chat_opts,
                cancel,
                tx,
            )
            .await;
        });

        cx.spawn(async move |this, cx| {
            let mut acc = String::new();
            let mut cancelled = false;
            let mut err_msg: Option<String> = None;
            while let Some(delta) = rx.recv().await {
                match delta {
                    StreamDelta::Content(c) => acc.push_str(&c),
                    StreamDelta::Thinking(_) => {}
                    StreamDelta::Cancelled => {
                        cancelled = true;
                        break;
                    }
                    StreamDelta::Error(e) => {
                        err_msg = Some(e);
                        break;
                    }
                    StreamDelta::Done { .. } => break,
                }
            }
            let _ = this.update(cx, |app, cx| {
                app.llm.busy = false;
                app.llm.cancel_flag = None;
                if let Some(err) = err_msg {
                    if !repair.turn_id.is_empty() {
                        app.results.pending_validator_repairs
                            .insert(repair.turn_id.clone(), repair.clone());
                    }
                    app.status_text = SharedString::from(format!("Repair failed: {err}"));
                    app.sync_results_views(None, cx);
                    cx.notify();
                    return;
                }
                if cancelled {
                    if !repair.turn_id.is_empty() {
                        app.results.pending_validator_repairs
                            .insert(repair.turn_id.clone(), repair.clone());
                    }
                    app.status_text = SharedString::from("Repair cancelled");
                    app.sync_results_views(None, cx);
                    cx.notify();
                    return;
                }

                let norm = normalize_assistant_output(&acc, "");
                let fallback_rel = Some(repair.rel_path.as_str());
                let (repaired_ok, next_failure) = match repair.kind {
                    ValidatorRepairKind::StructuredSplice => {
                        let splices = extract_structured_splices(&norm.content, fallback_rel);
                        if splices.is_empty() {
                            (
                                false,
                                Some(PendingValidatorRepair {
                                    error_msg: "Repair reply did not contain a `jinrai-splice` block"
                                        .to_string(),
                                    failed_block: norm.content.clone(),
                                    ..repair.clone()
                                }),
                            )
                        } else {
                            let fail = app.propose_or_apply_structured_splices(splices, cx);
                            (fail.is_none(), fail)
                        }
                    }
                    ValidatorRepairKind::TablePatch => {
                        let wrapped_reply = normalize_structured_table_patch_reply(&norm.content);
                        let patches = extract_table_patches(&wrapped_reply, fallback_rel);
                        if patches.is_empty() {
                            let parse_err = extract_table_patch_errors(&wrapped_reply, fallback_rel)
                                .into_iter()
                                .next();
                            let err_text = parse_err
                                .as_ref()
                                .map(|e| e.error_message.clone())
                                .unwrap_or_else(|| {
                                    "Repair reply did not contain a valid `jinrai-table` block"
                                        .to_string()
                                });
                            let failed_blk = parse_err
                                .map(|e| e.raw_block)
                                .unwrap_or_else(|| wrapped_reply.clone());
                            (
                                false,
                                Some(PendingValidatorRepair {
                                    error_msg: err_text,
                                    failed_block: failed_blk,
                                    ..repair.clone()
                                }),
                            )
                        } else {
                            let fail = app.propose_or_apply_table_patches(patches, cx);
                            (fail.is_none(), fail)
                        }
                    }
                };

                if repaired_ok {
                    app.results.pending_validator_repairs.remove(&repair.turn_id);
                    // Replace the poisoned/malformed assistant turn in SQLite & Results with the
                    // clean repaired block so broken XML never lingers in chat history!
                    if !repair.turn_id.is_empty() && !norm.content.trim().is_empty() {
                        let _ = app
                            .store
                            .update_turn_content(&repair.turn_id, &norm.content);
                        if let Some(t) = app.turns.iter_mut().find(|t| t.id == repair.turn_id) {
                            t.content = norm.content.clone();
                        }
                    }
                    app.status_text = SharedString::from(format!(
                        "Repaired syntax error (1/1) for {} — review diff (Alt+Y Approve • Alt+N Reject)",
                        repair.rel_path
                    ));
                } else if let Some(mut next_fail) = next_failure {
                    next_fail.turn_id = repair.turn_id.clone();
                    let err_txt = next_fail.error_msg.clone();
                    if !repair.turn_id.is_empty() {
                        app.results.pending_validator_repairs
                            .insert(repair.turn_id.clone(), next_fail);
                    }
                    app.status_text = SharedString::from(format!(
                        "Repair (1/1) still invalid: {err_txt}"
                    ));
                }
                app.sync_results_views(None, cx);
                cx.notify();
            });
        })
        .detach();
    }


    pub(crate) fn send_direct_search_from_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.llm.busy {
            return;
        }
        if !self.llm.online_enabled {
            self.status_text = SharedString::from(
                "Enable Search (Ctrl+Shift+W) first for direct web search (Ctrl+Shift+Enter)",
            );
            cx.notify();
            return;
        }
        let raw = self.prompt.input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            return;
        }
        let prefixed = if raw.starts_with("/search-web ") {
            raw
        } else {
            format!("/search-web {raw}")
        };
        self.prompt.input.update(cx, |inp, cx| {
            inp.set_value(prefixed, window, cx);
        });
        self.send_prompt(window, cx);
    }


    pub(crate) fn refresh_models(&mut self, cx: &mut Context<Self>) {
        let prov = self.active_llm_provider();
        // Smart Keep-Warm VRAM: automatically release any ComfyUI model Kōbō kept hot on LAN/local
        // before Ollama loads its LLM weights!
        if is_local_or_lan_url(&prov.base_url) {
            self.kobo_flush_warm_vram_if_needed("Ollama chat", cx);
        }
        let secrets_snap = self.llm.secrets.clone();
        let secrets_path = self.llm.secrets_path.clone();
        let global_online = self.config.providers.global_online;
        if let Err(err) = enforce_global_online_gate(&prov.base_url, global_online, &prov.name) {
            self.llm.models.clear();
            self.status_text = SharedString::from(err.to_string());
            cx.notify();
            return;
        }
        if cfg!(test) {
            return;
        }
        let expected_session_id = self.active_session_id.clone();
        let prov_id_for_filter = prov.id.clone();
        let prov_name = prov.name.clone();
        let prov_for_probe = prov.clone();
        let rt = self.rt.clone();
        let rt_for_probe = self.rt.clone();
        self.status_text = SharedString::from(format!("Connecting to {prov_name}…"));
        cx.notify();

        cx.spawn(async move |this, cx| {
            let result = rt
                .spawn(async move {
                    let api_key = ensure_fresh_oauth_credential(
                        &prov,
                        secrets_path.as_deref(),
                        &secrets_snap,
                        global_online,
                    )
                    .await;
                    let models =
                        list_provider_models(&prov, api_key.as_deref(), global_online).await?;
                    Ok::<_, anyhow::Error>((models, api_key))
                })
                .await;

            let probe_plan: Option<(Vec<String>, Option<String>, String, usize)> = this
                .update(cx, |app, cx| {
                    // Drop stale responses if user switched sessions or providers while connecting.
                    if app.active_session_id != expected_session_id
                        || app.llm.active_provider_id != prov_id_for_filter
                    {
                        return None;
                    }
                    match result {
                        Ok(Ok((mut models, api_key))) => {
                            let key_hash = api_key_fingerprint(api_key.as_deref());
                            let cached_avail = app
                                .store
                                .list_model_availability(&prov_id_for_filter, &key_hash)
                                .unwrap_or_default();
                            let before_len = models.len();
                            models.retain(|m| {
                                !app.llm.unavailable_models
                                    .contains(&(prov_id_for_filter.clone(), m.name.clone()))
                                    && cached_avail.get(&m.name) != Some(&false)
                            });
                            let hidden_so_far = before_len.saturating_sub(models.len());

                            // On Gemini, auto-probe unverified candidate models ONCE per API key
                            // so retired / limit:0 catalog entries are removed automatically and
                            // cached in SQLite (subsequent restarts/switches make 0 probe calls!).
                            let unverified: Vec<String> =
                                if prov_for_probe.protocol == LlmProtocol::Gemini
                                    && api_key.is_some()
                                {
                                    models
                                        .iter()
                                        .filter(|m| !cached_avail.contains_key(&m.name))
                                        .take(24)
                                        .map(|m| m.name.clone())
                                        .collect()
                                } else {
                                    Vec::new()
                                };

                            let count = models.len();
                            let remembered = app
                                .llm.session_provider_models
                                .get(&prov_id_for_filter)
                                .cloned()
                                .filter(|m| !m.is_empty());
                            let desired = if !app.llm.selected_model.is_empty() {
                                Some(app.llm.selected_model.clone())
                            } else {
                                remembered
                            };
                            let resolved = desired
                                .filter(|d| models.is_empty() || models.iter().any(|m| m.name == *d))
                                .or_else(|| models.first().map(|m| m.name.clone()));
                            if let Some(chosen) = resolved {
                                let model_changed = app.llm.selected_model != chosen;
                                let changed = model_changed
                                    || app.llm.session_provider_models.get(&prov_id_for_filter)
                                        != Some(&chosen);
                                app.llm.selected_model = chosen;
                                if changed {
                                    app.persist_active_session_model();
                                }
                                if model_changed {
                                    app.apply_model_profile_for_active_model();
                                }
                            }
                            for m in &models {
                                if let Some(st) = m.supports_thinking {
                                    app.llm
                                        .thinking_caps_cache
                                        .insert((prov_id_for_filter.clone(), m.name.clone()), st);
                                }
                                if let Some(sv) = m.supports_vision {
                                    app.llm
                                        .vision_caps_cache
                                        .insert((prov_id_for_filter.clone(), m.name.clone()), sv);
                                }
                            }
                            app.llm.models = models;
                            app.sync_thinking_to_active_model();
                            app.probe_active_model_thinking_async(cx);
                            app.refresh_gpu_telemetry(cx);
                            if !unverified.is_empty() {
                                app.status_text = SharedString::from(format!(
                                    "{prov_name}: verifying {} {} for your API key…",
                                    unverified.len(),
                                    if unverified.len() == 1 {
                                        "model"
                                    } else {
                                        "models"
                                    }
                                ));
                                cx.notify();
                                return Some((unverified, api_key, key_hash, hidden_so_far));
                            }
                            app.status_text = SharedString::from(if hidden_so_far > 0 {
                                format!(
                                    "{prov_name} ready • {count} usable {} ({hidden_so_far} unavailable hidden)",
                                    if count == 1 { "model" } else { "models" }
                                )
                            } else {
                                format!(
                                    "{prov_name} ready • {count} {}",
                                    if count == 1 { "model" } else { "models" }
                                )
                            });
                        }
                        Ok(Err(err)) => {
                            app.status_text =
                                SharedString::from(format!("{prov_name} offline: {err}"));
                        }
                        Err(join_err) => {
                            app.status_text = SharedString::from(format!("Task error: {join_err}"));
                        }
                    }
                    cx.notify();
                    None
                })
                .ok()
                .flatten();

            if let Some((to_probe, api_key, key_hash, mut hidden_total)) = probe_plan {
                let verdicts = rt_for_probe
                    .spawn(async move {
                        probe_provider_models_batch(
                            &prov_for_probe,
                            api_key.as_deref(),
                            global_online,
                            &to_probe,
                            4,
                        )
                        .await
                    })
                    .await
                    .unwrap_or_default();

                let _ = this.update(cx, |app, cx| {
                    for (mname, outcome, reason) in &verdicts {
                        match outcome {
                            ModelProbeOutcome::Usable => {
                                let _ = app.store.set_model_availability(
                                    &prov_id_for_filter,
                                    &key_hash,
                                    mname,
                                    true,
                                    reason,
                                );
                            }
                            ModelProbeOutcome::Unusable => {
                                let _ = app.store.set_model_availability(
                                    &prov_id_for_filter,
                                    &key_hash,
                                    mname,
                                    false,
                                    reason,
                                );
                                app.llm.unavailable_models
                                    .insert((prov_id_for_filter.clone(), mname.clone()));
                                hidden_total += 1;
                            }
                            ModelProbeOutcome::Inconclusive => {}
                        }
                    }
                    if app.active_session_id != expected_session_id
                        || app.llm.active_provider_id != prov_id_for_filter
                    {
                        return;
                    }
                    app.llm.models.retain(|m| {
                        !app.llm.unavailable_models
                            .contains(&(prov_id_for_filter.clone(), m.name.clone()))
                    });
                    if !app.llm.selected_model.is_empty()
                        && !app.llm.models.iter().any(|m| m.name == app.llm.selected_model)
                        && let Some(first) = app.llm.models.first()
                    {
                        app.llm.selected_model = first.name.clone();
                        app.persist_active_session_model();
                        app.apply_model_profile_for_active_model();
                        app.probe_active_model_thinking_async(cx);
                    }
                    let count = app.llm.models.len();
                    app.status_text = SharedString::from(if hidden_total > 0 {
                        format!(
                            "{prov_name} ready • {count} usable {} ({hidden_total} unavailable hidden)",
                            if count == 1 { "model" } else { "models" }
                        )
                    } else {
                        format!(
                            "{prov_name} ready • {count} {}",
                            if count == 1 { "model" } else { "models" }
                        )
                    });
                    cx.notify();
                });
            }
        })
        .detach();
    }


    pub(crate) fn stop_generation(&mut self, cx: &mut Context<Self>) {
        let mut stopped_llm = false;
        if let Some(flag) = &self.llm.cancel_flag {
            flag.store(true, Ordering::Relaxed);
            stopped_llm = true;
        }
        let stopped_kobo_vision = self.kobo_stop_vision(cx);
        let stopped_comfy = self.stop_comfy_generation(cx);
        if stopped_llm || stopped_kobo_vision {
            self.status_text = SharedString::from(if stopped_comfy {
                "Stopping generation & ComfyUI queue…"
            } else if stopped_kobo_vision && !stopped_llm {
                "Stopped Kōbō Vision analysis"
            } else {
                "Stopping generation…"
            });
            cx.notify();
        }
    }


    pub(crate) fn run_pic_lookup(
        &mut self,
        query: String,
        in_place_user_turn_id: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.llm.busy {
            return;
        }
        if !self.llm.online_enabled {
            self.status_text =
                SharedString::from("Enable Search (Ctrl+Shift+W) first to use /search-picture");
            cx.notify();
            return;
        }
        let clean = query.trim().to_string();
        if clean.is_empty() {
            self.status_text = SharedString::from("Usage: /search-picture <subject>");
            cx.notify();
            return;
        }
        let session_id = self.active_session_id.clone();
        let stored_user = format!("/search-picture {clean}");
        if let Some(ref uid) = in_place_user_turn_id {
            let _ = self.store.update_turn_content(uid, &stored_user);
            self.turns = self.store.list_turns(&session_id).unwrap_or_default();
            self.sync_results_views(Some(window), cx);
        } else if let Ok(turn) = self
            .store
            .append_turn(&session_id, "user", &stored_user, "", "")
        {
            self.turns.push(turn);
            self.sync_results_views(Some(window), cx);
        }

        self.llm.busy = true;
        self.status_text = SharedString::from(format!("Searching Wikipedia/Wikimedia for '{clean}'…"));
        cx.notify();

        let rt = self.rt.clone();
        let thumbs_dir = self
            .thumbs_dir
            .clone()
            .or_else(|| default_thumbs_cache_dir().ok());
        let thumb_px = self.config.comfyui.thumb_px.clamp(128, 768);
        cx.spawn(async move |this, cx| {
            let res = rt
                .spawn(async move {
                    let client = OnlineClient::new()?;
                    let mut photos = client.fetch_wikimedia_photos(&clean, 4).await?;
                    if let Some(ref cache_dir) = thumbs_dir {
                        client
                            .download_wikimedia_thumbnails(&mut photos, cache_dir, thumb_px)
                            .await;
                    }
                    Ok::<Vec<WikimediaPhoto>, anyhow::Error>(photos)
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.llm.busy = false;
                app.llm.compacting = false;
                match res {
                    Ok(Ok(photos)) => {
                        let count = photos.len();
                        let has_thumbs = photos.iter().any(|p| p.local_path.is_some());
                        let md = format_wikimedia_photos_markdown(&query, &photos);
                        if let Some(ref uid) = in_place_user_turn_id {
                            let _ = app.store.replace_assistant_reply_for_user_turn(
                                &session_id,
                                uid,
                                &md,
                                "",
                                "Wikimedia",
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
                            "Wikimedia",
                        ) {
                            app.turns.push(turn);
                        }
                        app.sync_results_views(None, cx);
                        app.status_text = SharedString::from(if has_thumbs && !app.results.images_enabled {
                            format!(
                                "Found {count} photo(s) — enable Images (Ctrl+Shift+I) to view inline thumbnails"
                            )
                        } else {
                            format!("Found {count} real photo(s) on Wikipedia/Wikimedia")
                        });
                    }
                    Ok(Err(err)) => {
                        app.status_text = SharedString::from(format!("Photo lookup error: {err}"));
                    }
                    Err(join_err) => {
                        app.status_text = SharedString::from(format!("Task error: {join_err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }


    /// Phase 1.4C: Single pure turn router shared by BOTH the pre-send Intent Pill /
    /// Send Button UI and `send_prompt_from_text()` so preview and execution never diverge.
    pub(crate) fn route_live_turn(
        &self,
        prompt: &str,
        override_mode: IntentOverride,
    ) -> TurnRoute {
        let active_wf = self
            .active_comfy_workflow_summary()
            .map(|w| w.stem);
        let active_img_str = self
            .comfy
            .active_image
            .as_ref()
            .map(|p| p.to_string_lossy().to_string());
        let caps = self.active_provider_capabilities();
        let req = RouteInput {
            prompt,
            override_mode,
            table_editor_active: self.doc.active_table_editor.is_some(),
            file_editor_active: self.workspace.editing_file.is_some(),
            staged_edit_image: self.comfy.editing_source_image.is_some(),
            staged_pose_images: !self.comfy.posing_source_images.is_empty(),
            workspace_attached: self.workspace.dir.is_some(),
            doc_col_open: self.layout.doc_col_open,
            active_doc: self.workspace.active_doc.as_deref(),
            workspace_files: &self.workspace.files,
            diffusion_enabled: self.comfy.diffusion_enabled,
            online_enabled: self.llm.online_enabled,
            active_comfy_prompt: self.comfy.active_prompt.as_deref(),
            active_comfy_workflow: active_wf.as_deref(),
            comfy_workflows: &self.comfy.workflows,
            known_comfy_images: &self.prompt.cached_comfy_images,
            session_images: &self.prompt.session_images,
            active_image: active_img_str.as_deref(),
            staged_vision_count: self.prompt.vision_images.len(),
            model_supports_vision: caps.supports_vision,
        };
        route_turn(&req)
    }

    pub(crate) fn send_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // In Prompt Table Editor or File-Editor mode, Ctrl+Enter commits straight to disk!
        if self.doc.active_table_editor.is_some() {
            if !self.llm.busy {
                self.save_table_editor_to_disk(true, Some(window), cx);
            }
            return;
        }
        if self.workspace.editing_file.is_some() {
            if self.llm.busy {
                return;
            }
            // Safety guard: never overwrite an XML/JSON/YAML/MD file with a single-line Jinrai
            // slash command (e.g. `/yank ...` or `/go ...`) typed while still in snippet/file edit mode!
            let raw_buf = self.prompt.input.read(cx).value().to_string();
            let trimmed_buf = raw_buf.trim();
            if !trimmed_buf.contains('\n') && parse_slash_command(trimmed_buf).is_some() {
                let cmd_text = trimmed_buf.to_string();
                let prev_doc = self.workspace.editing_file.take();
                self.workspace.editing_snippet = None;
                self.workspace.edit_original_content.clear();
                self.workspace.edit_saved_draft.clear();
                if let Some(rel) = prev_doc {
                    self.open_workspace_doc(&rel, Some(window), cx);
                }
                self.send_prompt_from_text(cmd_text, true, window, cx);
                return;
            }
            self.save_ws_file_from_prompt(true, false, window, cx);
            return;
        }
        // Phase 1.4B: If a command is armed in the Unified Hairline Action Row, dispatch it
        // cleanly using the pure unquoted Prompt prose + typed Action Row parameters.
        if self.prompt.armed_action.is_some() {
            self.execute_armed_action(window, cx);
            return;
        }
        // In Image Edit mode (source image attached above Prompt), Ctrl+Enter ALWAYS dispatches
        // directly to ComfyUI Image Edit with ZERO LLM involvement — even if LLM is busy —
        // unless the user typed an unrelated slash command (like `/help` or `/model`).
        if let Some(edit_src) = self.comfy.editing_source_image.clone() {
            let raw = self.prompt.input.read(cx).value().trim().to_string();
            if raw.is_empty() {
                self.status_text = SharedString::from("Type an edit instruction for Image Edit");
                cx.notify();
                return;
            }
            if let Some((spec, _)) = parse_slash_command(&raw) {
                if spec.cmd == "/create-image" {
                    match parse_comfy_multiline_command(&raw, "/create-image", &self.comfy.workflows) {
                        Ok(p) => {
                            self.dispatch_edit_image_from_prompt(edit_src, p.body, window, cx);
                        }
                        Err(err) => {
                            self.status_text = SharedString::from(err.display_message());
                            cx.notify();
                        }
                    }
                    return;
                }
                // Other slash commands (/help, /model, /edit-image, /upscale-image, etc.) fall through normally.
            } else {
                self.dispatch_edit_image_from_prompt(edit_src, raw, window, cx);
                return;
            }
        }
        // In Image Pose mode (subject reference image(s) attached above Prompt), Ctrl+Enter
        // dispatches plain text (or `/create-image`) directly to ComfyUI Pose with `{SUBJECT}` safety net,
        // while other slash commands (`/draft-prompt`, `/pose-image`, `/describe`, etc.) fall through.
        if !self.comfy.posing_source_images.is_empty() {
            let pose_srcs = self.comfy.posing_source_images.clone();
            let raw = self.prompt.input.read(cx).value().trim().to_string();
            if raw.is_empty() {
                self.status_text = SharedString::from(
                    "Type a pose scene prompt (write SUBJECT in ALL CAPS, or it will be auto-prepended)",
                );
                cx.notify();
                return;
            }
            if let Some((spec, _)) = parse_slash_command(&raw) {
                if spec.cmd == "/create-image" {
                    match parse_comfy_multiline_command(&raw, "/create-image", &self.comfy.workflows) {
                        Ok(p) => {
                            self.dispatch_pose_image_from_prompt(
                                pose_srcs,
                                p.body,
                                p.overrides,
                                window,
                                cx,
                            );
                        }
                        Err(err) => {
                            self.status_text = SharedString::from(err.display_message());
                            cx.notify();
                        }
                    }
                    return;
                }
            } else {
                self.dispatch_pose_image_from_prompt(
                    pose_srcs,
                    raw,
                    RenderOverrides::default(),
                    window,
                    cx,
                );
                return;
            }
        }
        if self.llm.busy {
            return;
        }
        let prompt = self.prompt.input.read(cx).value().trim().to_string();
        self.send_prompt_from_text(prompt, true, window, cx);
    }


    pub(crate) fn send_prompt_from_text(
        &mut self,
        mut prompt: String,
        clear_main_prompt: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.llm.busy {
            return;
        }
        prompt = prompt.trim().to_string();
        let has_staged_vision = !self.prompt.vision_images.is_empty();
        if prompt.is_empty() && !has_staged_vision {
            return;
        }
        if prompt.is_empty() && has_staged_vision {
            prompt = "Describe this image.".to_string();
        }
        self.clear_prompt_transient_ui();

        let Some(SlashPromptPrep {
            force_ws_write,
            mut auto_render_after_draw,
            auto_render_mood_strip,
            mut draw_render_overrides,
            mut extra_system_prompt,
            mut web_search_query,
            mut lock_online_off_for_turn,
            guide_footer,
            mut reply_turn_kind,
            consume_vision_images,
            fresh_vision_context,
            mut forced_comfy_role,
            mut forced_comfy_source,
            edit_resolution_override,
            edit_extra_sources,
        }) = self.try_dispatch_slash_or_direct(&mut prompt, clear_main_prompt, window, cx) else {
            return;
        };

        // Zero-LLM Natural-Language Rollback Fast Path (runs BEFORE model/online checks so
        // rolling back a broken file works 100% offline even with no LLM model selected!).
        if self.workspace.dir.is_some()
            && self.prompt.intent_override == IntentOverride::Auto
            && !auto_render_after_draw
            && !force_ws_write
            && web_search_query.is_none()
            && let Some(target_opt) = detect_natural_rollback_intent(
                &prompt,
                &self.workspace.files,
                self.workspace.active_doc.as_deref(),
            )
            && let Some(target_rel) = target_opt
                .map(|f| self.resolve_workspace_rel_by_name(&f).unwrap_or(f))
                .or_else(|| self.workspace.active_doc.clone())
        {
            if clear_main_prompt {
                self.prompt.input.update(cx, |input, cx| {
                    input.set_value("", window, cx);
                });
            }
            let session_id = self.active_session_id.clone();
            self.record_prompt_history_entry(&prompt);
            if let Ok(turn) = self.store.append_turn(&session_id, "user", &prompt, "", "") {
                self.turns.push(turn);
            }
            self.prompt.in_place_streaming_turn_id = None;
            self.undo_doc_edit_for_rel(&target_rel, true, Some(window), cx);
            if self.results.autoscroll {
                self.results.scroll.scroll_to_bottom();
            }
            return;
        }

        let active_prov = self.active_llm_provider();
        if let Err(err) = enforce_global_online_gate(
            &active_prov.base_url,
            self.config.providers.global_online,
            &active_prov.name,
        ) {
            self.status_text = SharedString::from(err.to_string());
            cx.notify();
            return;
        }
        let model = self.llm.selected_model.clone();
        if model.is_empty() {
            self.status_text = SharedString::from(format!(
                "No model selected for {} — check Providers (Alt+A) and click Refresh",
                active_prov.name
            ));
            cx.notify();
            return;
        }

        // Pre-plan Vision attachment BEFORE recording turn so:
        // 1. Text-only models fail fast cleanly if the user explicitly asked about the Active Image
        //    instead of silently hallucinating without pixels.
        // 2. Auto-attached Active Image pixels are saved into `turns.images_json` (showing a
        //    clickable thumbnail in Results and staying visible to follow-up turns via
        //    `VISION_HISTORY_IMAGE_TURNS`).
        let pre_route = self.route_live_turn(&prompt, self.prompt.intent_override);
        // Zero-LLM direct image actions resolved by Layer 3 (Pin / Upscale / Edit):
        match &pre_route.mode {
            TurnMode::PinImageDirect {
                target_path,
                target_slug,
            } => {
                let p = PathBuf::from(target_path);
                if p.is_file() {
                    if clear_main_prompt {
                        self.prompt.input.update(cx, |input, cx| {
                            input.set_value("", window, cx);
                        });
                        self.clear_prompt_transient_ui();
                    }
                    self.set_active_comfy_image(Some(p), cx);
                    self.status_text =
                        SharedString::from(format!("Pinned Active Image: {target_slug}"));
                    cx.notify();
                    return;
                }
            }
            TurnMode::ComfyUpscaleDirect {
                target_path,
                target_slug,
            } if self.comfy.diffusion_enabled => {
                let p = PathBuf::from(target_path);
                if p.is_file() {
                    if clear_main_prompt {
                        self.prompt.input.update(cx, |input, cx| {
                            input.set_value("", window, cx);
                        });
                        self.clear_prompt_transient_ui();
                    }
                    self.set_active_comfy_image(Some(p.clone()), cx);
                    let ov = parse_render_overrides(&prompt, &self.comfy.workflows);
                    self.status_text =
                        SharedString::from(format!("Upscaling `{target_slug}` in ComfyUI…"));
                    self.upscale_image_in_comfy(p, ov.workflow, None, cx);
                    return;
                }
            }
            TurnMode::ComfyEditDirect { target_path, .. } if self.comfy.diffusion_enabled => {
                let p = PathBuf::from(target_path);
                if p.is_file() {
                    self.set_active_comfy_image(Some(p.clone()), cx);
                    self.dispatch_edit_image_from_prompt(p, prompt, window, cx);
                    return;
                }
            }
            _ => {}
        }
        if !pre_route.ambiguous_image_candidates.is_empty()
            && self.prompt.vision_images.is_empty()
            && !consume_vision_images
        {
            let names = pre_route
                .ambiguous_image_candidates
                .iter()
                .map(|c| c.slug.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            self.status_text = SharedString::from(format!(
                "Multiple matching images ({names}) — specify timestamp, A/B slot, or right-click from Deck"
            ));
            cx.notify();
            return;
        }
        if pre_route.vision_model_missing
            && self.prompt.vision_images.is_empty()
            && !consume_vision_images
        {
            self.status_text = SharedString::from(format!(
                "Model `{model}` does not support Vision — switch to a vision model (Alt+M) to inspect image"
            ));
            cx.notify();
            return;
        }

        if clear_main_prompt {
            self.prompt.input.update(cx, |input, cx| {
                input.set_value("", window, cx);
            });
        }

        let session_id = self.active_session_id.clone();
        self.record_prompt_history_entry(&prompt);
        self.prompt.session_vocab = extract_session_vocab(&self.turns, &self.prompt.history, 300);
        let mut attached_vision: Vec<String> = if clear_main_prompt || consume_vision_images {
            std::mem::take(&mut self.prompt.vision_images)
                .into_iter()
                .map(|p| p.to_string_lossy().to_string())
                .collect()
        } else {
            Vec::new()
        };
        if attached_vision.is_empty() && !pre_route.attach_vision_images.is_empty() {
            for p_str in &pre_route.attach_vision_images {
                let p = PathBuf::from(p_str);
                if p.is_file() {
                    attached_vision.push(p.to_string_lossy().to_string());
                }
            }
        } else if attached_vision.is_empty()
            && pre_route.attach_active_image
            && let Some(active_img) = self.comfy.active_image.as_ref().filter(|p| p.is_file())
        {
            attached_vision.push(active_img.to_string_lossy().to_string());
        }
        let edit_splice_target = self.prompt.editing_turn.take();
        let in_place_turn_id: Option<String> = if let Some((edit_tid, _edit_seq, _entry_num)) =
            edit_splice_target
        {
            self.prompt.edit_saved_draft.clear();
            let _ = self.store.update_turn_content(&edit_tid, &prompt);
            self.turns = self.store.list_turns(&session_id).unwrap_or_default();
            Some(edit_tid)
        } else {
            if let Ok(turn) = self.store.append_turn_with_kind_and_images(
                &session_id,
                "user",
                &prompt,
                "",
                "",
                TurnKind::Chat,
                &attached_vision,
            ) {
                self.turns.push(turn);
            }
            None
        };
        self.prompt.in_place_streaming_turn_id = in_place_turn_id.clone();

        let active_override = std::mem::take(&mut self.prompt.intent_override);
        let turn_route = self.route_live_turn(&prompt, active_override);
        let classified = turn_route.as_prompt_intent();
        if matches!(turn_route.mode, TurnMode::WebSearch { .. })
            && web_search_query.is_none()
            && self.llm.online_enabled
        {
            web_search_query = Some(prompt.clone());
        }

        let explicit_addr = extract_dataspace_addresses(&prompt)
            .into_iter()
            .find_map(|a| {
                let raw_f = a.file.as_ref()?;
                let resolved = self.resolve_workspace_rel_by_name(raw_f)?;
                let target = if !a.segments.is_empty() {
                    let mut canon = a.clone();
                    canon.file = Some(resolved.clone());
                    canon.format_canonical()
                } else {
                    resolved.clone()
                };
                Some((resolved, target))
            });
        let explicit_doc_ref: Option<(String, String)> = explicit_addr.or_else(|| {
            find_mentioned_workspace_file(&prompt, &self.workspace.files)
                .map(|rel| (rel.clone(), rel))
        });

        // Auto-focus Document panel on discussed workspace document (with 1-click / Alt+B return backlink).
        // Safety guards: never interrupts active file/table edits, pending approval diffs, or Zen mode!
        if let Some((ref mentioned_rel, ref mentioned_target)) = explicit_doc_ref {
            self.focus_discussed_workspace_doc(mentioned_rel, mentioned_target, Some(window), cx);
        }

        let target_ws_doc = explicit_doc_ref
            .map(|(rel, _)| rel)
            .or_else(|| self.workspace.active_doc.clone());
        let wants_ws_write = !auto_render_after_draw
            && (force_ws_write || matches!(turn_route.mode, TurnMode::WorkspaceEdit { .. }));
        if wants_ws_write && self.workspace.dir.is_none() {
            self.ensure_session_workspace_dir(Some(window), cx);
        }
        let ws_write_armed = self.workspace.dir.is_some() && wants_ws_write;
        let mut force_inject_active_prompt = false;
        // Natural-language Pose with resolved session image (e.g. "Pin henry cavill 2.jpg and use
        // that as the anchor for pose image with the active prompt.")
        if let TurnMode::ComfyPoseLlm {
            ref target_path,
            use_active_prompt,
            ..
        } = turn_route.mode
            && self.comfy.diffusion_enabled
            && !auto_render_after_draw
        {
            let pose_target = PathBuf::from(target_path);
            if pose_target.is_file() {
                self.set_active_comfy_image(Some(pose_target.clone()), cx);
                draw_render_overrides = parse_render_overrides(&prompt, &self.comfy.workflows);
                forced_comfy_role = Some(WorkflowRole::Pose);
                forced_comfy_source = Some(pose_target);
                force_inject_active_prompt = use_active_prompt;
                auto_render_after_draw = true;
                lock_online_off_for_turn = true;
                extra_system_prompt = Some(format!(
                    "{}{}",
                    build_draw_system_prompt_with_context(&self.build_live_comfy_draw_context()),
                    Self::POSE_PROMPT_SYSTEM_GUIDANCE
                ));
                reply_turn_kind = TurnKind::DrawPrompt;
            }
        }
        // Natural-language ComfyUI trigger when Diffusion is ON (driven by TurnRoute!)
        if self.comfy.diffusion_enabled
            && !auto_render_after_draw
            && !ws_write_armed
            && !lock_online_off_for_turn
            && web_search_query.is_none()
            && matches!(
                turn_route.mode,
                TurnMode::ComfyRerenderDirect | TurnMode::ComfyDrawLlm
            )
        {
            draw_render_overrides = parse_render_overrides(&prompt, &self.comfy.workflows);
            // Zero-LLM fast path: pure re-render commands ("render it", "draw it", "reroll 2mp 16:9")
            // with an Active Directive already set dispatch directly to ComfyUI—zero wasted tokens,
            // zero prompt drift, and zero chance of hallucinated LLM tool-call JSON.
            if matches!(turn_route.mode, TurnMode::ComfyRerenderDirect)
                && let Some(active_prompt) = self
                    .comfy
                    .active_prompt
                    .as_deref()
                    .and_then(sanitize_active_comfy_prompt)
            {
                self.prompt.in_place_streaming_turn_id = None;
                self.sync_results_views(None, cx);
                if in_place_turn_id.is_none() && self.results.autoscroll {
                    self.results.scroll.scroll_to_bottom();
                }
                self.render_prompt_cards_mode_aware(
                    vec![ParsedPromptCard {
                        prompt: active_prompt,
                        overrides: draw_render_overrides,
                    }],
                    RenderOverrides::default(),
                    None,
                    None,
                    in_place_turn_id,
                    cx,
                );
                return;
            }
            auto_render_after_draw = true;
            lock_online_off_for_turn = true;
            extra_system_prompt = Some(self.build_live_draw_system_prompt());
            reply_turn_kind = TurnKind::DrawPrompt;
        }
        let explicit_web_request = web_search_query.is_some()
            || matches!(classified, PromptIntent::WebSearch)
            || (active_override != IntentOverride::Chat
                && detect_natural_web_search_intent(&prompt));
        let image_context_active = if !attached_vision.is_empty()
            && reply_turn_kind != TurnKind::DrawPrompt
        {
            // Vision inspection turns (auto-attached Active Image or manually staged images)
            // must look strictly at the attached pixels — never biased by a stale Active Directive!
            false
        } else if auto_render_after_draw || reply_turn_kind == TurnKind::DrawPrompt {
            self.comfy.diffusion_enabled && active_override != IntentOverride::Chat
        } else {
            turn_route.image_context_active
        };
        let include_workspace_context = self.workspace.dir.is_some()
            && !auto_render_after_draw
            && !fresh_vision_context
            && reply_turn_kind != TurnKind::DrawPrompt
            && (ws_write_armed || turn_route.include_workspace_context);

        let mut stable_sys: Vec<String> = Vec::new();
        let mut volatile_sys: Vec<String> = Vec::new();
        let mut pre_focus_structured: Option<(Option<String>, Option<usize>)> = None;
        let mut active_table_ctx: Option<String> = None;
        let mut active_structured_ctx: Option<String> = None;
        let mut structured_surgical_handled = false;

        if include_workspace_context
            && let Some(root) = self.workspace.dir.clone()
        {
            let root = &root;
            // Phase 19: Resolve pinned workspace slices fresh from disk and inject them in
            // deterministic KV-cache-friendly order before the active turn (deduplicating active_doc!).
            let mut active_covered_by_pin = false;
            if !self.workspace.pinned_context.is_empty() {
                let resolved_pins: Vec<ResolvedPin> = self
                    .workspace
                    .pinned_context
                    .iter()
                    .map(|p| resolve_workspace_pin(root, p))
                    .collect();
                if let Some((pin_msg, _tok, covers_active)) =
                    build_pinned_context_system_message(&resolved_pins, target_ws_doc.as_deref())
                {
                    active_covered_by_pin = covers_active;
                    stable_sys.push(pin_msg);
                }
                self.workspace.pinned_resolved = resolved_pins;
            }
            let is_target_table = target_ws_doc
                .as_deref()
                .is_some_and(|rel| is_table_path(std::path::Path::new(rel)));
            let is_target_structured = target_ws_doc
                .as_deref()
                .is_some_and(|rel| is_structured_path(std::path::Path::new(rel)));
            let is_target_pdf = target_ws_doc
                .as_deref()
                .is_some_and(|rel| is_pdf_path(std::path::Path::new(rel)));
            let is_target_html = target_ws_doc
                .as_deref()
                .is_some_and(|rel| is_html_path(std::path::Path::new(rel)));
            let is_target_word = target_ws_doc
                .as_deref()
                .is_some_and(|rel| is_word_doc_path(std::path::Path::new(rel)));
            let is_target_deck = target_ws_doc
                .as_deref()
                .is_some_and(|rel| is_deck_path(std::path::Path::new(rel)));
            let active_content =
                if is_target_table || is_target_pdf || is_target_word || is_target_deck {
                    None
                } else {
                    target_ws_doc
                        .as_deref()
                        .and_then(|rel| read_workspace_file(root, rel).ok())
                        .map(|(_, c)| c)
                };

            // Structured novel / long-form / business plan project: inject KV-cache-ordered Context Pack
            let effective_ctx = self
                .llm.ctx_override
                .or(self.llm.running_model_ctx)
                .unwrap_or(DEFAULT_OLLAMA_CTX) as usize;
            let pack_budget = (effective_ctx / 2).clamp(4000, 12_000);
            if let Some(pack) = build_manuscript_context_pack(
                root,
                target_ws_doc.as_deref(),
                active_content.as_deref().unwrap_or(""),
                &prompt,
                pack_budget,
            ) {
                if !pack.stable_prefix.is_empty() {
                    stable_sys.push(pack.stable_prefix);
                }
                if !pack.scene_context.is_empty() {
                    volatile_sys.push(pack.scene_context);
                }
            }

            if is_target_table
                && let Some(rel) = target_ws_doc.as_deref()
                && let Some(wb) = self
                    .doc.active_table
                    .as_ref()
                    .filter(|w| w.rel_path == rel)
                    .cloned()
                    .or_else(|| {
                        let cfg = self.doc.table_delim_configs.get(rel).copied();
                        resolve_workspace_path(root, rel, true)
                            .ok()
                            .and_then(|(p, r)| load_workbook_file(&p, &r, cfg).ok())
                    })
            {
                let sheet_idx = if self.doc.active_table.as_ref().is_some_and(|w| w.rel_path == rel) {
                    self.doc.active_table_sheet
                } else {
                    0
                };
                let mut tbl_ctx = build_table_context_for_llm(&wb, sheet_idx, &prompt, 60, ws_write_armed);
                if let Some(te) = self.doc.active_table_editor.as_ref()
                    && te.rel_path == rel
                    && let Some(sh) = wb.sheets.get(te.sheet_idx)
                {
                    tbl_ctx.push_str(&format!(
                        "\nActive Prompt Table Editor cell: `{}` = `{}` (live unsaved grid state included above).\n",
                        te.coord_label(sh),
                        sh.raw_cell_text(te.active_row, te.active_col)
                    ));
                }
                active_table_ctx = Some(tbl_ctx.clone());
                volatile_sys.push(tbl_ctx);
                // Prevent generic `jinrai-file` workspace instructions from overriding
                // `jinrai-table` surgical patch instructions.
                structured_surgical_handled = true;
            }

            if is_target_structured
                && let Some(rel) = target_ws_doc.as_deref()
                && let Some(doc) = self
                    .doc.active_structured
                    .as_ref()
                    .filter(|d| d.rel_path == rel)
                    .cloned()
                    .or_else(|| {
                        let fmt = StructuredFormat::from_path(std::path::Path::new(rel))?;
                        let raw = active_content.as_deref()?;
                        Some(analyze_structured_doc(rel, raw, fmt))
                    })
            {
                let resolved_targets = resolve_structured_targets(&doc, &prompt);
                if self.doc.active_structured.as_ref().is_some_and(|d| d.rel_path == rel)
                    && let Some(first_t) = resolved_targets.first()
                {
                    match first_t {
                        StructuredTargetSlice::Node(n) => {
                            pre_focus_structured = Some((Some(n.path.clone()), Some(n.line_start)));
                        }
                        StructuredTargetSlice::LineRange { start_line, .. } => {
                            pre_focus_structured = Some((None, Some(*start_line)));
                        }
                    }
                }
                let sel_node = self
                    .doc.active_structured
                    .as_ref()
                    .filter(|d| d.rel_path == rel)
                    .and_then(|_| self.doc.active_structured_node);
                let struct_ctx =
                    build_structured_context_for_llm(&doc, &prompt, sel_node, ws_write_armed);
                active_structured_ctx = Some(struct_ctx.clone());
                volatile_sys.push(struct_ctx);
                structured_surgical_handled = true;
            }

            if is_target_pdf
                && let Some(rel) = target_ws_doc.as_deref()
                && let Some(pdf) = self
                    .doc.active_pdf
                    .as_ref()
                    .filter(|p| p.rel_path == rel)
                    .cloned()
                    .or_else(|| {
                        resolve_workspace_path(root, rel, true)
                            .ok()
                            .and_then(|(p, r)| load_pdf_file(&p, &r).ok())
                    })
            {
                let page_idx = if self.doc.active_pdf.as_ref().is_some_and(|p| p.rel_path == rel) {
                    self.doc.active_pdf_page
                } else {
                    0
                };
                volatile_sys.push(build_pdf_context_for_llm(&pdf, &prompt, page_idx));
                structured_surgical_handled = true;
            }

            if is_target_html
                && let Some(rel) = target_ws_doc.as_deref()
                && let Some(html) = self
                    .doc.active_html
                    .as_ref()
                    .filter(|h| h.rel_path == rel)
                    .cloned()
                    .or_else(|| {
                        let raw = active_content.as_deref()?;
                        Some(parse_html_document(rel, raw))
                    })
            {
                let sec_idx = self
                    .doc.active_html
                    .as_ref()
                    .filter(|h| h.rel_path == rel)
                    .and_then(|_| self.doc.active_html_section);
                volatile_sys.push(build_html_context_for_llm(&html, &prompt, sec_idx));
                structured_surgical_handled = true;
            }

            if is_target_word
                && let Some(rel) = target_ws_doc.as_deref()
                && let Some(word) = self
                    .doc.active_word
                    .as_ref()
                    .filter(|w| w.rel_path == rel)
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
                    .filter(|w| w.rel_path == rel)
                    .and_then(|_| self.doc.active_word_section);
                volatile_sys.push(build_word_doc_context_for_llm(&word, &prompt, sec_idx));
                structured_surgical_handled = true;
            }

            if is_target_deck
                && let Some(rel) = target_ws_doc.as_deref()
                && let Some(deck) = self
                    .doc.active_deck
                    .as_ref()
                    .filter(|d| d.rel_path == rel)
                    .cloned()
                    .or_else(|| {
                        resolve_workspace_path(root, rel, true)
                            .ok()
                            .and_then(|(p, r)| load_deck_file(&p, &r).ok())
                    })
            {
                let slide_idx = if self.doc.active_deck.as_ref().is_some_and(|d| d.rel_path == rel) {
                    self.doc.active_deck_slide
                } else {
                    0
                };
                volatile_sys.push(build_deck_context_for_llm(&deck, &prompt, slide_idx));
                structured_surgical_handled = true;
            }

            // Skip redundant generic `jinrai-file` workspace prompt when structured/PDF/HTML/Deck context
            // already supplied exact live slices, OR when the session workspace is still empty on a
            // casual non-write Chat turn (zero idle token bloat for fresh sessions!).
            let has_live_ws_content = ws_write_armed
                || target_ws_doc.is_some()
                || !self.workspace.files.is_empty()
                || !self.workspace.pinned_context.is_empty();
            if !structured_surgical_handled && has_live_ws_content {
                let sys_prompt = build_workspace_system_prompt(
                    Some(root),
                    target_ws_doc.as_deref(),
                    if is_manuscript_workspace(root)
                        || is_target_table
                        || (active_covered_by_pin && !ws_write_armed)
                    {
                        None
                    } else {
                        active_content.as_deref()
                    },
                    &self.workspace.files,
                    ws_write_armed,
                );
                volatile_sys.push(sys_prompt);
            }
        }
        if let Some((tgt, line)) = pre_focus_structured {
            self.focus_structured_post_save(tgt.as_deref(), line, cx);
        }

        // Phase 1.4C: Scoped, workflow-matched skill injection (never injecting full-file
        // `workspace/SKILL.md` during Table/Structured/Draw/Web, and never injecting both
        // conflicting `moss` and `qwen-image` prompt enhancers together!).
        let include_ws_skill = include_workspace_context
            && !structured_surgical_handled
            && (ws_write_armed || turn_route.include_workspace_write_skill);
        if let Some((skill_msg, _tok)) = build_effective_skill_system_message_for_turn(
            &self.overlays.manual_skills,
            self.llm.online_enabled
                && !lock_online_off_for_turn
                && active_override != IntentOverride::Chat,
            self.comfy.diffusion_enabled,
            include_ws_skill,
            image_context_active,
            turn_route.preferred_diffusion_skill,
        ) {
            stable_sys.insert(0, skill_msg);
        }

        let pose_ctx_active = image_context_active && self.is_pose_prompt_context_active(&prompt);
        let mut injected_pose_guidance = false;
        if let Some(extra_sys) = extra_system_prompt {
            if extra_sys.contains("POSE MODE ACTIVE") {
                injected_pose_guidance = true;
            }
            volatile_sys.push(extra_sys);
        }
        if pose_ctx_active && !injected_pose_guidance {
            volatile_sys.push(Self::POSE_PROMPT_SYSTEM_GUIDANCE.trim_start().to_string());
        }
        // Phase 27 + FSM intent scoping: inject the canonical Active Directive ONLY when this turn
        // is genuinely refining/continuing the active image prompt—never anchoring brand-new
        // subjects, multi-image requests, or unrelated chat/doc/web turns!
        if image_context_active
            && (force_inject_active_prompt || should_inject_active_comfy_prompt(&prompt))
            && let Some(ref active_img_prompt) = self.comfy.active_prompt
        {
            let (eff_neg, _) = self.effective_negative_prompt_display();
            volatile_sys.push(
                build_active_comfy_prompt_system_message(
                    active_img_prompt,
                    self.comfy.active_prompt_source,
                    eff_neg.as_deref(),
                )
                .content,
            );
        }

        let active_caps = self.active_provider_capabilities();
        let supports_prompt_cache = active_caps.supports_prompt_cache;
        let mut messages: Vec<ChatMessage> = Vec::with_capacity(self.turns.len() + 3);
        messages.extend(compile_system_messages(
            &stable_sys,
            &volatile_sys,
            supports_prompt_cache,
        ));
        // Build context history excluding any failed prompt/error pairs (0 context tokens wasted);
        // for one-shot Vision inspection commands (/describe, /critique, /reverse-prompt, /compare),
        // isolate to the current turn & attached image(s) so prior model descriptions never bias
        // a fresh visual read (e.g. when switching models in the same session).
        if fresh_vision_context {
            messages.extend(build_fresh_vision_context_messages(
                &self.turns,
                in_place_turn_id.as_deref(),
                &prompt,
                &attached_vision,
            ));
        } else {
            messages.extend(build_llm_context_messages(
                &self.turns,
                in_place_turn_id.as_deref(),
            ));
        }

        // Private-by-default Online search: strictly respects IntentOverride::Chat lock AND
        // TurnRoute!
        let run_web_query = if let Some(explicit_q) = web_search_query {
            Some(explicit_q)
        } else if turn_route.run_web_search
            && self.llm.online_enabled
            && !lock_online_off_for_turn
            && !ws_write_armed
            && active_override != IntentOverride::Chat
        {
            Some(prompt.clone())
        } else {
            None
        };

        // #14: Record local voice cadence & crutch-word baseline + commit any accepted autocorrect
        self.commit_pending_autocorrect_analytics();
        let _ = self.store.record_voice_sample(&prompt);

        let think_opt = if active_caps.supports_thinking {
            Some(self.llm.thinking_enabled)
        } else {
            None
        };
        let active_prov_for_opts = self.active_llm_provider();
        let chat_opts = self.effective_chat_options(&active_prov_for_opts);
        self.llm.busy = true;
        if let Ok(ts) = self.store.touch_session_accessed(&session_id) {
            if let Some(s) = self.sessions.iter_mut().find(|s| s.id == session_id) {
                s.last_accessed_at = ts;
            }
            sort_sessions_vec(
                &mut self.sessions,
                self.session_sort_by,
                self.session_sort_asc,
            );
        }
        self.llm.streaming_thinking.clear();
        self.llm.streaming_content.clear();
        self.llm.thinking_started_at = Some(Instant::now());
        self.llm.thinking_finished_elapsed = None;
        self.llm.thinking_tick = 0;
        let cancel = Arc::new(AtomicBool::new(false));
        self.llm.cancel_flag = Some(cancel.clone());
        self.sync_results_views(Some(window), cx);
        if self.prompt.in_place_streaming_turn_id.is_none() {
            self.results.autoscroll = true;
            self.results.scroll.scroll_to_bottom();
        }
        self.status_text = SharedString::from(if run_web_query.is_some() {
            format!("Searching web (DuckDuckGo Lite) before streaming {model}…")
        } else if explicit_web_request && !self.llm.online_enabled {
            format!(
                "Streaming from {model}… (Search is OFF — press Ctrl+Shift+W for live web results)"
            )
        } else {
            format!("Streaming from {model}…")
        });
        cx.notify();

        // Lightweight 200ms UI pulse while waiting for first content token so the looping
        // indicator, elapsed timer, and status bar stay alive smoothly across both thinking
        // and non-thinking models (local & cloud).
        if !cfg!(test) {
            let pulse_model = model.clone();
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(200))
                        .await;
                    let keep_going = this
                        .update(cx, |app, cx| {
                            if !app.llm.busy || !app.llm.streaming_content.is_empty() {
                                return false;
                            }
                            app.llm.thinking_tick = app.llm.thinking_tick.wrapping_add(1);
                            let secs = app
                                .llm
                                .thinking_started_at
                                .map(|t| t.elapsed().as_secs())
                                .unwrap_or(0);
                            if secs > 0 {
                                app.status_text = SharedString::from(
                                    if !app.llm.streaming_thinking.is_empty()
                                        || app.llm.thinking_enabled
                                    {
                                        format!("Thinking ({pulse_model}) — {secs}s…")
                                    } else {
                                        format!("Waiting for {pulse_model} — {secs}s…")
                                    },
                                );
                            }
                            app.sync_results_views(None, cx);
                            cx.notify();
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

        let prov = self.active_llm_provider();
        // Smart Keep-Warm VRAM: automatically release any ComfyUI model Kōbō kept hot on LAN/local
        // before Ollama loads its LLM weights!
        if is_local_or_lan_url(&prov.base_url) {
            self.kobo_flush_warm_vram_if_needed("Ollama chat", cx);
        }
        let secrets_snap = self.llm.secrets.clone();
        let secrets_path = self.llm.secrets_path.clone();
        let global_online = self.config.providers.global_online;
        let max_thinking_tokens = self.config.ollama.max_thinking_tokens;
        self.llm.stream_guard_warning = None;
        let guard_cancel = cancel.clone();
        let (tx, mut rx) = mpsc::unbounded_channel::<StreamDelta>();
        let model_for_net = model.clone();
        let rt = self.rt.clone();

        rt.spawn(async move {
            let api_key = ensure_fresh_oauth_credential(
                &prov,
                secrets_path.as_deref(),
                &secrets_snap,
                global_online,
            )
            .await;
            let mut final_messages = messages;
            if let Some(q) = run_web_query
                && !cancel.load(Ordering::SeqCst)
                && let Ok(online) = OnlineClient::new()
            {
                match online.search_duckduckgo_lite(&q).await {
                    Ok(results) if !results.is_empty() => {
                        let mut page_extract: Option<(String, String)> = None;
                        if let Some(top) = results.first()
                            && !cancel.load(Ordering::SeqCst)
                            && let Ok(txt) = online
                                .fetch_public_webpage_text(&top.url, WEB_FETCH_MAX_CHARS)
                                .await
                        {
                            page_extract = Some((top.url.clone(), txt));
                        }
                        let web_ctx = format_web_search_context_for_llm(
                            &q,
                            &results,
                            page_extract
                                .as_ref()
                                .map(|(u, t)| (u.as_str(), t.as_str())),
                        );
                        append_volatile_system_context(
                            &mut final_messages,
                            &web_ctx,
                            supports_prompt_cache,
                        );
                    }
                    Ok(_) => {}
                    Err(err) => {
                        let fallback_note = format!(
                            "Live web search was unavailable ({err}). Answer honestly from local knowledge and note that live search could not be reached."
                        );
                        append_volatile_system_context(
                            &mut final_messages,
                            &fallback_note,
                            supports_prompt_cache,
                        );
                    }
                }
            }
            if cancel.load(Ordering::SeqCst) {
                let _ = tx.send(StreamDelta::Cancelled);
                return;
            }
            stream_provider_chat(
                &prov,
                api_key.as_deref(),
                global_online,
                model_for_net,
                final_messages,
                think_opt,
                chat_opts,
                cancel,
                tx,
            )
            .await;
        });

        cx.spawn(async move |this, cx| {
            let mut stream_guard = StreamGuard::new(max_thinking_tokens);
            let mut guard_tripped: Option<GuardTripReason> = None;
            let mut saw_terminal = false;
            let mut last_ui_flush = Instant::now() - Duration::from_millis(100);
            const STREAM_FLUSH_INTERVAL: Duration = Duration::from_millis(35);
            while let Some(first_delta) = rx.recv().await {
                // Drain any additional buffered deltas in the same wake so fast token streams
                // (100–300 tk/s) coalesce cleanly instead of rebuilding Results on every token!
                let mut batch = vec![first_delta];
                while !matches!(
                    batch.last(),
                    Some(StreamDelta::Done { .. } | StreamDelta::Cancelled | StreamDelta::Error(_))
                ) {
                    match rx.try_recv() {
                        Ok(next_d) => batch.push(next_d),
                        Err(_) => break,
                    }
                }
                let is_terminal = matches!(
                    batch.last(),
                    Some(StreamDelta::Done { .. } | StreamDelta::Cancelled | StreamDelta::Error(_))
                );
                if is_terminal {
                    saw_terminal = true;
                }
                let should_flush_now =
                    is_terminal || last_ui_flush.elapsed() >= STREAM_FLUSH_INTERVAL;
                let update_res = this.update(cx, |app, cx| {
                    for delta in batch {
                        match delta {
                        StreamDelta::Thinking(t) => {
                            if app.llm.thinking_started_at.is_none() {
                                app.llm.thinking_started_at = Some(Instant::now());
                            }
                            app.llm.streaming_thinking.push_str(&t);
                            if guard_tripped.is_none() {
                                match stream_guard.check_thinking(&app.llm.streaming_thinking) {
                                    GuardStatus::Ok => {}
                                    GuardStatus::SoftWarn(msg) => {
                                        app.llm.stream_guard_warning =
                                            Some(SharedString::from(msg));
                                    }
                                    GuardStatus::HardStop(reason) => {
                                        app.llm.stream_guard_warning = None;
                                        guard_tripped = Some(reason);
                                        guard_cancel.store(true, Ordering::SeqCst);
                                    }
                                }
                            }
                        }
                        StreamDelta::Content(c) => {
                            if app.llm.thinking_finished_elapsed.is_none()
                                && let Some(started) = app.llm.thinking_started_at
                            {
                                app.llm.thinking_finished_elapsed = Some(started.elapsed());
                            }
                            app.llm.stream_guard_warning = None;
                            app.llm.streaming_content.push_str(&c);
                            if guard_tripped.is_none()
                                && let GuardStatus::HardStop(reason) =
                                    stream_guard.check_content(&app.llm.streaming_content)
                            {
                                guard_tripped = Some(reason);
                                guard_cancel.store(true, Ordering::SeqCst);
                            }
                        }
                        StreamDelta::Done {
                            prompt_eval_count,
                            eval_count,
                            tok_per_sec,
                        } => {
                            app.llm.stream_guard_warning = None;
                            let raw_content = std::mem::take(&mut app.llm.streaming_content);
                            let raw_thinking = std::mem::take(&mut app.llm.streaming_thinking);
                            let norm = normalize_assistant_output(&raw_content, &raw_thinking);
                            let mut content = if matches!(
                                reply_turn_kind,
                                TurnKind::DrawPrompt | TurnKind::EditPrompt
                            ) || auto_render_after_draw
                            {
                                normalize_draw_prompt_reply(&norm.content)
                            } else {
                                norm.content
                            };
                            if let Some(ref footer) = guide_footer
                                && !content.trim().is_empty()
                            {
                                content.push_str(footer);
                            }
                            let thinking = norm.thinking;
                            let splice_tid = app.prompt.in_place_streaming_turn_id.take();
                            let mut saved_turn_id: Option<String> = None;
                            if !content.is_empty() || !thinking.is_empty() {
                                if let Some(ref uid) = splice_tid {
                                    let _ = app.store.replace_assistant_reply_for_user_turn_with_kind(
                                        &session_id,
                                        uid,
                                        &content,
                                        &thinking,
                                        &model,
                                        reply_turn_kind,
                                    );
                                    app.turns = app
                                        .store
                                        .list_turns(&session_id)
                                        .unwrap_or_default();
                                    if let Some(u_idx) =
                                        app.turns.iter().position(|t| t.id == *uid)
                                        && let Some(asst) = app.turns.get(u_idx + 1)
                                        && asst.role == "assistant"
                                    {
                                        saved_turn_id = Some(asst.id.clone());
                                    }
                                } else if let Ok(turn) = app.store.append_turn_with_kind(
                                    &session_id,
                                    "assistant",
                                    &content,
                                    &thinking,
                                    &model,
                                    reply_turn_kind,
                                ) {
                                    saved_turn_id = Some(turn.id.clone());
                                    app.turns.push(turn);
                                }
                            }
                            app.llm.busy = false;
                            app.llm.thinking_started_at = None;
                            app.llm.thinking_finished_elapsed = None;
                            app.llm.cancel_flag = None;
                            app.llm.last_tok_per_sec = tok_per_sec;
                            app.llm.last_prompt_tokens = prompt_eval_count;
                            app.refresh_gpu_telemetry(cx);
                            app.status_text = match (eval_count, tok_per_sec) {
                                (Some(n), Some(tps)) => SharedString::from(format!(
                                    "Done ({model} • {n} tk • {tps:.1} tk/s)"
                                )),
                                (Some(n), None) => SharedString::from(format!("Done ({model} • {n} tk)")),
                                _ => SharedString::from(format!("Done ({model})")),
                            };
                            let mut validator_repair: Option<PendingValidatorRepair> = None;
                            if app.workspace.dir.is_some() {
                                let fallback_doc_owned: Option<String> = target_ws_doc
                                    .clone()
                                    .or_else(|| app.workspace.active_doc.clone());
                                let fallback_doc = fallback_doc_owned.as_deref();
                                let table_patches = extract_table_patches(&content, fallback_doc);
                                let table_parse_errors =
                                    extract_table_patch_errors(&content, fallback_doc);
                                let structured_splices =
                                    extract_structured_splices(&content, fallback_doc);
                                let had_table_patches = !table_patches.is_empty();
                                let had_structured_splices = !structured_splices.is_empty();
                                let mut proposals = if ws_write_armed {
                                    extract_file_proposals_with_fallback(&content, fallback_doc, true)
                                } else {
                                    extract_file_proposals(&content, fallback_doc)
                                };
                                // Hard-block any `jinrai-file` targeting a binary `.xlsx` workbook
                                // and route it into Validator Repair (with user request + live
                                // slice context!) so the LLM self-corrects to `jinrai-table`!
                                if table_patches.is_empty()
                                    && validator_repair.is_none()
                                    && let Some(bad_xlsx) = proposals.iter().find(|p| {
                                        p.rel_path
                                            .rsplit('.')
                                            .next()
                                            .is_some_and(|e| e.eq_ignore_ascii_case("xlsx"))
                                    })
                                {
                                    let active_sheet_hint = app
                                        .doc
                                        .active_table
                                        .as_ref()
                                        .filter(|wb| wb.rel_path == bad_xlsx.rel_path)
                                        .and_then(|wb| wb.active_sheet(app.doc.active_table_sheet))
                                        .map(|s| s.name.clone());
                                    validator_repair = Some(PendingValidatorRepair {
                                        turn_id: String::new(),
                                        rel_path: bad_xlsx.rel_path.clone(),
                                        target: active_sheet_hint,
                                        kind: ValidatorRepairKind::TablePatch,
                                        error_msg: format!(
                                            "`{}` is a binary Excel (.xlsx) workbook and CANNOT be edited with `jinrai-file` or XML. Re-emit ONLY a surgical `jinrai-table` JSON block (`{{\"ops\": [{{\"op\": \"set_cell\", \"cell\": \"B8\", \"value\": ...}}]}}`).",
                                            bad_xlsx.rel_path
                                        ),
                                        failed_block: bad_xlsx
                                            .new_content
                                            .chars()
                                            .take(400)
                                            .collect(),
                                        user_prompt: Some(prompt.clone()),
                                        live_context: active_table_ctx.clone(),
                                    });
                                }
                                proposals.retain(|p| {
                                    !is_binary_workspace_path(std::path::Path::new(&p.rel_path))
                                });
                                if !table_patches.is_empty() {
                                    let fail = app.propose_or_apply_table_patches(table_patches, cx);
                                    if validator_repair.is_none() {
                                        validator_repair = fail.map(|mut r| {
                                            r.user_prompt = Some(prompt.clone());
                                            r.live_context = active_table_ctx.clone();
                                            r
                                        });
                                    }
                                } else if let Some(parse_err) = table_parse_errors.into_iter().next()
                                {
                                    validator_repair = Some(PendingValidatorRepair {
                                        turn_id: String::new(),
                                        rel_path: parse_err.rel_path,
                                        target: parse_err.sheet,
                                        kind: ValidatorRepairKind::TablePatch,
                                        error_msg: parse_err.error_message,
                                        failed_block: parse_err.raw_block,
                                        user_prompt: Some(prompt.clone()),
                                        live_context: active_table_ctx.clone(),
                                    });
                                }
                                if !structured_splices.is_empty() {
                                    let fail = app
                                        .propose_or_apply_structured_splices(structured_splices, cx);
                                    if validator_repair.is_none() {
                                        validator_repair = fail.map(|mut r| {
                                            r.user_prompt = Some(prompt.clone());
                                            r.live_context = active_structured_ctx.clone();
                                            r
                                        });
                                    }
                                }
                                if !proposals.is_empty() {
                                    app.propose_or_apply_ws_writes(proposals, cx);
                                } else if ws_write_armed
                                    && !had_table_patches
                                    && !had_structured_splices
                                    && validator_repair.is_none()
                                {
                                    let active_sheet_hint = fallback_doc.and_then(|rel| {
                                        app.doc
                                            .active_table
                                            .as_ref()
                                            .filter(|wb| wb.rel_path == rel)
                                            .and_then(|wb| wb.active_sheet(app.doc.active_table_sheet))
                                            .map(|s| s.name.clone())
                                    });
                                    validator_repair = detect_missing_edit_patch_repair(
                                        fallback_doc,
                                        active_sheet_hint,
                                        &prompt,
                                        &content,
                                        active_table_ctx.as_deref(),
                                        active_structured_ctx.as_deref(),
                                    );
                                    if validator_repair.is_none() {
                                        let ws_disp = app
                                            .workspace
                                            .dir
                                            .as_ref()
                                            .map(|p| p.display().to_string())
                                            .unwrap_or_else(|| "Workspace".to_string());
                                        let warn_msg = format!(
                                            "⚠ Model replied without any `jinrai-file` blocks — 0 files were written to `{ws_disp}`. Try `/write-file` or ask it to emit `jinrai-file path=\"...\"` blocks."
                                        );
                                        if let Ok(turn) = app.store.append_turn(
                                            &session_id,
                                            "error",
                                            &warn_msg,
                                            "",
                                            "Workspace",
                                        ) && app.active_session_id == session_id
                                        {
                                            app.turns.push(turn);
                                            app.sync_results_views(None, cx);
                                        }
                                        app.status_text = SharedString::from(warn_msg);
                                    }
                                }
                                // If the LLM reply discussed/cited a clear workspace document (and no
                                // pending approval diff is open), switch Column 2 to show it with a
                                // 1-click / Alt+B backlink to the previous doc!
                                if app.workspace.pending_approvals.is_empty()
                                    && let Some((llm_rel, llm_target)) =
                                        app.detect_llm_discussed_workspace_target(&content)
                                {
                                    app.focus_discussed_workspace_doc(
                                        &llm_rel,
                                        &llm_target,
                                        None,
                                        cx,
                                    );
                                }
                            }
                            if let Some(repair) = validator_repair {
                                app.handle_turn_validator_repair(repair, saved_turn_id.clone(), cx);
                            }
                            app.apply_validated_llm_actions_from_reply(&content, None, cx);
                            if (app.comfy.diffusion_enabled
                                || reply_turn_kind == TurnKind::DrawPrompt)
                                && reply_turn_kind != TurnKind::EditPrompt
                            {
                                let cards =
                                    extract_structured_prompt_cards(&content, &app.comfy.workflows);
                                if let Some(last_card) = cards.last()
                                    && !last_card.prompt.trim().is_empty()
                                {
                                    app.set_active_comfy_prompt(
                                        Some(last_card.prompt.trim().to_string()),
                                        ActivePromptSource::Llm,
                                        cx,
                                    );
                                }
                            }
                            if auto_render_after_draw && app.comfy.diffusion_enabled {
                                let mut render_cards =
                                    sanitize_draw_render_cards(&content, &app.comfy.workflows);
                                let mut used_user_fallback = false;
                                if render_cards.is_empty()
                                    && let Some(fallback_prompt) =
                                        extract_direct_render_fallback_prompt(
                                            &prompt,
                                            &app.comfy.workflows,
                                        )
                                {
                                    render_cards.push(ParsedPromptCard {
                                        prompt: fallback_prompt,
                                        overrides: RenderOverrides::default(),
                                    });
                                    used_user_fallback = true;
                                }
                                if !render_cards.is_empty() {
                                    if used_user_fallback {
                                        app.status_text = SharedString::from(
                                            "Model omitted ```prompt card — rendering your prompt directly in ComfyUI",
                                        );
                                    }
                                    app.sync_results_views(None, cx);
                                    if splice_tid.is_none() && app.results.autoscroll {
                                        app.results.scroll.scroll_to_bottom();
                                    }
                                    if forced_comfy_role == Some(WorkflowRole::Edit)
                                        && let Some(src_primary) = forced_comfy_source
                                            .clone()
                                            .or_else(|| app.resolve_target_active_image())
                                    {
                                        for card in render_cards {
                                            let merged =
                                                draw_render_overrides.merge_over(&card.overrides);
                                            app.edit_images_in_comfy(
                                                src_primary.clone(),
                                                edit_extra_sources.clone(),
                                                card.prompt,
                                                merged.workflow,
                                                edit_resolution_override,
                                                merged.batch_count,
                                                cx,
                                            );
                                        }
                                        return;
                                    }
                                    // If this was an in-place edit of an LLM-assisted draw turn whose LLM reply
                                    // is followed by a ComfyUI turn, pass the LLM reply ID so replace_assistant_reply_for_user_turn
                                    // updates that ComfyUI turn in place right after the LLM reply!
                                    let comfy_splice_anchor = splice_tid.as_deref().and_then(|uid| {
                                        let u_idx = app.turns.iter().position(|t| t.id == uid)?;
                                        let llm_reply = app.turns.get(u_idx + 1)?;
                                        (llm_reply.role == "assistant").then(|| llm_reply.id.clone())
                                    });
                                    app.render_prompt_cards_mode_aware(
                                        render_cards,
                                        draw_render_overrides.clone(),
                                        forced_comfy_role,
                                        forced_comfy_source.clone(),
                                        comfy_splice_anchor,
                                        cx,
                                    );
                                    return;
                                } else {
                                    let warn_msg = "⚠ Model replied without a ```prompt card, so ComfyUI did not run. Use Alt+Enter or /create-image to render directly.";
                                    if let Ok(turn) = app.store.append_turn(
                                        &session_id,
                                        "error",
                                        warn_msg,
                                        "",
                                        "ComfyUI",
                                    ) && app.active_session_id == session_id
                                    {
                                        app.turns.push(turn);
                                        app.sync_results_views(None, cx);
                                    }
                                    app.status_text = SharedString::from(warn_msg);
                                }
                            }
                            if auto_render_mood_strip && app.comfy.diffusion_enabled {
                                let frames = extract_mood_frames(&content);
                                if !frames.is_empty() {
                                    app.sync_results_views(None, cx);
                                    if splice_tid.is_none() && app.results.autoscroll {
                                        app.results.scroll.scroll_to_bottom();
                                    }
                                    app.run_mood_strip_renders(frames, cx);
                                    return;
                                }
                            }
                            if app.config.ollama.auto_compact
                                && let Some(ctx_limit) =
                                    app.llm.ctx_override.or(app.llm.running_model_ctx)
                                && app.turns.len() >= 6
                            {
                                let used = prompt_eval_count.unwrap_or_else(|| {
                                    (app.results.cached_transcript_raw.len() / 4) as u64
                                });
                                let pct = app.config.ollama.auto_compact_threshold_pct.clamp(50, 98) as u64;
                                if used * 100 >= (ctx_limit as u64) * pct {
                                    app.compact_session(cx);
                                }
                            }
                        }
                        StreamDelta::Cancelled => {
                            app.llm.stream_guard_warning = None;
                            let raw_content = std::mem::take(&mut app.llm.streaming_content);
                            let raw_thinking = std::mem::take(&mut app.llm.streaming_thinking);
                            let norm = normalize_assistant_output(&raw_content, &raw_thinking);
                            let mut content = if matches!(
                                reply_turn_kind,
                                TurnKind::DrawPrompt | TurnKind::EditPrompt
                            ) || auto_render_after_draw
                            {
                                normalize_draw_prompt_reply(&norm.content)
                            } else {
                                norm.content
                            };
                            if let Some(ref footer) = guide_footer
                                && !content.trim().is_empty()
                            {
                                content.push_str(footer);
                            }
                            let thinking = norm.thinking;
                            let splice_tid = app.prompt.in_place_streaming_turn_id.take();
                            if let Some(reason) = guard_tripped.take() {
                                let err_msg = reason.to_error_string();
                                if let Some(ref uid) = splice_tid {
                                    let _ = app.store.replace_error_note_for_user_turn(
                                        &session_id,
                                        uid,
                                        &err_msg,
                                        &model,
                                    );
                                    app.turns =
                                        app.store.list_turns(&session_id).unwrap_or_default();
                                } else if let Ok(turn) = app.store.append_turn(
                                    &session_id,
                                    "error",
                                    &err_msg,
                                    &thinking,
                                    &model,
                                ) {
                                    app.turns.push(turn);
                                }
                                app.llm.busy = false;
                                app.llm.thinking_started_at = None;
                                app.llm.thinking_finished_elapsed = None;
                                app.llm.cancel_flag = None;
                                app.status_text = SharedString::from(err_msg);
                            } else {
                                if !content.is_empty() || !thinking.is_empty() {
                                    let stopped_md = if content.is_empty() {
                                        "*(stopped)*".to_string()
                                    } else {
                                        format!("{content}\n\n*(stopped)*")
                                    };
                                    if let Some(ref uid) = splice_tid {
                                        let _ = app.store.replace_assistant_reply_for_user_turn(
                                            &session_id,
                                            uid,
                                            &stopped_md,
                                            &thinking,
                                            &model,
                                        );
                                        app.turns = app
                                            .store
                                            .list_turns(&session_id)
                                            .unwrap_or_default();
                                    } else if let Ok(turn) = app.store.append_turn(
                                        &session_id,
                                        "assistant",
                                        &stopped_md,
                                        &thinking,
                                        &model,
                                    ) {
                                        app.turns.push(turn);
                                    }
                                }
                                app.llm.busy = false;
                                app.llm.thinking_started_at = None;
                                app.llm.thinking_finished_elapsed = None;
                                app.llm.cancel_flag = None;
                                app.status_text = SharedString::from("Generation stopped");
                            }
                        }
                        StreamDelta::Error(err) => {
                            app.llm.stream_guard_warning = None;
                            app.llm.streaming_thinking.clear();
                            app.llm.streaming_content.clear();
                            let splice_tid = app.prompt.in_place_streaming_turn_id.take();
                            app.llm.busy = false;
                            app.llm.thinking_started_at = None;
                            app.llm.thinking_finished_elapsed = None;
                            app.llm.cancel_flag = None;
                            let failed_model = if model.trim().is_empty() {
                                app.llm.selected_model.clone()
                            } else {
                                model.clone()
                            };
                            let mut note_text = err.clone();
                            if is_unusable_model_error(&err) {
                                let pid = app.llm.active_provider_id.clone();
                                let bad_model = app.llm.selected_model.clone();
                                if !bad_model.is_empty() {
                                    let prov = app.active_llm_provider();
                                    let key_opt = app.llm.secrets.resolve_llm_api_key(&prov);
                                    let key_hash = api_key_fingerprint(key_opt.as_deref());
                                    let _ = app.store.set_model_availability(
                                        &pid,
                                        &key_hash,
                                        &bad_model,
                                        false,
                                        &err,
                                    );
                                    app.llm.unavailable_models.insert((pid, bad_model.clone()));
                                    app.llm.models.retain(|m| m.name != bad_model);
                                    if let Some(next) = app.llm.models.first().map(|m| m.name.clone()) {
                                        app.llm.selected_model = next.clone();
                                        app.persist_active_session_model();
                                        app.apply_model_profile_for_active_model();
                                        note_text = format!("{err} — switched to `{next}`");
                                        app.status_text = SharedString::from(format!(
                                            "{err} — switched to {next}"
                                        ));
                                    } else {
                                        app.status_text = SharedString::from(format!("Error: {err}"));
                                    }
                                } else {
                                    app.status_text = SharedString::from(format!("Error: {err}"));
                                }
                            } else {
                                app.status_text = SharedString::from(format!("Error: {err}"));
                            }
                            // Record a visual-only `role = "error"` note in Results (0 LLM context tokens)
                            if let Some(ref uid) = splice_tid {
                                let _ = app.store.replace_error_note_for_user_turn(
                                    &session_id,
                                    uid,
                                    &note_text,
                                    &failed_model,
                                );
                                app.turns = app
                                    .store
                                    .list_turns(&session_id)
                                    .unwrap_or_default();
                            } else if let Ok(turn) = app.store.append_turn(
                                &session_id,
                                "error",
                                &note_text,
                                "",
                                &failed_model,
                            ) {
                                app.turns.push(turn);
                            }
                        }
                        }
                    }
                    if is_terminal {
                        app.results.streaming_flush_scheduled = false;
                        app.sync_results_views(None, cx);
                        if app.prompt.in_place_streaming_turn_id.is_none() && app.results.autoscroll
                        {
                            app.results.scroll.scroll_to_bottom();
                        }
                        cx.notify();
                    } else if should_flush_now {
                        app.results.streaming_flush_scheduled = false;
                        app.sync_results_views_streaming(cx);
                        if app.prompt.in_place_streaming_turn_id.is_none() && app.results.autoscroll
                        {
                            app.results.scroll.scroll_to_bottom();
                        }
                        cx.notify();
                    } else if !app.results.streaming_flush_scheduled {
                        app.results.streaming_flush_scheduled = true;
                        cx.spawn(async move |this, cx| {
                            cx.background_executor()
                                .timer(Duration::from_millis(35))
                                .await;
                            let _ = this.update(cx, |app, cx| {
                                if app.results.streaming_flush_scheduled && app.llm.busy {
                                    app.results.streaming_flush_scheduled = false;
                                    app.sync_results_views_streaming(cx);
                                    if app.prompt.in_place_streaming_turn_id.is_none()
                                        && app.results.autoscroll
                                    {
                                        app.results.scroll.scroll_to_bottom();
                                    }
                                    cx.notify();
                                } else {
                                    app.results.streaming_flush_scheduled = false;
                                }
                            });
                        })
                        .detach();
                    }
                });
                if should_flush_now {
                    last_ui_flush = Instant::now();
                }
                if is_terminal || update_res.is_err() {
                    break;
                }
            }
            if !saw_terminal {
                let _ = this.update(cx, |app, cx| {
                    if app.llm.busy {
                        app.llm.busy = false;
                        app.llm.thinking_started_at = None;
                        app.llm.thinking_finished_elapsed = None;
                        app.llm.cancel_flag = None;
                        app.llm.stream_guard_warning = None;
                        app.prompt.in_place_streaming_turn_id = None;
                        let msg = format!(
                            "Connection to {model} closed unexpectedly before completing — please retry"
                        );
                        app.status_text = SharedString::from(msg.clone());
                        if let Ok(turn) =
                            app.store.append_turn(&session_id, "error", &msg, "", &model)
                        {
                            app.turns.push(turn);
                        }
                        app.sync_results_views(None, cx);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    /// Switches Column 2 to display a discussed workspace document (and optional `file::node`
    /// target), automatically opening the Document panel if closed and recording a 1-click /
    /// `Alt+B` (`⌘⌥B`) backlink to the previous document. Never interrupts active edits,
    /// pending approval diffs, or Zen mode.
    pub(crate) fn focus_discussed_workspace_doc(
        &mut self,
        rel: &str,
        target: &str,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if self.workspace.dir.is_none()
            || self.workspace.editing_file.is_some()
            || self.doc.active_table_editor.is_some()
            || !self.workspace.pending_approvals.is_empty()
            || self.layout.zen_mode
        {
            return;
        }
        let prev_doc = self.workspace.active_doc.clone();
        let switching = prev_doc.as_deref() != Some(rel);
        let needs_open = !self.layout.doc_col_open;
        if needs_open {
            self.layout.doc_col_open = true;
            self.persist_session_layout();
        }
        if switching || needs_open || target.contains("::") {
            self.navigate_to_dataspace_address(target, false, window, cx);
        }
        if switching
            && prev_doc.is_some()
            && self.workspace.active_doc.as_deref() == Some(rel)
        {
            self.workspace.discussed_doc_return = prev_doc;
        }
        cx.notify();
    }

    /// `Alt+B` (`⌘⌥B` on macOS) or clicking the `[↩ prev_doc]` backlink chip to the left of the
    /// breadcrumbs: returns Column 2 directly to the previous document.
    pub(crate) fn return_to_previous_doc(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(prev_rel) = self
            .workspace
            .discussed_doc_return
            .as_ref()
            .filter(|r| self.workspace.active_doc.as_deref() != Some(r.as_str()))
            .cloned()
        else {
            return;
        };
        if self.workspace.editing_file.is_some()
            || self.doc.active_table_editor.is_some()
            || !self.workspace.pending_approvals.is_empty()
        {
            return;
        }
        self.workspace.discussed_doc_return = None;
        if !self.layout.doc_col_open && !self.layout.zen_mode {
            self.layout.doc_col_open = true;
            self.persist_session_layout();
        }
        self.open_workspace_doc(&prev_rel, Some(window), cx);
        cx.notify();
    }

    /// Inspects an assistant reply (outside fenced code blocks) for a clear discussed workspace
    /// document or `file::node` reference so Column 2 follows when the LLM answers about a
    /// different workspace file.
    pub(crate) fn detect_llm_discussed_workspace_target(
        &self,
        reply: &str,
    ) -> Option<(String, String)> {
        if self.workspace.files.is_empty() || reply.trim().is_empty() {
            return None;
        }
        // Strip fenced code blocks so illustrative snippets don't hijack document focus.
        let mut prose = String::with_capacity(reply.len());
        let mut in_fence: Option<(char, usize)> = None;
        for line in reply.lines() {
            let trimmed = line.trim_start();
            if let Some((fch, flen)) = in_fence {
                let run = trimmed.chars().take_while(|&c| c == fch).count();
                if run >= flen && trimmed[run..].trim().is_empty() {
                    in_fence = None;
                }
                continue;
            }
            if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
                let fch = trimmed.chars().next().unwrap();
                let flen = trimmed.chars().take_while(|&c| c == fch).count();
                if flen >= 3 {
                    in_fence = Some((fch, flen));
                    continue;
                }
            }
            prose.push_str(line);
            prose.push('\n');
        }
        if prose.trim().is_empty() {
            return None;
        }

        // 1. Prefer explicit `file::node` canonical dataspace addresses in the reply.
        let mut addr_hits: Vec<(String, String)> = Vec::new();
        for a in extract_dataspace_addresses(&prose) {
            let Some(raw_f) = a.file.as_ref() else {
                continue;
            };
            let Some(resolved) = self.resolve_workspace_rel_by_name(raw_f) else {
                continue;
            };
            let target = if !a.segments.is_empty() {
                let mut canon = a.clone();
                canon.file = Some(resolved.clone());
                canon.format_canonical()
            } else {
                resolved.clone()
            };
            addr_hits.push((resolved, target));
        }
        if let Some((first_rel, first_target)) = addr_hits.first() {
            let all_same_file = addr_hits.iter().all(|(r, _)| r == first_rel);
            if all_same_file {
                return Some((first_rel.clone(), first_target.clone()));
            }
        }

        // 2. Count exact workspace filename mentions in prose; switch when one doc is clearly primary.
        let prose_low = prose.to_ascii_lowercase();
        let mut best: Option<(String, usize, usize)> = None; // (rel, count, first_pos)
        let mut distinct_non_active = 0usize;
        let mut total_distinct = 0usize;
        for f in &self.workspace.files {
            let rel_low = f.rel.to_ascii_lowercase();
            let base_low = std::path::Path::new(&f.rel)
                .file_name()
                .and_then(|n| n.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_else(|| rel_low.clone());
            let mut count = prose_low.matches(&rel_low).count();
            if base_low != rel_low && base_low.len() >= 3 {
                count = count.max(prose_low.matches(&base_low).count());
            }
            if count > 0 {
                total_distinct += 1;
                if self.workspace.active_doc.as_deref() != Some(f.rel.as_str()) {
                    distinct_non_active += 1;
                }
                let first_pos = prose_low
                    .find(&rel_low)
                    .or_else(|| prose_low.find(&base_low))
                    .unwrap_or(usize::MAX);
                let replace = match &best {
                    None => true,
                    Some((_, bc, bp)) => count > *bc || (count == *bc && first_pos < *bp),
                };
                if replace {
                    best = Some((f.rel.clone(), count, first_pos));
                }
            }
        }
        if let Some((rel, count, _)) = best {
            // Switch if it's the sole referenced doc, clearly dominant (count >= 2), or the only
            // non-active doc cited while the panel is closed/empty.
            if total_distinct == 1
                || count >= 2
                || (distinct_non_active == 1 && !self.layout.doc_col_open)
            {
                return Some((rel.clone(), rel));
            }
        }

        // 3. Fallback: unique stem / humanized name mention in prose (e.g. "business plan budget")
        find_mentioned_workspace_file(&prose, &self.workspace.files)
            .map(|rel| (rel.clone(), rel))
    }

}

/// Detects when an LLM replied with bare prose (zero `jinrai-table`, `jinrai-splice`, or
/// `jinrai-file` blocks) even though `ws_write_armed == true` for a writable table or structured
/// document. Instead of silently swallowing the edit request, routes into 1-shot Validator Repair
/// (carrying the user prompt + live on-disk slice context so local models self-correct immediately
/// in a clean, history-free call, and external providers surface a visible `[↻ Retry Repair]` action).
pub(crate) fn detect_missing_edit_patch_repair(
    fallback_doc: Option<&str>,
    active_sheet_hint: Option<String>,
    user_prompt: &str,
    assistant_content: &str,
    active_table_ctx: Option<&str>,
    active_structured_ctx: Option<&str>,
) -> Option<PendingValidatorRepair> {
    let rel = fallback_doc?.trim();
    if rel.is_empty() {
        return None;
    }
    let trimmed = assistant_content.trim();
    if trimmed.is_empty() || trimmed.ends_with('?') {
        return None;
    }
    let low = trimmed.to_ascii_lowercase();
    if low.contains("no changes needed")
        || low.contains("no change needed")
        || low.contains("read-only")
        || low.contains("cannot modify")
        || low.contains("cannot edit")
    {
        return None;
    }
    let p = std::path::Path::new(rel);
    if TableFileKind::from_path(p).is_some_and(|k| k.is_writable()) {
        return Some(PendingValidatorRepair {
            turn_id: String::new(),
            rel_path: rel.to_string(),
            target: active_sheet_hint,
            kind: ValidatorRepairKind::TablePatch,
            error_msg: format!(
                "Your reply was prose only and did NOT emit a fenced `jinrai-table` JSON patch block for `{rel}`, so NO cells were modified. Compute the new value from the live on-disk cell value shown above and emit ONLY a single fenced `jinrai-table` JSON block."
            ),
            failed_block: trimmed.chars().take(400).collect(),
            user_prompt: Some(user_prompt.to_string()),
            live_context: active_table_ctx.map(str::to_string),
        });
    }
    if is_structured_path(p) {
        return Some(PendingValidatorRepair {
            turn_id: String::new(),
            rel_path: rel.to_string(),
            target: None,
            kind: ValidatorRepairKind::StructuredSplice,
            error_msg: format!(
                "Your reply was prose only and did NOT emit a fenced `jinrai-splice` edit block for `{rel}`, so NO changes were applied. Emit ONLY a single fenced `jinrai-splice` block for the requested edit."
            ),
            failed_block: trimmed.chars().take(400).collect(),
            user_prompt: Some(user_prompt.to_string()),
            live_context: active_structured_ctx.map(str::to_string),
        });
    }
    None
}
