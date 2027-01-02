use crate::*;

#[derive(Default)]
pub(crate) struct SlashPromptPrep {
    pub(crate) force_ws_write: bool,
    pub(crate) auto_render_after_draw: bool,
    pub(crate) auto_render_mood_strip: bool,
    pub(crate) draw_render_overrides: RenderOverrides,
    pub(crate) extra_system_prompt: Option<String>,
    pub(crate) web_search_query: Option<String>,
    pub(crate) lock_online_off_for_turn: bool,
    pub(crate) guide_footer: Option<String>,
    pub(crate) reply_turn_kind: TurnKind,
    pub(crate) consume_vision_images: bool,
    pub(crate) fresh_vision_context: bool,
    pub(crate) forced_comfy_role: Option<WorkflowRole>,
    pub(crate) forced_comfy_source: Option<PathBuf>,
    pub(crate) edit_resolution_override: Option<u32>,
    pub(crate) edit_extra_sources: Vec<PathBuf>,
}

impl JinraiApp {
    pub(crate) fn resolve_session_image_token(&self, token: &str) -> Option<PathBuf> {
        let clean = token.trim();
        if clean.is_empty() {
            return None;
        }
        if let Some(desc) = find_session_image_by_hint(clean, &self.prompt.session_images) {
            let p = PathBuf::from(&desc.path);
            if p.is_file() {
                return Some(p);
            }
        }
        let direct = PathBuf::from(clean);
        if direct.is_file() {
            return Some(direct);
        }
        None
    }

    /// Dispatches explicit `/commands` and direct ComfyUI/Wikimedia re-executions.
    /// Returns `None` if the command was completely handled without calling the LLM,
    /// or `Some(SlashPromptPrep)` to proceed into the LLM runner with prepared overrides.
    pub(crate) fn try_dispatch_slash_or_direct(
        &mut self,
        prompt: &mut String,
        clear_main_prompt: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<SlashPromptPrep> {
        let mut force_ws_write = false;
        let mut auto_render_after_draw = false;
        let mut auto_render_mood_strip = false;
        let mut draw_render_overrides = RenderOverrides::default();
        let mut extra_system_prompt: Option<String> = None;
        let mut web_search_query: Option<String> = None;
        let mut lock_online_off_for_turn = false;
        let mut guide_footer: Option<String> = None;
        let mut reply_turn_kind = TurnKind::Chat;
        let mut consume_vision_images = false;
        let mut fresh_vision_context = false;
        let mut forced_comfy_role: Option<WorkflowRole> = None;
        let mut forced_comfy_source: Option<PathBuf> = None;
        let mut edit_resolution_override: Option<u32> = None;
        let mut edit_extra_sources: Vec<PathBuf> = Vec::new();

        // Inspect existing paired reply when editing an entry in place so ComfyUI / Wikimedia entries
        // re-execute directly through their original engine instead of being sent to Ollama LLM!
        let existing_edit_reply_model: Option<String> = self
            .prompt.editing_turn
            .as_ref()
            .and_then(|(edit_tid, _, _)| {
                self.turns
                    .iter()
                    .position(|t| &t.id == edit_tid)
                    .and_then(|idx| self.turns.get(idx + 1))
                    .filter(|next| next.role == "assistant")
                    .map(|next| next.model.clone())
            });
        let was_direct_comfy = existing_edit_reply_model
            .as_deref()
            .map(|m| m.starts_with("ComfyUI"))
            .unwrap_or(false);
        let was_wikimedia = existing_edit_reply_model.as_deref() == Some("Wikimedia");

        if let Some((spec, arg)) = parse_slash_command(&prompt) {
            self.record_prompt_history_entry(&prompt);
            let is_editing = self.prompt.editing_turn.is_some();
            match spec.cmd {
                "/create-image" => {
                    if !self.comfy.diffusion_enabled {
                        self.status_text = SharedString::from(
                            "Enable Diffusion (Ctrl+Shift+G) first to use /create-image",
                        );
                        cx.notify();
                        return None;
                    }
                    let parsed = match parse_comfy_multiline_command(
                        prompt,
                        "/create-image",
                        &self.comfy.workflows,
                    ) {
                        Ok(p) => p,
                        Err(err) => {
                            self.on_prompt_changed(cx);
                            self.status_text = SharedString::from(err.display_message());
                            cx.notify();
                            return None;
                        }
                    };
                    if clear_main_prompt {
                        self.prompt.input.update(cx, |input, cx| {
                            input.set_value("", window, cx);
                        });
                        self.clear_prompt_transient_ui();
                    }
                    if let Some(edit_src) = self.comfy.editing_source_image.clone() {
                        let session_id = self.active_session_id.clone();
                        let fname = edit_src
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("image");
                        let stored_user = format!("/edit-image\n{fname}: {}", parsed.body);
                        self.record_prompt_history_entry(&parsed.body);
                        if let Ok(turn) =
                            self.store
                                .append_turn(&session_id, "user", &stored_user, "", "")
                        {
                            self.turns.push(turn);
                            self.sync_results_views(Some(window), cx);
                        }
                        self.edit_image_in_comfy(
                            edit_src,
                            parsed.body,
                            None,
                            None,
                            parsed.overrides.batch_count,
                            cx,
                        );
                        return None;
                    }
                    let session_id = self.active_session_id.clone();
                    let stored_user = prompt.trim().to_string();
                    self.record_prompt_history_entry(&stored_user);
                    let in_place_uid = if let Some((edit_tid, _, _)) = self.prompt.editing_turn.take() {
                        self.prompt.edit_saved_draft.clear();
                        let _ = self.store.update_turn_content(&edit_tid, &stored_user);
                        self.turns = self.store.list_turns(&session_id).unwrap_or_default();
                        self.sync_results_views(Some(window), cx);
                        Some(edit_tid)
                    } else {
                        if let Ok(turn) =
                            self.store
                                .append_turn(&session_id, "user", &stored_user, "", "")
                        {
                            self.turns.push(turn);
                            self.sync_results_views(Some(window), cx);
                        }
                        None
                    };
                    self.render_in_comfy(parsed.body, parsed.overrides, in_place_uid, cx);
                    return None;
                }
                "/edit-image" => {
                    if !self.comfy.diffusion_enabled {
                        self.status_text = SharedString::from(
                            "Enable Diffusion (Ctrl+Shift+G) first to use /edit-image",
                        );
                        cx.notify();
                        return None;
                    }
                    let parsed = match parse_comfy_multiline_command(
                        prompt,
                        "/edit-image",
                        &self.comfy.workflows,
                    ) {
                        Ok(p) => p,
                        Err(err) => {
                            self.on_prompt_changed(cx);
                            self.status_text = SharedString::from(err.display_message());
                            cx.notify();
                            return None;
                        }
                    };
                    let target_img = if let Some(ref hint) = parsed.source_image_hint {
                        find_session_image_by_hint(hint, &self.prompt.session_images)
                            .map(|d| PathBuf::from(&d.path))
                            .filter(|p| p.is_file())
                            .or_else(|| self.resolve_target_active_image())
                    } else {
                        self.resolve_target_active_image()
                    };
                    let Some(target_img) = target_img else {
                        self.status_text = SharedString::from(
                            "No Active Image yet — render an image or right-click one → Set as Active Image",
                        );
                        cx.notify();
                        return None;
                    };
                    if clear_main_prompt {
                        self.prompt.input.update(cx, |input, cx| {
                            input.set_value("", window, cx);
                        });
                        self.clear_prompt_transient_ui();
                    }
                    let wf_ov = parsed
                        .overrides
                        .workflow
                        .or_else(|| self.comfy.edit_override_workflow.take());
                    let res_ov = parsed
                        .edit_resolution
                        .or_else(|| self.comfy.edit_override_res.take());
                    if self.comfy.editing_source_image.take().is_some() {
                        self.comfy.edit_override_workflow = None;
                        self.comfy.edit_override_res = None;
                        self.restore_bar_mode_after_staged_clear(Some(window), cx);
                    }
                    let session_id = self.active_session_id.clone();
                    let fname = target_img
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("image");
                    let stored_user = format!("/edit-image ({fname})\n{}", parsed.body);
                    self.record_prompt_history_entry(&prompt);
                    if let Ok(turn) =
                        self.store
                            .append_turn(&session_id, "user", &stored_user, "", "")
                    {
                        self.turns.push(turn);
                        self.sync_results_views(Some(window), cx);
                    }
                    self.edit_image_in_comfy(
                        target_img,
                        parsed.body,
                        wf_ov,
                        res_ov,
                        parsed.overrides.batch_count,
                        cx,
                    );
                    return None;
                }
                "/pose-image" => {
                    if !self.comfy.diffusion_enabled {
                        self.status_text = SharedString::from(
                            "Enable Diffusion (Ctrl+Shift+G) first to use /pose-image",
                        );
                        cx.notify();
                        return None;
                    }
                    let parsed = match parse_comfy_multiline_command(
                        prompt,
                        "/pose-image",
                        &self.comfy.workflows,
                    ) {
                        Ok(p) => p,
                        Err(err) => {
                            self.on_prompt_changed(cx);
                            self.status_text = SharedString::from(err.display_message());
                            cx.notify();
                            return None;
                        }
                    };
                    let target_imgs = if let Some(ref hint) = parsed.source_image_hint {
                        if let Some(found) =
                            find_session_image_by_hint(hint, &self.prompt.session_images)
                                .map(|d| PathBuf::from(&d.path))
                                .filter(|p| p.is_file())
                        {
                            vec![found]
                        } else {
                            self.resolve_target_pose_images()
                        }
                    } else {
                        self.resolve_target_pose_images()
                    };
                    if target_imgs.is_empty() {
                        self.status_text = SharedString::from(
                            "No Subject / Active Image yet — attach a Pose reference or set an Active Image first",
                        );
                        cx.notify();
                        return None;
                    }
                    if clear_main_prompt {
                        self.prompt.input.update(cx, |input, cx| {
                            input.set_value("", window, cx);
                        });
                        self.clear_prompt_transient_ui();
                    }
                    let mut pose_overrides = parsed.overrides;
                    if !self.comfy.posing_source_images.is_empty() {
                        if pose_overrides.workflow.is_none() {
                            pose_overrides.workflow = self.comfy.pose_override_workflow.take();
                        } else {
                            self.comfy.pose_override_workflow = None;
                        }
                        if pose_overrides.aspect_ratio.is_none() {
                            pose_overrides.aspect_ratio = self.comfy.pose_override_ar.take();
                        } else {
                            self.comfy.pose_override_ar = None;
                        }
                        self.comfy.posing_source_images.clear();
                        self.restore_bar_mode_after_staged_clear(Some(window), cx);
                    }
                    let session_id = self.active_session_id.clone();
                    let fname = target_imgs[0]
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("image");
                    let extra_cnt = if target_imgs.len() > 1 {
                        format!(" +{}", target_imgs.len() - 1)
                    } else {
                        String::new()
                    };
                    let (final_body, _) = ensure_pose_subject_placeholder(&parsed.body, "{SUBJECT}");
                    let stored_user = format!("/pose-image ({fname}{extra_cnt})\n{final_body}");
                    self.record_prompt_history_entry(&prompt);
                    if let Ok(turn) =
                        self.store
                            .append_turn(&session_id, "user", &stored_user, "", "")
                    {
                        self.turns.push(turn);
                        self.sync_results_views(Some(window), cx);
                    }
                    self.pose_image_in_comfy(target_imgs, parsed.body, pose_overrides, cx);
                    return None;
                }
                "/inpaint-image" | "/inpaint" => {
                    self.set_config_bar_mode(ModelBarMode::ComfyInpaint, Some(window), cx);
                    let inp_wfs = workflows_for_role(&self.comfy.workflows, WorkflowRole::Inpaint);
                    let mut wf_override: Option<String> = None;
                    let mut target_img: Option<PathBuf> = None;
                    let mut prompt_tokens: Vec<&str> = Vec::new();
                    for tok in arg.split_whitespace() {
                        let clean = tok.trim_matches(|c| c == '(' || c == ')');
                        if wf_override.is_none()
                            && let Some(w) = inp_wfs.iter().find(|w| w.stem.eq_ignore_ascii_case(clean))
                        {
                            wf_override = Some(w.stem.clone());
                            continue;
                        }
                        if target_img.is_none()
                            && let Some(found) = self.resolve_session_image_token(clean)
                        {
                            target_img = Some(found);
                            continue;
                        }
                        prompt_tokens.push(tok);
                    }
                    let Some(img_path) = target_img.or_else(|| self.resolve_target_active_image())
                    else {
                        self.status_text = SharedString::from(
                            "No Active Image yet — render an image or pick one in Deck first",
                        );
                        cx.notify();
                        return None;
                    };
                    if clear_main_prompt {
                        self.prompt.input.update(cx, |input, cx| {
                            input.set_value("", window, cx);
                        });
                        self.clear_prompt_transient_ui();
                    }
                    self.record_prompt_history_entry(&prompt);
                    self.open_kobo_studio(
                        img_path,
                        KoboTool::Mask,
                        wf_override,
                        None,
                        Some(prompt_tokens.join(" ")),
                        window,
                        cx,
                    );
                    return None;
                }
                "/erase-image" | "/erase" => {
                    self.set_config_bar_mode(ModelBarMode::ComfyInpaint, Some(window), cx);
                    let mut target_img: Option<PathBuf> = None;
                    for tok in arg.split_whitespace() {
                        let clean = tok.trim_matches(|c| c == '(' || c == ')');
                        if let Some(found) = self.resolve_session_image_token(clean) {
                            target_img = Some(found);
                            break;
                        }
                    }
                    let Some(img_path) = target_img.or_else(|| self.resolve_target_active_image())
                    else {
                        self.status_text = SharedString::from(
                            "No Active Image yet — render an image or pick one in Deck first",
                        );
                        cx.notify();
                        return None;
                    };
                    if clear_main_prompt {
                        self.prompt.input.update(cx, |input, cx| {
                            input.set_value("", window, cx);
                        });
                        self.clear_prompt_transient_ui();
                    }
                    self.record_prompt_history_entry(&prompt);
                    self.open_kobo_studio(
                        img_path,
                        KoboTool::Erase,
                        None,
                        None,
                        None,
                        window,
                        cx,
                    );
                    return None;
                }
                "/outpaint-image" | "/outpaint" => {
                    self.set_config_bar_mode(ModelBarMode::ComfyInpaint, Some(window), cx);
                    let inp_wfs = workflows_for_role(&self.comfy.workflows, WorkflowRole::Inpaint);
                    let mut wf_override: Option<String> = None;
                    let mut aspect_override: Option<String> = None;
                    let mut target_img: Option<PathBuf> = None;
                    let mut prompt_tokens: Vec<&str> = Vec::new();
                    for tok in arg.split_whitespace() {
                        let clean = tok.trim_matches(|c| c == '(' || c == ')');
                        if wf_override.is_none()
                            && let Some(w) = inp_wfs.iter().find(|w| w.stem.eq_ignore_ascii_case(clean))
                        {
                            wf_override = Some(w.stem.clone());
                            continue;
                        }
                        if aspect_override.is_none()
                            && (clean.contains(':')
                                || matches!(
                                    clean.to_ascii_lowercase().as_str(),
                                    "16:9" | "9:16" | "4:3" | "3:4" | "1:1" | "3:2" | "2:3" | "21:9"
                                ))
                            && clean.split(':').all(|p| !p.is_empty() && p.parse::<u32>().is_ok())
                        {
                            aspect_override = Some(clean.to_string());
                            continue;
                        }
                        if target_img.is_none()
                            && let Some(found) = self.resolve_session_image_token(clean)
                        {
                            target_img = Some(found);
                            continue;
                        }
                        prompt_tokens.push(tok);
                    }
                    let Some(img_path) = target_img.or_else(|| self.resolve_target_active_image())
                    else {
                        self.status_text = SharedString::from(
                            "No Active Image yet — render an image or pick one in Deck first",
                        );
                        cx.notify();
                        return None;
                    };
                    if clear_main_prompt {
                        self.prompt.input.update(cx, |input, cx| {
                            input.set_value("", window, cx);
                        });
                        self.clear_prompt_transient_ui();
                    }
                    self.record_prompt_history_entry(&prompt);
                    self.open_kobo_studio(
                        img_path,
                        KoboTool::Outpaint,
                        wf_override,
                        aspect_override,
                        Some(prompt_tokens.join(" ")),
                        window,
                        cx,
                    );
                    return None;
                }
                "/cutout-image" | "/cutout" => {
                    if !self.comfy.diffusion_enabled {
                        self.status_text = SharedString::from(
                            "Enable Diffusion (Ctrl+Shift+G) first to use /cutout-image",
                        );
                        cx.notify();
                        return None;
                    }
                    self.set_config_bar_mode(ModelBarMode::ComfyCutout, Some(window), cx);
                    let cut_wfs = workflows_for_role(&self.comfy.workflows, WorkflowRole::Cutout);
                    let mut wf_override: Option<String> = None;
                    let mut target_img: Option<PathBuf> = None;
                    for tok in arg.split_whitespace() {
                        let clean = tok.trim_matches(|c| c == '(' || c == ')');
                        if wf_override.is_none()
                            && let Some(w) = cut_wfs.iter().find(|w| w.stem.eq_ignore_ascii_case(clean))
                        {
                            wf_override = Some(w.stem.clone());
                            continue;
                        }
                        if target_img.is_none()
                            && let Some(found) = self.resolve_session_image_token(clean)
                        {
                            target_img = Some(found);
                            continue;
                        }
                    }
                    let Some(img_path) = target_img.or_else(|| self.resolve_target_active_image())
                    else {
                        self.status_text = SharedString::from(
                            "No Active Image yet — render an image or right-click one → Set as Active Image",
                        );
                        cx.notify();
                        return None;
                    };
                    if clear_main_prompt {
                        self.prompt.input.update(cx, |input, cx| {
                            input.set_value("", window, cx);
                        });
                        self.clear_prompt_transient_ui();
                    }
                    self.record_prompt_history_entry(&prompt);
                    self.cutout_image_in_comfy(img_path, wf_override, cx);
                    return None;
                }
                "/crop-image" | "/crop" => {
                    let mut aspect_override: Option<String> = None;
                    let mut target_img: Option<PathBuf> = None;
                    for tok in arg.split_whitespace() {
                        let clean = tok.trim_matches(|c| c == '(' || c == ')');
                        if aspect_override.is_none()
                            && clean.contains(':')
                            && clean.split(':').all(|p| !p.is_empty() && p.parse::<u32>().is_ok())
                        {
                            aspect_override = Some(clean.to_string());
                            continue;
                        }
                        if target_img.is_none()
                            && let Some(found) = self.resolve_session_image_token(clean)
                        {
                            target_img = Some(found);
                        }
                    }
                    let Some(img_path) = target_img.or_else(|| self.resolve_target_active_image())
                    else {
                        self.status_text = SharedString::from(
                            "No Active Image yet — render an image or pick one in Deck first",
                        );
                        cx.notify();
                        return None;
                    };
                    if clear_main_prompt {
                        self.prompt.input.update(cx, |input, cx| {
                            input.set_value("", window, cx);
                        });
                        self.clear_prompt_transient_ui();
                    }
                    self.record_prompt_history_entry(&prompt);
                    self.open_kobo_studio(
                        img_path,
                        KoboTool::Crop,
                        None,
                        aspect_override,
                        None,
                        window,
                        cx,
                    );
                    return None;
                }
                "/upscale-image" => {
                    self.set_config_bar_mode(ModelBarMode::ComfyUpscale, Some(window), cx);
                    if !self.comfy.diffusion_enabled {
                        self.status_text = SharedString::from(
                            "Enable Diffusion (Ctrl+Shift+G) first to use /upscale-image",
                        );
                        cx.notify();
                        return None;
                    }
                    let Some(target_img) = self.resolve_target_active_image() else {
                        self.status_text = SharedString::from(
                            "No Active Image yet — render an image or right-click one → Set as Active Image",
                        );
                        cx.notify();
                        return None;
                    };
                    let mut wf_override: Option<String> = None;
                    let mut scale_override: Option<f64> = None;
                    let mut unknown_tokens: Vec<&str> = Vec::new();
                    let up_wfs = workflows_for_role(&self.comfy.workflows, WorkflowRole::Upscale);
                    for tok in arg.split_whitespace() {
                        if wf_override.is_none()
                            && let Some(w) = up_wfs
                                .iter()
                                .find(|w| w.stem.eq_ignore_ascii_case(tok))
                        {
                            wf_override = Some(w.stem.clone());
                            continue;
                        }
                        let low = tok.to_ascii_lowercase();
                        if scale_override.is_none()
                            && (low.ends_with('x') || low.ends_with('×'))
                            && let Ok(v) = low
                                .trim_end_matches('×')
                                .trim_end_matches('x')
                                .parse::<f64>()
                            && (1.0..=8.0).contains(&v)
                        {
                            scale_override = Some(v);
                            continue;
                        }
                        unknown_tokens.push(tok);
                    }
                    if !unknown_tokens.is_empty() {
                        self.status_text = SharedString::from(format!(
                            "Unknown /upscale-image option(s): {} — expected an upscale workflow or scale like 2x, 3x, 4x",
                            unknown_tokens.join(", ")
                        ));
                        cx.notify();
                        return None;
                    }
                    if clear_main_prompt {
                        self.prompt.input.update(cx, |input, cx| {
                            input.set_value("", window, cx);
                        });
                        self.clear_prompt_transient_ui();
                    }
                    self.record_prompt_history_entry(&prompt);
                    self.upscale_image_in_comfy(target_img, wf_override, scale_override, cx);
                    return None;
                }
                "/render" => {
                    if !self.comfy.diffusion_enabled {
                        self.status_text = SharedString::from(
                            "Enable Diffusion (Ctrl+Shift+G) first to render in ComfyUI",
                        );
                        cx.notify();
                        return None;
                    }
                    if clear_main_prompt {
                        self.prompt.input.update(cx, |input, cx| {
                            input.set_value("", window, cx);
                        });
                        self.clear_prompt_transient_ui();
                    }
                    let in_place_uid = self.prompt.editing_turn.take().map(|(id, _, _)| {
                        self.prompt.edit_saved_draft.clear();
                        id
                    });
                    self.render_latest_prompt_card(&arg, in_place_uid, window, cx);
                    return None;
                }
                "/search-picture" => {
                    if !self.llm.online_enabled {
                        self.status_text = SharedString::from(
                            "Enable Search (Ctrl+Shift+W) first to use /search-picture",
                        );
                        cx.notify();
                        return None;
                    }
                    if arg.is_empty() {
                        self.status_text = SharedString::from("Usage: /search-picture <subject>");
                        cx.notify();
                        return None;
                    }
                    if clear_main_prompt {
                        self.prompt.input.update(cx, |input, cx| {
                            input.set_value("", window, cx);
                        });
                        self.clear_prompt_transient_ui();
                    }
                    let in_place_uid = self.prompt.editing_turn.take().map(|(id, _, _)| {
                        self.prompt.edit_saved_draft.clear();
                        id
                    });
                    self.run_pic_lookup(arg, in_place_uid, window, cx);
                    return None;
                }
                "/render-image-prompt" => {
                    if !self.comfy.diffusion_enabled {
                        self.status_text = SharedString::from(
                            "Enable Diffusion (Ctrl+Shift+G) first to use /render-image-prompt",
                        );
                        cx.notify();
                        return None;
                    }
                    let parsed = match parse_comfy_multiline_command(
                        prompt,
                        "/render-image-prompt",
                        &self.comfy.workflows,
                    ) {
                        Ok(p) => p,
                        Err(err) => {
                            self.on_prompt_changed(cx);
                            self.status_text = SharedString::from(err.display_message());
                            cx.notify();
                            return None;
                        }
                    };
                    auto_render_after_draw = true;
                    draw_render_overrides = parsed.overrides;
                    lock_online_off_for_turn = true;
                    extra_system_prompt = Some(self.build_live_draw_system_prompt());
                    reply_turn_kind = TurnKind::DrawPrompt;
                    *prompt = parsed.body;
                }
                "/draft-image-edit" | "/render-image-edit" => {
                    let is_render_edit = spec.cmd == "/render-image-edit";
                    if is_render_edit && !self.comfy.diffusion_enabled {
                        self.status_text = SharedString::from(
                            "Enable Diffusion (Ctrl+Shift+G) first to use /render-image-edit",
                        );
                        cx.notify();
                        return None;
                    }
                    let parsed = match parse_comfy_multiline_command(
                        prompt,
                        spec.cmd,
                        &self.comfy.workflows,
                    ) {
                        Ok(p) => p,
                        Err(err) => {
                            self.on_prompt_changed(cx);
                            self.status_text = SharedString::from(err.display_message());
                            cx.notify();
                            return None;
                        }
                    };
                    // Resolve target source image(s): explicit `(image)` hint -> attached Vision images
                    // -> staged Edit images -> Active Image.
                    let mut target_imgs: Vec<PathBuf> = Vec::new();
                    if let Some(ref hint) = parsed.source_image_hint
                        && let Some(p) = self.resolve_session_image_token(hint)
                    {
                        target_imgs.push(p);
                    }
                    if target_imgs.is_empty() && !self.prompt.vision_images.is_empty() {
                        target_imgs = self.prompt.vision_images.iter().take(4).cloned().collect();
                    }
                    if target_imgs.is_empty() {
                        let staged = self.all_staged_edit_images();
                        if !staged.is_empty() {
                            target_imgs = staged.into_iter().take(4).collect();
                        }
                    }
                    if target_imgs.is_empty()
                        && let Some(active_img) = self.resolve_target_active_image()
                    {
                        target_imgs.push(active_img);
                    }
                    if target_imgs.is_empty() {
                        self.status_text = SharedString::from(format!(
                            "Attach an image (Ctrl+V / 👁) or set an Active Image first to use {}",
                            spec.cmd
                        ));
                        cx.notify();
                        return None;
                    }
                    // Ensure the Vision LLM sees the exact target image(s) (and records them on the user turn!)
                    self.prompt.vision_images = target_imgs.clone();
                    extra_system_prompt = Some(build_vision_edit_rewrite_system_prompt(
                        "edit",
                        target_imgs.len(),
                        is_render_edit,
                    ));
                    lock_online_off_for_turn = true;
                    consume_vision_images = true;
                    fresh_vision_context = true;
                    reply_turn_kind = TurnKind::EditPrompt;
                    if is_render_edit {
                        auto_render_after_draw = true;
                        draw_render_overrides = parsed.overrides;
                        edit_resolution_override = parsed.edit_resolution;
                        forced_comfy_role = Some(WorkflowRole::Edit);
                        forced_comfy_source = target_imgs.first().cloned();
                        edit_extra_sources = target_imgs.into_iter().skip(1).collect();
                    }
                    *prompt = parsed.body;
                }
                "/describe" | "/critique" | "/reverse-prompt" => {
                    let kind = match spec.cmd {
                        "/describe" => VisionActionKind::Describe,
                        "/critique" => VisionActionKind::Critique,
                        _ => VisionActionKind::ReversePrompt,
                    };
                    if self.prompt.vision_images.is_empty() {
                        if let Some(active_img) = self.resolve_target_active_image() {
                            self.prompt.vision_images.push(active_img);
                        } else {
                            self.status_text = SharedString::from(format!(
                                "Attach an image (Ctrl+V / drop / 👁) or set an Active Image first to use {}",
                                spec.cmd
                            ));
                            cx.notify();
                            return None;
                        }
                    }
                    let active_wf = self.active_comfy_workflow_stem();
                    let (sys, usr) = build_vision_action_prompts(kind, &arg, active_wf.as_deref());
                    extra_system_prompt = Some(sys);
                    lock_online_off_for_turn = true;
                    consume_vision_images = true;
                    fresh_vision_context = true;
                    if kind == VisionActionKind::ReversePrompt {
                        reply_turn_kind = TurnKind::DrawPrompt;
                    }
                    *prompt = usr;
                }
                "/compare" => {
                    if self.prompt.vision_images.len() < 2 {
                        let pair = match (
                            self.deck.compare_a.as_ref().filter(|p| p.is_file()),
                            self.deck.compare_b.as_ref().filter(|p| p.is_file()),
                        ) {
                            (Some(a), Some(b)) => Some((a.clone(), b.clone())),
                            _ => None,
                        };
                        let Some((path_a, path_b)) = pair else {
                            self.status_text = SharedString::from(
                                "Set A & B in Deck Compare (or attach 2+ images in Vision strip) to use /compare",
                            );
                            cx.notify();
                            return None;
                        };
                        self.prompt.vision_images.clear();
                        self.prompt.vision_images.push(path_a);
                        self.prompt.vision_images.push(path_b);
                    }
                    let mut meta_diff_note = String::new();
                    if self.prompt.vision_images.len() == 2
                        && let (Some(ia), Some(ib)) = (
                            self.resolve_deck_item_by_path(&self.prompt.vision_images[0]),
                            self.resolve_deck_item_by_path(&self.prompt.vision_images[1]),
                        )
                    {
                        let diffs = diff_deck_items(&ia, &ib);
                        if !diffs.is_empty() {
                            meta_diff_note.push_str(
                                "\n\nKNOWN GENERATION PARAMETER DIFFERENCES (Image A vs Image B):\n",
                            );
                            for d in diffs.iter().take(8) {
                                meta_diff_note.push_str(&format!(
                                    "- {}: A = `{}` | B = `{}`\n",
                                    d.field, d.left, d.right
                                ));
                            }
                        }
                    }
                    let (mut sys, usr) = build_vision_action_prompts(
                        VisionActionKind::Compare,
                        &arg,
                        self.active_comfy_workflow_stem().as_deref(),
                    );
                    if !meta_diff_note.is_empty() {
                        sys.push_str(&meta_diff_note);
                    }
                    extra_system_prompt = Some(sys);
                    lock_online_off_for_turn = true;
                    consume_vision_images = true;
                    fresh_vision_context = true;
                    *prompt = usr;
                }
                "/diverge" => {
                    let req = parse_diverge_args(&arg);
                    if req.seed.is_empty() {
                        self.status_text = SharedString::from(
                            "Usage: /diverge [--story | --visual | --product] <idea>",
                        );
                        cx.notify();
                        return None;
                    }
                    lock_online_off_for_turn = true;
                    extra_system_prompt = Some(build_diverge_system_prompt(req.preset));
                    reply_turn_kind = if req.preset == DivergePreset::Visual {
                        TurnKind::DivergeVisual
                    } else {
                        TurnKind::Diverge
                    };
                    *prompt = format!("/diverge ({}) {}", req.preset.flag_name(), req.seed);
                }
                "/storyboard" => {
                    let req = parse_mood_args(&arg);
                    if req.concept.is_empty() {
                        self.status_text = SharedString::from("Usage: /storyboard [--go] <concept>");
                        cx.notify();
                        return None;
                    }
                    if req.auto_render && !self.comfy.diffusion_enabled {
                        self.status_text = SharedString::from(
                            "Enable Diffusion (Ctrl+Shift+G) first to use /storyboard --go",
                        );
                        cx.notify();
                        return None;
                    }
                    auto_render_mood_strip = req.auto_render;
                    lock_online_off_for_turn = true;
                    extra_system_prompt = Some(build_mood_strip_system_prompt());
                    reply_turn_kind = TurnKind::Mood;
                    *prompt = if req.auto_render {
                        format!("/storyboard --go {}", req.concept)
                    } else {
                        format!("/storyboard {}", req.concept)
                    };
                }
                "/draft-image-prompt" => {
                    let parsed = match parse_comfy_multiline_command(
                        prompt,
                        "/draft-image-prompt",
                        &self.comfy.workflows,
                    ) {
                        Ok(p) => p,
                        Err(err) => {
                            self.on_prompt_changed(cx);
                            self.status_text = SharedString::from(err.display_message());
                            cx.notify();
                            return None;
                        }
                    };
                    lock_online_off_for_turn = true;
                    extra_system_prompt = Some(build_prompt_draft_system_prompt().to_string());
                    reply_turn_kind = TurnKind::DrawPrompt;
                    *prompt = parsed.body;
                }
                "/search-web" => {
                    if !self.llm.online_enabled {
                        self.status_text = SharedString::from(
                            "Enable Search (Ctrl+Shift+W) first to use /search-web",
                        );
                        cx.notify();
                        return None;
                    }
                    if arg.is_empty() {
                        self.status_text = SharedString::from("Usage: /search-web <search query>");
                        cx.notify();
                        return None;
                    }
                    web_search_query = Some(arg.clone());
                    *prompt = arg;
                }
                "/write-file" | "/write" => {
                    if self.workspace.dir.is_none() {
                        self.status_text =
                            SharedString::from("Attach a Workspace folder first (Alt+W)");
                        cx.notify();
                        return None;
                    }
                    if arg.is_empty() {
                        self.status_text =
                            SharedString::from("Usage: /write-file <describe the change>");
                        cx.notify();
                        return None;
                    }
                    force_ws_write = true;
                    lock_online_off_for_turn = true;
                    *prompt = arg;
                }
                _ if !is_editing => {
                    if clear_main_prompt {
                        self.prompt.input.update(cx, |input, cx| {
                            input.set_value("", window, cx);
                        });
                        self.clear_prompt_transient_ui();
                    }
                    match spec.cmd {
                        "/compact" => {
                            self.compact_session(cx);
                            return None;
                        }
                        "/copy" => {
                            self.copy_last_reply(cx);
                            return None;
                        }
                        "/ws" => {
                            self.toggle_workspace_panel(Some(window), cx);
                            return None;
                        }
                        "/new-file" | "/new" => {
                            if let Some(root) = self.ensure_session_workspace_dir(Some(window), cx) {
                                match create_empty_workspace_files(&root, &arg) {
                                    Ok(created) => {
                                        self.refresh_workspace_files();
                                        if let Some(first) = created.first() {
                                            if !self.layout.doc_col_open {
                                                self.layout.doc_col_open = true;
                                                self.persist_session_layout();
                                            }
                                            self.open_workspace_doc(first, Some(window), cx);
                                        }
                                        self.refresh_predictive_sources();
                                        if created.len() == 1 {
                                            self.status_text = SharedString::from(format!(
                                                "Created empty file '{}'",
                                                created[0]
                                            ));
                                        } else {
                                            self.status_text = SharedString::from(format!(
                                                "Created {} files: {}",
                                                created.len(),
                                                created.join(", ")
                                            ));
                                        }
                                    }
                                    Err(err) => {
                                        self.status_text =
                                            SharedString::from(format!("Create file failed: {err}"));
                                    }
                                }
                            }
                            cx.notify();
                            return None;
                        }
                        "/scaffold" => {
                            let Some(kind) = ProjectScaffoldKind::parse(&arg) else {
                                self.status_text = SharedString::from(
                                    "Usage: /scaffold story | business | novel",
                                );
                                cx.notify();
                                return None;
                            };
                            let Some(root) = self.ensure_session_workspace_dir(Some(window), cx) else {
                                return None;
                            };
                            let sid = self.active_session_id.clone();
                            let cmd_text = format!("/scaffold {arg}");
                            if let Ok(u) = self.store.append_turn(&sid, "user", &cmd_text, "", "") {
                                self.turns.push(u);
                            }
                            let reply = match scaffold_project_workspace(&root, kind) {
                                Ok(created) => {
                                    self.refresh_workspace_files();
                                    self.open_workspace_doc(
                                        kind.default_open_file(),
                                        Some(window),
                                        cx,
                                    );
                                    self.refresh_predictive_sources();
                                    if created.is_empty() {
                                        format!(
                                            "{} workspace scaffold files already exist.",
                                            kind.label()
                                        )
                                    } else {
                                        let list = created
                                            .iter()
                                            .map(|p| format!("- `{p}`"))
                                            .collect::<Vec<_>>()
                                            .join("\n");
                                        format!(
                                            "### {} Workspace Initialized\n\nCreated:\n{list}\n\n*Pinned KV-cache context pack is now active automatically when chatting or running `/write`.*",
                                            kind.label()
                                        )
                                    }
                                }
                                Err(err) => format!("Failed to scaffold {}: {err}", kind.label()),
                            };
                            if let Ok(a) = self.store.append_turn(&sid, "assistant", &reply, "", "") {
                                self.turns.push(a);
                            }
                            self.sync_results_views(Some(window), cx);
                            if self.results.autoscroll {
                                self.results.scroll.scroll_to_bottom();
                            }
                            self.status_text =
                                SharedString::from(format!("{} scaffold ready", kind.label()));
                            cx.notify();
                            return None;
                        }
                        "/edit-file" | "/edit" => {
                            if arg.is_empty() {
                                self.start_edit_ws_file_in_prompt(None, window, cx);
                                return None;
                            }
                            if arg.contains("::") {
                                self.navigate_to_dataspace_address(&arg, true, Some(window), cx);
                                return None;
                            }
                            if let Some(known_rel) = self.resolve_workspace_rel_by_name(&arg) {
                                self.start_edit_ws_file_in_prompt(Some(known_rel), window, cx);
                                return None;
                            }
                            let unquoted_sheet = arg
                                .trim()
                                .trim_start_matches("[\"")
                                .trim_end_matches("\"]")
                                .trim_matches('"')
                                .trim_end_matches(['/', '!', '.']);
                            let is_active_target = self
                                .doc.active_structured
                                .as_ref()
                                .is_some_and(|d| d.find_node_by_target(&arg).is_some())
                                || self.doc.active_table.as_ref().is_some_and(|wb| {
                                    wb.sheet_index_by_name(unquoted_sheet).is_some()
                                        || parse_table_snippet_target(
                                            wb,
                                            self.doc.active_table_sheet,
                                            &arg,
                                        )
                                        .is_some()
                                })
                                || (!self.doc.active_md_tree.is_empty()
                                    && self
                                        .doc
                                        .active_md_tree
                                        .resolve_with_prose_tail(&arg)
                                        .is_some())
                                || (!self.doc.active_md_sections.is_empty()
                                    && find_markdown_section(&self.doc.active_md_sections, &arg)
                                        .is_some());
                            let is_bracket_or_xml_target = arg.trim_start().starts_with('[')
                                || arg.trim_start().starts_with('/')
                                || arg.contains("[\"");
                            let looks_like_file_path = !is_bracket_or_xml_target
                                && (arg.contains('/')
                                    || arg.ends_with(".md")
                                    || arg.ends_with(".txt")
                                    || arg.ends_with(".json")
                                    || arg.ends_with(".yaml")
                                    || arg.ends_with(".yml")
                                    || arg.ends_with(".toml")
                                    || arg.ends_with(".xml")
                                    || arg.ends_with(".csv")
                                    || arg.ends_with(".tsv")
                                    || arg.ends_with(".xlsx"));
                            if is_active_target
                                || (!looks_like_file_path
                                    && (self.doc.active_structured.is_some()
                                        || self.doc.active_table.is_some()
                                        || !self.doc.active_md_tree.is_empty()
                                        || !self.doc.active_md_sections.is_empty()
                                        || self.doc.active_pdf.is_some()
                                        || self.doc.active_html.is_some()
                                        || self.doc.active_word.is_some()
                                        || self.doc.active_deck.is_some()))
                            {
                                self.navigate_to_dataspace_address(&arg, true, Some(window), cx);
                                return None;
                            }
                            self.start_edit_ws_file_in_prompt(Some(arg), window, cx);
                            return None;
                        }
                        "/read" => {
                            if !arg.is_empty() {
                                self.open_workspace_doc(&arg, Some(window), cx);
                                *prompt = format!("Let's review and discuss `{arg}`.");
                                lock_online_off_for_turn = true;
                            } else {
                                self.status_text = SharedString::from("Usage: /read <file.md>");
                                cx.notify();
                                return None;
                            }
                        }
                        "/save-file" | "/save" => {
                            if self.ensure_session_workspace_dir(Some(window), cx).is_none() {
                                return None;
                            }
                            let target = if !arg.is_empty() {
                                arg
                            } else if let Some(active) = self.workspace.active_doc.clone() {
                                active
                            } else {
                                "notes.md".to_string()
                            };
                            if let Some(last_asst) = self
                                .turns
                                .iter()
                                .rev()
                                .find(|t| t.role == "assistant" && !t.content.trim().is_empty())
                            {
                                self.propose_or_apply_ws_write(
                                    ProposedFileWrite {
                                        rel_path: target,
                                        new_content: last_asst.content.clone(),
                                    },
                                    cx,
                                );
                            } else {
                                self.status_text =
                                    SharedString::from("No assistant reply to save yet");
                                cx.notify();
                            }
                            return None;
                        }
                        "/open-file" | "/open" => {
                            if let (Some(root), false) = (self.workspace.dir.clone(), arg.is_empty()) {
                                match resolve_workspace_path(&root, &arg, false) {
                                    Ok((abs, _rel)) => {
                                        open_external_target(&format!("file://{}", abs.display()));
                                        self.status_text =
                                            SharedString::from(format!("Opened {}", abs.display()));
                                    }
                                    Err(err) => {
                                        self.status_text =
                                            SharedString::from(format!("Cannot open '{arg}': {err}"));
                                    }
                                }
                            } else {
                                self.status_text = SharedString::from(
                                    "Attach a Workspace folder & pass a filename: /open <file>",
                                );
                            }
                            cx.notify();
                            return None;
                        }
                        "/table" => {
                            let Some(root) = self.workspace.dir.clone() else {
                                self.status_text = SharedString::from(
                                    "Attach a Workspace folder (Alt+W) and open a .csv / .tsv / .xlsx file first",
                                );
                                cx.notify();
                                return None;
                            };
                            let parts: Vec<&str> = arg.split_whitespace().collect();
                            match parts.as_slice() {
                                [] => {
                                    if let Some((rel, report)) = self.doc.active_table.as_ref().map(|wb| {
                                        (
                                            wb.rel_path.clone(),
                                            build_table_context_for_llm(
                                                wb,
                                                self.doc.active_table_sheet,
                                                "",
                                                15,
                                                false,
                                            ),
                                        )
                                    }) {
                                        let sid = self.active_session_id.clone();
                                        if let Ok(u) = self.store.append_turn(&sid, "user", "/table", "", "") {
                                            self.turns.push(u);
                                        }
                                        if let Ok(a) = self.store.append_turn(&sid, "assistant", &report, "", "") {
                                            self.turns.push(a);
                                        }
                                        self.sync_results_views(Some(window), cx);
                                        if self.results.autoscroll {
                                            self.results.scroll.scroll_to_bottom();
                                        }
                                        self.status_text = SharedString::from(format!(
                                            "Table summary generated for {rel}"
                                        ));
                                    } else {
                                        self.status_text = SharedString::from(
                                            "Open a .csv, .tsv, or .xlsx file first (Ctrl+P)",
                                        );
                                    }
                                }
                                ["sheet", name @ ..] if !name.is_empty() => {
                                    let target_name = name.join(" ");
                                    if let Some(idx) = self
                                        .doc.active_table
                                        .as_ref()
                                        .and_then(|wb| wb.sheet_index_by_name(&target_name))
                                    {
                                        self.doc.active_table_sheet = idx;
                                        self.doc.active_table_page = 0;
                                        self.doc.active_table_selected_col = None;
                                        self.status_text = SharedString::from(format!(
                                            "Switched to sheet '{target_name}'"
                                        ));
                                    } else {
                                        self.status_text = SharedString::from(format!(
                                            "Sheet not found: '{target_name}'"
                                        ));
                                    }
                                }
                                ["delim" | "delimiter", spec] => {
                                    if let Some(d) = DelimitedConfig::parse_delimiter(spec) {
                                        self.update_active_table_delim_config(
                                            |c| c.delimiter = d,
                                            Some(window),
                                            cx,
                                        );
                                    } else {
                                        self.status_text = SharedString::from(
                                            "Usage: /table delim , | tab | pipe | semi | <single-char>",
                                        );
                                    }
                                }
                                ["header" | "headers", val] => {
                                    let on = matches!(
                                        val.to_ascii_lowercase().as_str(),
                                        "on" | "true" | "1" | "yes"
                                    );
                                    self.update_active_table_delim_config(
                                        |c| c.has_header = on,
                                        Some(window),
                                        cx,
                                    );
                                }
                                ["quotes" | "quote", val] => {
                                    let on = matches!(
                                        val.to_ascii_lowercase().as_str(),
                                        "on" | "true" | "1" | "yes"
                                    );
                                    self.update_active_table_delim_config(
                                        |c| c.double_quoted = on,
                                        Some(window),
                                        cx,
                                    );
                                }
                                ["write-quotes" | "write_quotes", val] => {
                                    if let Some(pol) = QuoteWritePolicy::parse(val) {
                                        self.update_active_table_delim_config(
                                            |c| c.quote_on_write = pol,
                                            Some(window),
                                            cx,
                                        );
                                    } else {
                                        self.status_text = SharedString::from(
                                            "Usage: /table write-quotes minimal | always | never",
                                        );
                                    }
                                }
                                ["export", out_rel] => {
                                    if let Some(wb) = self.doc.active_table.as_ref().cloned() {
                                        match export_workbook_to_path(
                                            &root,
                                            out_rel,
                                            &wb,
                                            self.doc.active_table_sheet,
                                        ) {
                                            Ok((written, bytes)) => {
                                                self.refresh_workspace_files();
                                                self.refresh_predictive_sources();
                                                self.status_text = SharedString::from(format!(
                                                    "Exported {written} ({:.1} KiB)",
                                                    bytes as f64 / 1024.0
                                                ));
                                            }
                                            Err(err) => {
                                                self.status_text = SharedString::from(format!(
                                                    "Export failed: {err}"
                                                ));
                                            }
                                        }
                                    } else {
                                        self.status_text = SharedString::from(
                                            "Open a table file first before exporting",
                                        );
                                    }
                                }
                                _ => {
                                    self.status_text = SharedString::from(
                                        "Usage: /table [sheet <name> | delim <char|tab> | header on|off | quotes on|off | write-quotes minimal|always|never | export <out.xlsx|out.csv>]",
                                    );
                                }
                            }
                            cx.notify();
                            return None;
                        }
                        "/validate" => {
                            self.validate_active_structured_doc_to_results(Some(window), cx);
                            return None;
                        }
                        "/format" => {
                            let sub = arg.trim();
                            if sub.eq_ignore_ascii_case("check")
                                || sub.eq_ignore_ascii_case("validate")
                            {
                                self.validate_active_structured_doc_to_results(Some(window), cx);
                            } else {
                                self.format_active_structured_doc(cx);
                            }
                            return None;
                        }
                        "/go" => {
                            self.navigate_to_dataspace_address(&arg, false, Some(window), cx);
                            return None;
                        }
                        "/pin" => {
                            self.handle_pin_slash_command(&arg, cx);
                            return None;
                        }
                        "/unpin" => {
                            self.handle_unpin_slash_command(&arg, cx);
                            return None;
                        }
                        "/collage" => {
                            self.toggle_collage_layout(cx);
                            return None;
                        }
                        "/deck" => {
                            self.handle_deck_slash_command(&arg, Some(window), cx);
                            return None;
                        }
                        "/spark" => {
                            let cat = SparkCategory::parse(&arg);
                            self.run_offline_spark_turn(cat, Some(window), cx);
                            return None;
                        }
                        "/moodboard" => {
                            self.handle_board_slash_command(&arg, Some(window), cx);
                            return None;
                        }
                        "/yank" => {
                            if arg.trim().is_empty() {
                                self.start_edit_ws_snippet_in_prompt(None, window, cx);
                            } else {
                                self.navigate_to_dataspace_address(&arg, true, Some(window), cx);
                            }
                            return None;
                        }
                        "/manuscript" => {
                            let Some(root) = self.workspace.dir.clone() else {
                                self.status_text = SharedString::from(
                                    "Attach a Workspace folder (Alt+W) first, then run `/manuscript init`",
                                );
                                cx.notify();
                                return None;
                            };
                            let sid = self.active_session_id.clone();
                            let cmd_text = if arg.is_empty() {
                                "/manuscript".to_string()
                            } else {
                                format!("/manuscript {arg}")
                            };
                            if let Ok(u) = self.store.append_turn(&sid, "user", &cmd_text, "", "") {
                                self.turns.push(u);
                            }
                            let reply = if arg.eq_ignore_ascii_case("init") {
                                match scaffold_manuscript_workspace(&root) {
                                    Ok(created) => {
                                        self.refresh_workspace_files();
                                        self.open_workspace_doc(
                                            "chapters/01-opening.md",
                                            Some(window),
                                            cx,
                                        );
                                        if created.is_empty() {
                                            "Manuscript structure already exists (`bible/`, `outline/`, `chapters/`).".to_string()
                                        } else {
                                            let list = created
                                                .iter()
                                                .map(|p| format!("- `{p}`"))
                                                .collect::<Vec<_>>()
                                                .join("\n");
                                            format!(
                                                "### Manuscript Workspace Initialized\n\nCreated:\n{list}\n\n*Context Pack is now active automatically when chatting or running `/write`.*"
                                            )
                                        }
                                    }
                                    Err(err) => format!("Failed to scaffold manuscript: {err}"),
                                }
                            } else {
                                self.refresh_workspace_files();
                                let st = analyze_manuscript(&root);
                                let delta_str = self
                                    .workspace.manuscript_baseline_words
                                    .as_ref()
                                    .map(|(_, base)| {
                                        let diff = st.total_words as isize - *base as isize;
                                        if diff > 0 {
                                            format!(" (+{diff} this session)")
                                        } else if diff < 0 {
                                            format!(" ({diff} this session)")
                                        } else {
                                            String::new()
                                        }
                                    })
                                    .unwrap_or_default();
                                let mut md = format!(
                                    "### Manuscript Dashboard\n\n- **Total workspace words:** {}{delta_str} across {} docs\n- **Chapters:** {} ({} words) • **Story Bible files:** {} • **Style Guide:** {} • **Summaries:** {}\n",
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
                                } else {
                                    md.push_str("\n*Run `/manuscript init` to scaffold `bible/`, `outline/`, and `chapters/`.*\n");
                                }
                                md
                            };
                            if let Ok(a) =
                                self.store.append_turn(&sid, "assistant", &reply, "", "Manuscript")
                            {
                                self.turns.push(a);
                            }
                            self.sync_results_views(Some(window), cx);
                            if self.results.autoscroll {
                                self.results.scroll.scroll_to_bottom();
                            }
                            self.status_text = SharedString::from("Manuscript dashboard updated");
                            cx.notify();
                            return None;
                        }
                        "/radar" => {
                            if arg.eq_ignore_ascii_case("reset") {
                                self.reset_writing_analytics(cx);
                                return None;
                            }
                            let (label, target_text) = if let (Some(root), Some(rel)) =
                                (self.workspace.dir.as_ref(), self.workspace.active_doc.as_deref())
                            {
                                let content = read_workspace_file(root, rel)
                                    .map(|(_, c)| c)
                                    .unwrap_or_else(|_| self.doc.content.to_string());
                                (rel.to_string(), content)
                            } else {
                                ("Document Preview".to_string(), self.doc.content.to_string())
                            };
                            let banned = self
                                .workspace.dir
                                .as_deref()
                                .and_then(read_style_guide)
                                .map(|sg| parse_style_guide_banned_words(&sg))
                                .unwrap_or_default();
                            let report = analyze_prose(&target_text, &banned);
                            let sid = self.active_session_id.clone();
                            if let Ok(u) = self.store.append_turn(&sid, "user", "/radar", "", "") {
                                self.turns.push(u);
                            }
                            let mut md = report.format_markdown(&label);
                            if let Ok(snap) = self.store.load_writing_voice_snapshot() {
                                md.push_str(&format_voice_analytics_markdown(&snap));
                            }
                            if let Ok(a) =
                                self.store.append_turn(&sid, "assistant", &md, "", "Prose Radar")
                            {
                                self.turns.push(a);
                            }
                            self.sync_results_views(Some(window), cx);
                            if self.results.autoscroll {
                                self.results.scroll.scroll_to_bottom();
                            }
                            self.status_text = SharedString::from(format!(
                                "Prose Radar ({label}): {} echoes • {} filter verbs • {} banned",
                                report.echoes.len(),
                                report.filter_words.len(),
                                report.banned_hits.len()
                            ));
                            cx.notify();
                            return None;
                        }
                        "/summarize" => {
                            let sid = self.active_session_id.clone();
                            if let Ok(u) = self.store.append_turn(&sid, "user", "/summarize", "", "") {
                                self.turns.push(u);
                            }
                            self.sync_results_views(Some(window), cx);
                            self.summarize_active_chapter(cx);
                            return None;
                        }
                        "/continuity" => {
                            let Some(root) = self.workspace.dir.clone() else {
                                self.status_text = SharedString::from(
                                    "Attach a Workspace folder first: /continuity <term>",
                                );
                                cx.notify();
                                return None;
                            };
                            if arg.is_empty() {
                                self.status_text = SharedString::from("Usage: /continuity <name, item, or phrase>");
                                cx.notify();
                                return None;
                            }
                            let hits = search_manuscript_continuity(&root, &arg, 40);
                            let sid = self.active_session_id.clone();
                            if let Ok(u) = self.store.append_turn(
                                &sid,
                                "user",
                                &format!("/continuity {arg}"),
                                "",
                                "",
                            ) {
                                self.turns.push(u);
                            }
                            let reply = if hits.is_empty() {
                                format!("No mentions of **`{arg}`** found across this workspace.")
                            } else {
                                let mut md = format!(
                                    "### Continuity Search — `{arg}` ({} mentions)\n\n",
                                    hits.len()
                                );
                                for h in &hits {
                                    md.push_str(&format!(
                                        "- **`{}`** *(L{})*: {}\n",
                                        h.rel_path, h.line_no, h.snippet
                                    ));
                                }
                                md
                            };
                            if let Ok(a) =
                                self.store.append_turn(&sid, "assistant", &reply, "", "Continuity")
                            {
                                self.turns.push(a);
                            }
                            self.sync_results_views(Some(window), cx);
                            if self.results.autoscroll {
                                self.results.scroll.scroll_to_bottom();
                            }
                            self.status_text = SharedString::from(format!(
                                "Continuity: {} mention(s) of '{arg}'",
                                hits.len()
                            ));
                            cx.notify();
                            return None;
                        }
                        "/export" => {
                            let _ = self.run_unified_export_command(&arg, Some(window), cx);
                            return None;
                        }
                        "/chart" => {
                            self.run_chart_command(&arg, Some(window), cx);
                            return None;
                        }
                        "/filter" => {
                            self.set_table_filter_query(&arg, Some(window), cx);
                            return None;
                        }
                        "/history" => {
                            if arg.trim().eq_ignore_ascii_case("undo") {
                                self.undo_last_doc_edit(Some(window), cx);
                            } else {
                                self.open_doc_history(Some(window), cx);
                            }
                            return None;
                        }
                        "/undo-edit" => {
                            self.undo_last_doc_edit(Some(window), cx);
                            return None;
                        }
                        "/help" | "/commands" => {
                            let filter = arg.trim();
                            self.show_slash_commands_help(
                                (!filter.is_empty()).then_some(filter),
                                window,
                                cx,
                            );
                            return None;
                        }
                        "/guide" => {
                            let trimmed = arg.trim();
                            let (fast_mode, question) = if let Some(rest) =
                                trimmed.strip_prefix("--fast").or_else(|| {
                                    trimmed
                                        .strip_prefix("-f")
                                        .filter(|r| r.is_empty() || r.starts_with(char::is_whitespace))
                                }) {
                                (true, rest.trim().to_string())
                            } else {
                                (trimmed.is_empty(), trimmed.to_string())
                            };
                            let live_state = self.capture_live_app_state();
                            let hits = if question.is_empty() {
                                Vec::new()
                            } else {
                                self.store
                                    .search_app_guide(&question, 8)
                                    .unwrap_or_default()
                            };
                            let active_prov = self.active_llm_provider();
                            let llm_blocked = self.llm.selected_model.is_empty()
                                || enforce_global_online_gate(
                                    &active_prov.base_url,
                                    self.config.providers.global_online,
                                    &active_prov.name,
                                )
                                .is_err();
                            if fast_mode || llm_blocked {
                                let md = format_instant_guide_markdown(&question, &hits, &live_state);
                                if let Ok(turn) = self.store.append_turn(
                                    &self.active_session_id,
                                    "assistant",
                                    &md,
                                    "",
                                    "jinrai-guide",
                                ) {
                                    self.turns.push(turn);
                                }
                                self.sync_results_views(Some(window), cx);
                                if self.results.autoscroll {
                                    self.results.scroll.scroll_to_bottom();
                                }
                                self.status_text = SharedString::from(if question.is_empty() {
                                    "Opened Jinr.ai Interactive Guide (F1 to browse all Guides)"
                                        .to_string()
                                } else {
                                    format!(
                                        "Guide (0 tk • {} match{})",
                                        hits.len(),
                                        if hits.len() == 1 { "" } else { "es" }
                                    )
                                });
                                cx.notify();
                                return None;
                            }
                            extra_system_prompt =
                                Some(build_guide_llm_system_prompt(&hits, &live_state));
                            guide_footer = Some(format_guide_grounded_footer(&hits));
                            lock_online_off_for_turn = true;
                            *prompt = format!("/guide {question}");
                            return Some(SlashPromptPrep {
                                force_ws_write: false,
                                auto_render_after_draw: false,
                                auto_render_mood_strip: false,
                                draw_render_overrides: RenderOverrides::default(),
                                extra_system_prompt,
                                web_search_query: None,
                                lock_online_off_for_turn,
                                guide_footer,
                                reply_turn_kind: TurnKind::Report,
                                consume_vision_images: false,
                                fresh_vision_context: false,
                                ..Default::default()
                            });
                        }
                        "/vim" => {
                            self.toggle_vim_mode(window, cx);
                            return None;
                        }
                        "/spell" => {
                            self.toggle_spellcheck(cx);
                            return None;
                        }
                        "/preflight" => {
                            self.run_preflight_check(true, window, cx);
                            return None;
                        }
                        "/grammar" => {
                            match parse_grammar_args(&arg) {
                                GrammarCommand::SetEnabled(on) => {
                                    if self.prompt.grammar_enabled != on {
                                        self.toggle_grammar(cx);
                                    } else {
                                        self.status_text = SharedString::from(if on {
                                            format!(
                                                "Grammar already ON ({})",
                                                self.prompt.grammar_mode.label()
                                            )
                                        } else {
                                            "Grammar already OFF".to_string()
                                        });
                                        cx.notify();
                                    }
                                    return None;
                                }
                                GrammarCommand::SetMode(mode) => {
                                    self.set_grammar_mode(mode, true, cx);
                                    return None;
                                }
                                GrammarCommand::SetDialect(dialect) => {
                                    self.set_grammar_dialect(dialect, cx);
                                    return None;
                                }
                                GrammarCommand::IgnoreRule(rule) => {
                                    self.ignore_grammar_rule(&rule, cx);
                                    return None;
                                }
                                GrammarCommand::ResetIgnored => {
                                    self.reset_ignored_grammar_rules(cx);
                                    return None;
                                }
                                GrammarCommand::SetAutocorrect(on) => {
                                    self.set_autocorrect(on, cx);
                                    return None;
                                }
                                GrammarCommand::ResetAnalytics => {
                                    self.reset_writing_analytics(cx);
                                    return None;
                                }
                                GrammarCommand::AiProofread(focus) => {
                                    let (label, target_text) = if let (Some(root), Some(rel)) = (
                                        self.workspace.dir.as_ref(),
                                        self.workspace.active_doc.as_deref(),
                                    ) {
                                        let content = read_workspace_file(root, rel)
                                            .map(|(_, c)| c)
                                            .unwrap_or_else(|_| self.doc.content.to_string());
                                        (rel.to_string(), content)
                                    } else if !self.doc.content.trim().is_empty() {
                                        ("Active Document".to_string(), self.doc.content.to_string())
                                    } else {
                                        self.status_text = SharedString::from(
                                            "Open a document or pass text to `/proofread` — e.g. `/proofread <paste text>`",
                                        );
                                        cx.notify();
                                        return None;
                                    };
                                    let issues = self.check_text_grammar_snapshot(&target_text);
                                    let sys = build_proofread_system_prompt(
                                        &focus,
                                        self.prompt.grammar_dialect,
                                        &issues,
                                    );
                                    *prompt = format!(
                                        "Please proofread `{label}` gently while preserving my voice:\n\n{target_text}"
                                    );
                                    return Some(SlashPromptPrep {
                                        force_ws_write: false,
                                        auto_render_after_draw: false,
                                        auto_render_mood_strip: false,
                                        draw_render_overrides: RenderOverrides::default(),
                                        extra_system_prompt: Some(sys),
                                        web_search_query: None,
                                        lock_online_off_for_turn: true,
                                        guide_footer: None,
                                        reply_turn_kind: TurnKind::Report,
                                        consume_vision_images: false,
                                        fresh_vision_context: false,
                                        ..Default::default()
                                    });
                                }
                                GrammarCommand::CheckDefault => {
                                    let (label, target_text) = if let (Some(root), Some(rel)) = (
                                        self.workspace.dir.as_ref(),
                                        self.workspace.active_doc.as_deref(),
                                    ) {
                                        let content = read_workspace_file(root, rel)
                                            .map(|(_, c)| c)
                                            .unwrap_or_else(|_| self.doc.content.to_string());
                                        (rel.to_string(), content)
                                    } else {
                                        ("Document Preview".to_string(), self.doc.content.to_string())
                                    };
                                    let issues = self.check_text_grammar_snapshot(&target_text);
                                    let sid = self.active_session_id.clone();
                                    if let Ok(u) = self.store.append_turn(&sid, "user", "/grammar", "", "") {
                                        self.turns.push(u);
                                    }
                                    let md = format_grammar_report_markdown(
                                        &label,
                                        self.prompt.grammar_mode,
                                        self.prompt.grammar_dialect,
                                        &issues,
                                        false,
                                    );
                                    if let Ok(a) =
                                        self.store.append_turn(&sid, "assistant", &md, "", "Grammar")
                                    {
                                        self.turns.push(a);
                                    }
                                    self.sync_results_views(Some(window), cx);
                                    if self.results.autoscroll {
                                        self.results.scroll.scroll_to_bottom();
                                    }
                                    self.status_text = SharedString::from(format!(
                                        "Grammar ({label}): {} note(s)",
                                        issues.len()
                                    ));
                                    cx.notify();
                                    return None;
                                }
                                GrammarCommand::CheckFile(file_opt) => {
                                    let (label, target_text) = if let Some(ref f) = file_opt
                                        && let Some(root) = self.workspace.dir.as_ref()
                                        && let Ok((rel, c)) = read_workspace_file(root, f)
                                    {
                                        (rel, c)
                                    } else if let (Some(root), Some(rel)) = (
                                        self.workspace.dir.as_ref(),
                                        self.workspace.active_doc.as_deref(),
                                    ) {
                                        let content = read_workspace_file(root, rel)
                                            .map(|(_, c)| c)
                                            .unwrap_or_else(|_| self.doc.content.to_string());
                                        (rel.to_string(), content)
                                    } else if let Some(inline_text) = file_opt {
                                        ("Inline Draft".to_string(), inline_text)
                                    } else {
                                        ("Document Preview".to_string(), self.doc.content.to_string())
                                    };
                                    let issues = self.check_text_grammar_snapshot(&target_text);
                                    let sid = self.active_session_id.clone();
                                    let cmd_echo = if arg.is_empty() {
                                        "/grammar".to_string()
                                    } else {
                                        format!("/grammar {arg}")
                                    };
                                    if let Ok(u) = self.store.append_turn(&sid, "user", &cmd_echo, "", "") {
                                        self.turns.push(u);
                                    }
                                    let md = format_grammar_report_markdown(
                                        &label,
                                        self.prompt.grammar_mode,
                                        self.prompt.grammar_dialect,
                                        &issues,
                                        false,
                                    );
                                    if let Ok(a) =
                                        self.store.append_turn(&sid, "assistant", &md, "", "Grammar")
                                    {
                                        self.turns.push(a);
                                    }
                                    self.sync_results_views(Some(window), cx);
                                    if self.results.autoscroll {
                                        self.results.scroll.scroll_to_bottom();
                                    }
                                    self.status_text = SharedString::from(format!(
                                        "Grammar ({label}): {} note(s)",
                                        issues.len()
                                    ));
                                    cx.notify();
                                    return None;
                                }
                            }
                        }
                        "/proofread" => {
                            let (label, target_text, focus) = if let (Some(root), Some(rel)) = (
                                self.workspace.dir.as_ref(),
                                self.workspace.active_doc.as_deref(),
                            ) {
                                let content = read_workspace_file(root, rel)
                                    .map(|(_, c)| c)
                                    .unwrap_or_else(|_| self.doc.content.to_string());
                                (rel.to_string(), content, arg.clone())
                            } else if !arg.trim().is_empty() {
                                ("Draft".to_string(), arg.clone(), String::new())
                            } else if !self.doc.content.trim().is_empty() {
                                ("Active Document".to_string(), self.doc.content.to_string(), String::new())
                            } else {
                                self.status_text = SharedString::from(
                                    "Usage: `/proofread [focus]` (with an open doc) or `/proofread <your text>`",
                                );
                                cx.notify();
                                return None;
                            };
                            let issues = self.check_text_grammar_snapshot(&target_text);
                            let sys = build_proofread_system_prompt(
                                &focus,
                                self.prompt.grammar_dialect,
                                &issues,
                            );
                            *prompt = format!(
                                "Please proofread `{label}` gently while preserving my voice:\n\n{target_text}"
                            );
                            return Some(SlashPromptPrep {
                                force_ws_write: false,
                                auto_render_after_draw: false,
                                auto_render_mood_strip: false,
                                draw_render_overrides: RenderOverrides::default(),
                                extra_system_prompt: Some(sys),
                                web_search_query: None,
                                lock_online_off_for_turn: true,
                                guide_footer: None,
                                reply_turn_kind: TurnKind::Report,
                                consume_vision_images: false,
                                fresh_vision_context: false,
                                ..Default::default()
                            });
                        }
                        "/font" => {
                            self.toggle_font_modal(Some(window), cx);
                            return None;
                        }
                        "/shosai" => {
                            self.toggle_zen_mode(window, cx);
                            return None;
                        }
                        "/workflow" => {
                            if arg.is_empty() {
                                let names: Vec<&str> = self
                                    .comfy.workflows
                                    .iter()
                                    .map(|w| w.stem.as_str())
                                    .collect();
                                let active =
                                    self.comfy.active_workflow.as_deref().unwrap_or("(none)");
                                self.status_text = SharedString::from(if names.is_empty() {
                                    format!(
                                        "No ComfyUI workflows in {}",
                                        display_config_subpath("comfy-workflows")
                                    )
                                } else {
                                    format!(
                                        "Active workflow: {active} • Available: {}",
                                        names.join(", ")
                                    )
                                });
                                cx.notify();
                            } else {
                                self.set_session_comfy_workflow(&arg, cx);
                            }
                            return None;
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        } else if self.prompt.editing_turn.is_some() && was_direct_comfy {
            // Re-executing an edited ComfyUI entry (including raw-text ComfyUI entries) goes straight back
            // to ComfyUI and updates that specific render in place without touching the LLM!
            if !self.comfy.diffusion_enabled {
                self.status_text = SharedString::from(
                    "Enable Diffusion (Ctrl+Shift+G) first to re-render ComfyUI entry",
                );
                cx.notify();
                return None;
            }
            if clear_main_prompt {
                self.prompt.input.update(cx, |input, cx| {
                    input.set_value("", window, cx);
                });
            }
            let session_id = self.active_session_id.clone();
            let _ = self.store.push_prompt_history(&session_id, &prompt);
            self.prompt.history.push(prompt.clone());
            if let Some((edit_tid, _, _)) = self.prompt.editing_turn.take() {
                self.prompt.edit_saved_draft.clear();
                let _ = self.store.update_turn_content(&edit_tid, &prompt);
                self.turns = self.store.list_turns(&session_id).unwrap_or_default();
                self.sync_results_views(Some(window), cx);
                self.dispatch_mode_aware_comfy_rerender(
                    prompt.clone(),
                    RenderOverrides::default(),
                    None,
                    None,
                    Some(edit_tid),
                    cx,
                );
            }
            return None;
        } else if self.prompt.editing_turn.is_some() && was_wikimedia {
            if !self.llm.online_enabled {
                self.status_text = SharedString::from(
                    "Enable Search (Ctrl+Shift+W) first to re-run photo lookup",
                );
                cx.notify();
                return None;
            }
            if clear_main_prompt {
                self.prompt.input.update(cx, |input, cx| {
                    input.set_value("", window, cx);
                });
            }
            let in_place_uid = self.prompt.editing_turn.take().map(|(id, _, _)| {
                self.prompt.edit_saved_draft.clear();
                id
            });
            self.run_pic_lookup(prompt.clone(), in_place_uid, window, cx);
            return None;
        } else if self.prompt.editing_turn.is_none() {
            // Natural-language ComfyUI asset prompt update, e.g.:
            // "Update the prompt for moss-turbo_20261217_091533_01.png to tree in the clouds."
            let mut known_imgs = extract_session_turn_images(&self.turns, 100);
            for img in &self.prompt.cached_comfy_images {
                if !known_imgs.iter().any(|x| x.eq_ignore_ascii_case(img)) {
                    known_imgs.push(img.clone());
                }
            }
            if self.prompt.intent_override != IntentOverride::Chat
                && let Some((target_img, new_img_prompt)) =
                    parse_image_prompt_update(&prompt, &known_imgs)
            {
                if !self.comfy.diffusion_enabled {
                    self.status_text = SharedString::from(
                        "Enable Diffusion (Ctrl+Shift+G) first to update ComfyUI image renders",
                    );
                    cx.notify();
                    return None;
                }
                if clear_main_prompt {
                    self.prompt.input.update(cx, |input, cx| {
                        input.set_value("", window, cx);
                    });
                }
                let session_id = self.active_session_id.clone();
                let _ = self.store.push_prompt_history(&session_id, &prompt);
                self.prompt.history.push(prompt.clone());
                let target_low = target_img.to_lowercase();
                // Locate the newest assistant render turn containing target_img and its paired preceding user turn
                let paired_user_turn = self
                    .turns
                    .iter()
                    .enumerate()
                    .rev()
                    .find(|(_, t)| {
                        t.role == "assistant" && t.content.to_lowercase().contains(&target_low)
                    })
                    .and_then(|(asst_idx, _)| {
                        self.turns[..asst_idx]
                            .iter()
                            .rev()
                            .find(|t| t.role == "user")
                            .cloned()
                    });
                let in_place_uid = if let Some(u_turn) = paired_user_turn {
                    let stored = if u_turn.content.trim_start().starts_with("/create-image")
                        || u_turn.content.trim_start().starts_with("/comfy")
                    {
                        format!("/create-image\n{new_img_prompt}")
                    } else {
                        new_img_prompt.clone()
                    };
                    let _ = self.store.update_turn_content(&u_turn.id, &stored);
                    self.turns = self.store.list_turns(&session_id).unwrap_or_default();
                    self.sync_results_views(Some(window), cx);
                    Some(u_turn.id)
                } else {
                    if let Ok(turn) = self.store.append_turn(
                        &session_id,
                        "user",
                        &format!("/create-image\n{new_img_prompt}"),
                        "",
                        "",
                    ) {
                        self.turns.push(turn);
                        self.sync_results_views(Some(window), cx);
                    }
                    None
                };
                self.render_in_comfy(new_img_prompt, RenderOverrides::default(), in_place_uid, cx);
                return None;
            }
        }
        Some(SlashPromptPrep {
            force_ws_write,
            auto_render_after_draw,
            auto_render_mood_strip,
            draw_render_overrides,
            extra_system_prompt,
            web_search_query,
            lock_online_off_for_turn,
            guide_footer,
            reply_turn_kind,
            consume_vision_images,
            fresh_vision_context,
            forced_comfy_role,
            forced_comfy_source,
            edit_resolution_override,
            edit_extra_sources,
        })
    }
}
